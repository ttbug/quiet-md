//! The window's side of `docmenu` (its `impl Workspace`): moved here from src/docmenu.rs,
//! which keeps the feature's own types and logic.
use crate::app::Workspace;
use crate::l10n::display_title;
use crate::store::PageWidth;
use crate::design::Popover;
use crate::design::Pointer;
use gpui::{prelude::FluentBuilder, *};
use crate::docmenu::{DocSub, Item, MENU_W, PAD, Page, divider, items, menu_item, sub_item, sub_items};

/// `f` on this window's workspace, for what a component calls without a view at hand (a keyboard
/// menu's `close`: `Popover::keyboard`).
pub(crate) fn on_ws(cx: &Context<Workspace>, f: impl Fn(&mut Workspace, &mut Context<Workspace>) + 'static) -> impl Fn(&mut Window, &mut App) + 'static {
    let ws = cx.entity().downgrade();
    move |_, cx| { let _ = ws.update(cx, |w, cx| f(w, cx)); }
}

impl Workspace {
    /// 下载为 › PNG / SVG… (the board's image export dialog) or Excalidraw (its 另存为…), for the open board.
    fn board_files(&mut self, scene: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.close_doc_menu(cx);
        let Some(view) = self.editor.as_ref().and_then(|e| e.read(cx).board_view()) else { return };
        view.update(cx, |v, cx| if scene { crate::board::chrome::export::save_scene(v, window, cx) } else { crate::board::chrome::export::open(v, window, cx) });
        cx.notify();
    }

    pub(crate) fn close_doc_menu(&mut self, cx: &mut Context<Self>) {
        self.doc_menu = false;
        self.doc_sub = None;
        cx.notify();
    }

    pub fn set_page_width(&mut self, width: PageWidth, cx: &mut Context<Self>) {
        let Some(id) = self.current.clone() else { return };
        if let Some(e) = self.entries.edit().iter_mut().find(|e| e.id == id) {
            e.meta.width = Some(width);
        }
        let _ = self.store.set_width(&id, width);
        if let Some(ed) = &self.editor {
            ed.update(cx, |e, cx| {
                e.page_width = Some(width);
                cx.notify();
            });
        }
        cx.notify();
    }

    /// The document as it stands: the open editor's copy, or the file on disk.
    pub(crate) fn doc_of(&mut self, id: &str, cx: &mut Context<Self>) -> Option<crate::model::Document> {
        if self.current.as_deref() == Some(id) {
            self.flush(cx);
            return self.editor.as_ref().map(|ed| ed.read(cx).core.doc.clone());
        }
        self.store.load(id).ok()
    }

    /// 创建副本: "<标题> 副本", opened once it is written.
    pub fn duplicate_doc(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.close_doc_menu(cx);
        self.row_menu = None;
        self.copy_docs(&[id.to_string()], true, crate::l10n::tr("创建副本", "Duplicate"), window, cx);
    }

    /// 转换为 Markdown / 转换为 Quiet 文档 (#312): asks first, listing it,
    /// when the other format cannot keep something.
    pub fn ask_convert(&mut self, id: &str, markdown: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.close_doc_menu(cx);
        self.row_menu = None;
        if self.current.as_deref() == Some(id) {
            let retry = id.to_string();
            if !self.save_before(cx, move |w, window, cx| w.ask_convert(&retry, markdown, window, cx)) { return; }
        }
        if !self.document_peers(id, window, cx).is_empty() {
            self.show_toast_kind(crate::ui::ToastKind::Error, crate::l10n::tr("请先关闭正在编辑这篇文档的其他窗口，再转换", "Close the other windows editing this document first, then convert it"), cx);
            return;
        }
        // (Markdown's front matter goes over as the page's 属性.)
        let losses = if !markdown { vec![] } else {
            match self.store.load(id) {
                Ok(doc) => crate::markdown::losses(&doc),
                Err(e) => return self.convert_failed(&e, cx),
            }
        };
        if losses.is_empty() { return self.convert_doc(id, markdown, window, cx); }
        self.confirm = Some(crate::app::Confirm::Convert { id: id.to_string(), markdown, losses });
        cx.notify();
    }

    /// The conversion itself; the open document is reopened in its new format.
    pub(crate) fn convert_doc(&mut self, id: &str, markdown: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.store.file_task_busy() || self.file_history.busy || self.tree_writes_pending() { return; }
        let open = self.current.as_deref() == Some(id);
        if open {
            let retry = id.to_string();
            if !self.save_before(cx, move |w, window, cx| w.convert_doc(&retry, markdown, window, cx)) { return; }
        }
        if let Err(e) = self.store.convert(id, markdown) { return self.convert_failed(&e, cx); }
        if open {
            self.save_task = None;
            self.unsaved = false;
            self.current = None;
            self.editor = None;
            self.editor_sub = None;
        }
        let (entries, trash) = (self.store.list(), self.store.list_trash());
        self.sync_peers(cx, &entries, Some(&trash));
        self.entries.set(entries);
        self.trash = trash;
        self.sort();
        if open {
            let view = self.view;
            self.open(id, window, cx);
            self.view = view;
        }
        let warnings = self.store.take_warnings();
        if warnings.is_empty() { self.show_toast(if markdown { crate::l10n::tr("已转换为 Markdown", "Converted to Markdown") } else { crate::l10n::tr("已转换为 Quiet 文档", "Converted to a Quiet document") }, cx); }
        else { self.show_toast_kind(crate::ui::ToastKind::Error, &warnings.iter().map(|s| crate::l10n::diagnostic(s)).collect::<Vec<_>>().join(crate::l10n::tr("；", "; ")), cx); }
        cx.notify();
    }

    fn convert_failed(&mut self, e: &anyhow::Error, cx: &mut Context<Self>) {
        let msg = crate::localized_format!("转换失败：{}", "Could not convert document: {}", crate::l10n::diagnostic(&e.to_string()));
        self.show_toast_kind(crate::ui::ToastKind::Error, &msg, cx);
        self.status = crate::shell::SaveStatus::Failed(msg);
        cx.notify();
    }

    /// 创建副本 of each of `ids` ("<标题> 副本", beside it; a folder with
    /// everything in it, `Store::duplicate`), written off the window's thread
    /// as 删除 is: the copies show when they are on disk, from the list read
    /// back, one step of 撤销 (`label`) for them all. 上层优先: what a picked
    /// folder holds is copied once, with it. `open`: the copy is opened then.
    pub(crate) fn copy_docs(&mut self, ids: &[String], open: bool, label: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        if self.store.file_task_busy() || self.file_history.busy { return; }
        let later = ids.to_vec();
        if self.after_tree_writes(move |w, window, cx| w.copy_docs(&later, open, label, window, cx)) { return; }
        // What is copied is what is on disk: the open document and the 数据库 are written first.
        crate::table::flush_all(cx);
        let retry = ids.to_vec();
        if !self.save_before(cx, move |w, window, cx| w.copy_docs(&retry, open, label, window, cx)) { return; }
        let ids = crate::tree::Tree::new(&self.entries).outermost(ids);
        let current = self.current.clone().zip(self.editor.as_ref().map(|e| e.read(cx).core.doc.title.text.clone()));
        let mut writers: Vec<(String, u64, crate::store::Store, Vec<(String, String)>)> = vec![];
        for id in ids.iter().filter(|id| crate::shared_store::top_of_row(id).is_none()) {
            // the editor's title for the open document: the list may not have caught up with it
            let title = match &current { Some((c, t)) if c == id => t.clone(), _ => self.entries.iter().find(|e| &e.id == id).map(|e| e.title.clone()).unwrap_or_default() };
            let job = (id.clone(), crate::localized_format!("{} 副本", "{} copy", display_title(&title)));
            let Some(key) = self.store.top_of(id) else { continue };
            match writers.iter_mut().find(|(k, _, _, _)| *k == key) {
                Some((_, _, _, v)) => v.push(job),
                // with the window's count of writes: the window's library takes the writer over afterwards
                None => if let Some((k, n, w)) = self.store.writers(std::slice::from_ref(&key)).pop() { writers.push((k, n, w, vec![job])); },
            }
        }
        if writers.is_empty() { return; }
        let Some(task_guard) = self.store.begin_file_task() else { return };
        let keys = self.sidebar_keys(window, cx);
        let task = cx.background_executor().spawn(async move {
            let (mut made, mut errors, mut changes, mut listed) = (vec![], vec![], vec![], vec![]);
            for (key, n, mut writer, jobs) in writers {
                let journal = writer.track_file_changes();
                for (id, title) in jobs {
                    match writer.duplicate(&id, &title) {
                        Ok(new) => made.push(new),
                        Err(e) => errors.push(crate::localized_format!("创建副本失败：{}", "Could not duplicate document: {}", crate::l10n::diagnostic(&e.to_string()))),
                    }
                }
                errors.extend(writer.take_warnings().iter().map(|s| crate::l10n::diagnostic(s)));
                let list = writer.list();
                changes.extend(journal.take());
                listed.push((key, n, writer, list));
            }
            (made, errors, changes, listed)
        });
        self.batch = None;
        self.row_menu = None;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let (made, errors, changes, listed) = task.await;
            let _ = this.update_in(cx, move |w, window, cx| {
                let mut entries = None;
                // the window's library takes the writer over (as a move's or an undo's): the copy opens
                // from its row at once, not only after the library is next read
                for (key, n, writer, list) in listed { entries = Some(w.store.adopt_written(&key, n, writer, list)); }
                if let Some(entries) = entries {
                    w.sync_peers(cx, &entries, None);
                    w.entries.set(entries);
                    w.sort();
                }
                w.remember_file_changes(changes, label);
                w.sync_sub_pages(cx);
                if !errors.is_empty() {
                    let msg = errors.join("；");
                    w.show_toast_kind(crate::ui::ToastKind::Error, &msg, cx);
                    w.status = crate::shell::SaveStatus::Failed(msg);
                }
                // the copy is on disk and the window's: the task is over, so opening it (`save_before`) isn't held back
                drop(task_guard);
                if open && let [new] = &made[..] { w.reveal_in_tree(new); w.open_beside(new, keys, window, cx); }
                cx.notify();
            });
        }).detach();
    }

    /// 查找和替换 (also ⌘F / ⌘⇧H).
    pub fn find_in_doc(&mut self, replace: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.close_doc_menu(cx);
        // the document's text is hidden under an open board
        if self.editor.as_ref().is_some_and(|e| e.read(cx).board_open()) { return; }
        if let Some(ed) = &self.editor {
            ed.update(cx, |e, cx| e.open_find(replace, window, cx));
        }
    }

    pub(crate) fn render_doc_menu(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if !self.doc_menu {
            return vec![];
        }
        let Some(id) = self.current.clone() else { return vec![] };
        let entry = self.entries.iter().find(|e| e.id == id);
        let pinned = entry.is_some_and(|e| e.meta.pinned);
        let width = entry.and_then(|e| e.meta.width).unwrap_or_else(crate::prefs::page_width);
        let refs_shown = !entry.is_some_and(|e| e.meta.refs_hidden);
        // which list the 「…」 shows (`items`)
        let page = self.editor.as_ref().map_or(Page::Doc, |e| { let e = e.read(cx); if e.table_file { Page::Table } else if e.board_file { Page::BoardFile } else if e.board_open() { Page::Board } else { Page::Doc } });
        let reading = self.reading();
        if crate::theme::compact(f32::from(window.viewport_size().width)) {
            return vec![self.render_doc_sheet(&id, (pinned, refs_shown, reading), (page != Page::Doc, matches!(page, Page::BoardFile | Page::Table)), window, cx)];
        }
        let typewriter = crate::prefs::typewriter();
        let on_top = self.on_top;
        let focus = self.focus_mode.switch();
        let sub = self.doc_sub;
        let hover_sub = |s: Option<DocSub>| {
            crate::design::sub_hover(cx.listener(move |w: &mut Workspace, hovered: &bool, _, cx| {
                if *hovered && w.doc_sub != s {
                    w.doc_sub = s;
                    cx.notify();
                }
            }))
        };
        let sub_bounds = self.doc_sub_bounds.clone();
        // 新建子文档 (#357): under a document of the library.
        // not on iOS: child pages stay low-key there (the sheet below leaves it out too)
        let child = matches!(page, Page::Doc | Page::Board) && !cfg!(mobile) && self.takes_children(&id);
        // an `.html` or a `.base` is read, never written: no versions of it to keep or look back on
        let read_only_file = entry.is_some_and(|e| e.meta.read_only_file());
        let list: Vec<Item> = items(page, child).into_iter().filter(|i| !(read_only_file && matches!(i, Item::History))).collect();
        // → opens a row's submenu from the keyboard, as the pointer resting on it does
        let open_sub = |s: DocSub| on_ws(cx, move |w, cx| { w.doc_sub = Some(s); cx.notify(); });
        let mut menu = Popover::new("doc-menu")
            .menu()
            .keyboard(on_ws(cx, |w, cx| w.close_doc_menu(cx)))
            .w(px(MENU_W))
            .on_mouse_down_out(cx.listener(move |w, ev: &MouseDownEvent, _, cx| {
                if sub_bounds.get().is_none_or(|b| !b.contains(&ev.position)) {
                    w.close_doc_menu(cx);
                }
            }));
        let paragraph = crate::prefs::paragraph_focus();
        // A row, in the menu or in one of its submenus; `stay`: the submenu its pointer keeps open
        // (none in the menu itself).
        let make = |item: Item, stay: Option<DocSub>| -> AnyElement {
            let (pin_id, mv_id, del_id, dup_id, print_id, child_id, window_id) = (id.clone(), id.clone(), id.clone(), id.clone(), id.clone(), id.clone(), id.clone());
            let tpl_id = dup_id.clone();
            // a row that opens a submenu: lit while it is open, levelled with by its submenu (`record_row`)
            let opener = |key: &'static str, glyph: &'static str, label: &'static str, s: DocSub| {
                let open = sub == Some(s);
                menu_item(key, glyph, label, true, open).child(crate::design::record_row(key)).opens(open_sub(s)).on_hover(hover_sub(Some(s))).into_any_element()
            };
            let k = crate::shortcuts::hint;
            match item {
                Item::Rule => divider().into_any_element(),
                Item::Setup => opener("dm-width", "page-width", crate::l10n::tr("页面设置", "Page Setup"), DocSub::Width),
                Item::View => opener("dm-view", "eye", crate::l10n::tr("视图", "View"), DocSub::View),
                Item::CopyMenu => opener("dm-copy-menu", "copy", crate::l10n::text("复制"), DocSub::Copy),
                Item::Export => opener("dm-export", "export", crate::l10n::tr("导出", "Export"), DocSub::Export),
                // switch rows keep the menu open (`MenuItem::switch`): the click flips, nothing else
                Item::Read => menu_item("dm-read", "eye-open", crate::l10n::text("阅读模式"), false, false)
                    .switch(reading)
                    .shortcut(k("workspace::ReadMode", "⌃ + ⌥ + V"))
                    .on_hover(hover_sub(stay))
                    .on_click(cx.listener(move |w, _, window, cx| w.set_mode(!reading, window, cx))).into_any_element(),
                Item::Typewriter => menu_item("dm-typewriter", crate::typewriter::ICON, crate::l10n::tr("打字机模式", "Typewriter Mode"), false, false)
                    .switch(typewriter)
                    .shortcut(k("workspace::ToggleTypewriter", if cfg!(target_os = "macos") { "⌘ + Control + T" } else { "Alt + Shift + T" }))
                    .on_hover(hover_sub(stay))
                    .on_click(move |_, window, cx| crate::typewriter::set(!typewriter, false, window, cx)).into_any_element(),
                // 段落聚焦: its own switch, in 专注模式 or out of it (typewriter.rs)
                Item::Paragraph => menu_item("dm-paragraph-focus", "pen-line", crate::l10n::tr("段落聚焦", "Paragraph Focus"), false, false)
                    .switch(paragraph)
                    .shortcut(k("workspace::ToggleParagraphFocus", "⌘ + ⇧ + F"))
                    .on_hover(hover_sub(stay))
                    .on_click(move |_, window, cx| crate::typewriter::set_paragraph_focus(!paragraph, false, window, cx)).into_any_element(),
                Item::FocusToggle => menu_item("dm-focus-toggle", crate::focus::ICON, if focus { crate::l10n::tr("退出专注模式", "Exit Focus Mode") } else { crate::l10n::tr("进入专注模式", "Enter Focus Mode") }, false, false)
                    .shortcut(crate::focus::hint())
                    .on_hover(hover_sub(stay))
                    .on_click(cx.listener(|w, _, _, cx| { w.close_doc_menu(cx); w.focus_switch(cx) })).into_any_element(),
                Item::Refs => menu_item("dm-refs", "list", crate::l10n::text("显示引用列表"), false, false)
                    .switch(refs_shown)
                    .on_hover(hover_sub(stay))
                    .on_click(cx.listener(move |w, _, _, cx| w.ask_refs(!refs_shown, cx))).into_any_element(),
                // 阅读位置标记 (#710): the page's own button goes back (`editor::place`)
                Item::Mark => menu_item("dm-mark", "pin", crate::l10n::tr("标记阅读位置", "Mark Place"), false, false)
                    .on_hover(hover_sub(stay))
                    .on_click(cx.listener(|w, _, _, cx| { w.close_doc_menu(cx); if let Some(e) = w.editor.clone() { e.update(cx, |e, cx| e.mark_place(cx)) } })).into_any_element(),
                Item::OnTop => menu_item("dm-on-top", crate::on_top::ICON, crate::l10n::tr("窗口保持在最前", "Keep Window on Top"), false, false)
                    .switch(on_top)
                    .on_hover(hover_sub(stay))
                    .on_click(cx.listener(move |w, _, window, cx| w.set_on_top(!on_top, window, cx))).into_any_element(),
                Item::Find => menu_item("dm-find", "text-search", crate::l10n::text("查找和替换"), false, false)
                    .shortcut(k("workspace::FindInDoc", "⌘ + F"))
                    .on_hover(hover_sub(stay))
                    .on_click(cx.listener(|w, _, window, cx| w.find_in_doc(false, window, cx))).into_any_element(),
                Item::Move => menu_item("dm-move", "folder-input", crate::l10n::text("移动到"), false, false)
                    .on_hover(hover_sub(stay))
                    .on_click(cx.listener(move |w, _, window, cx| {
                        w.close_doc_menu(cx);
                        w.open_move(vec![mv_id.clone()], window, cx);
                    })).into_any_element(),
                Item::Pin => menu_item("dm-pin", if pinned { "pin-off" } else { "pin" }, if pinned { crate::l10n::text("从“置顶”移除") } else { crate::l10n::text("添加到“置顶”") }, false, false)
                    .on_hover(hover_sub(stay))
                    .on_click(cx.listener(move |w, _, _, cx| {
                        w.toggle_pin(&pin_id, cx);
                        w.close_doc_menu(cx);
                    })).into_any_element(),
                // 锁定 / 解锁 (lock_ui.rs)
                Item::Lock => crate::lock_ui::lock_row("dm-lock", &id, &self.store, self.window).on_hover(hover_sub(stay)).into_any_element(),
                Item::Child => menu_item("dm-child", "plus", crate::l10n::tr("新建子文档", "New child page"), false, false)
                    .on_hover(hover_sub(stay))
                    .on_click(cx.listener(move |w, _, window, cx| { w.close_doc_menu(cx); w.new_child(&child_id, window, cx); })).into_any_element(),
                // as the sidebar row's: from a main window a window of its own, sized and with the sidebar as
                // this one; from a document's own window, the window showing it comes forward (`show_document`)
                Item::Window => menu_item("dm-window", "copy", crate::l10n::text("在新窗口中打开"), false, false)
                    .on_hover(hover_sub(stay))
                    .on_click(cx.listener(move |w, _, window, cx| {
                        w.close_doc_menu(cx);
                        let (id, opener, main) = (window_id.clone(), w.opener(window), w.frame == crate::quick_note::Frame::Main);
                        cx.defer(move |cx| if main { crate::app::quick_note::open_document(Some(id), opener, cx) } else { crate::app::quick_note::show_document(id, None, cx) });
                    })).into_any_element(),
                Item::Copy => menu_item("dm-copy", "copy", crate::l10n::text("创建副本"), false, false)
                    .on_hover(hover_sub(stay))
                    .on_click(cx.listener(move |w, _, window, cx| w.duplicate_doc(&dup_id, window, cx))).into_any_element(),
                // 存为模板 (#603): a copy in the top-level folder's templates folder, for 新建 › 从模板新建
                Item::Template => menu_item("dm-template", "template", crate::l10n::tr("存为模板", "Save as Template"), false, false)
                    .on_hover(hover_sub(stay))
                    .on_click(cx.listener(move |w, _, _, cx| { w.close_doc_menu(cx); w.row_menu = None; crate::templates::save_as(&w.store, &tpl_id, w.window, cx) })).into_any_element(),
                Item::CopyMd => menu_item("dm-copy-md", "doc-md", crate::l10n::text("复制为 Markdown"), false, false)
                    .shortcut(k("editor::CopyMarkdown", "⌘ + ⇧ + C"))
                    .on_hover(hover_sub(stay))
                    .on_click(cx.listener(|w, _, _, cx| {
                        w.close_doc_menu(cx);
                        if let Some(ed) = w.editor.clone() {
                            ed.update(cx, |e, cx| e.copy_markdown(cx));
                            w.show_toast(crate::l10n::text("已复制为 Markdown"), cx);
                        }
                    })).into_any_element(),
                // 复制路径 / 复制相对路径 (#549), as the sidebar row's: the file, for an AI tool to open
                Item::CopyPath | Item::CopyRel => {
                    let rel = item == Item::CopyRel;
                    let (key, label, action, keys) = if rel { ("dm-copy-rel", crate::l10n::tr("复制相对路径", "Copy Relative Path"), "workspace::CopyRelativePath", "⌘ + ⌥ + ⇧ + R") } else { ("dm-copy-path", crate::l10n::tr("复制路径", "Copy Path"), "workspace::CopyPath", "⌘ + ⌥ + ⇧ + C") };
                    menu_item(key, "copy", label, false, false)
                        .shortcut(k(action, keys))
                        .on_hover(hover_sub(stay))
                        .on_click(cx.listener(move |w, _, window, cx| { w.close_doc_menu(cx); crate::copy_path::copy(&print_id, rel, window, cx); })).into_any_element()
                }
                Item::Print => menu_item("dm-print", "printer", crate::l10n::text("打印"), false, false)
                    .on_hover(hover_sub(stay))
                    .on_click(cx.listener(move |w, _, window, cx| { w.close_menus(); let d = w.page_now(&print_id, cx); crate::export::print(d, window, cx) })).into_any_element(),
                Item::IndentAll => menu_item("dm-indent-all", "indent-increase", crate::l10n::text("全文首行缩进"), false, false)
                    .on_hover(hover_sub(stay))
                    .on_click(cx.listener(|w, _, window, cx| {
                        w.close_doc_menu(cx);
                        if let Some(ed) = w.editor.clone() {
                            ed.update(cx, |e, cx| e.indent_all_paragraphs(window, cx));
                        }
                    })).into_any_element(),
                Item::Info => menu_item("dm-info", "info", crate::l10n::text("文档信息"), false, false)
                    .on_hover(hover_sub(stay))
                    .on_click(cx.listener(|w, _, window, cx| w.open_doc_info(window, cx))).into_any_element(),
                Item::History => menu_item("dm-history", "restore", crate::l10n::tr("版本历史", "Version history"), false, false)
                    .on_hover(hover_sub(stay))
                    .on_click(cx.listener(|w, _, window, cx| {
                        w.close_doc_menu(cx);
                        if let Some(id) = w.current.clone() { w.open_history(&id, window, cx) }
                    })).into_any_element(),
                // 全文评论: a comment on the whole page, in the box at its end (the top bar has no 评论: the
                // floating tab shows only on a page with comments, 飞书's)
                Item::PageComment => menu_item("dm-page-comment", "comment", crate::l10n::tr("全文评论", "Comment on page"), false, false)
                    .children(crate::devtools::anchor_probe("dm-page-comment"))
                    .on_hover(hover_sub(stay))
                    .on_click(cx.listener(|w, _, window, cx| {
                        w.close_doc_menu(cx);
                        if let Some(ed) = w.editor.clone() { ed.update(cx, |e, cx| e.start_page_comment(window, cx)); }
                    })).into_any_element(),
                // 历史评论 (飞书's, right after 历史记录): the page's solved comments
                Item::Comments => menu_item("dm-comments", "comment", crate::l10n::tr("历史评论", "Comment history"), false, false)
                    .on_hover(hover_sub(stay))
                    .on_click(cx.listener(|w, _, _, cx| {
                        w.close_doc_menu(cx);
                        if let Some(ed) = w.editor.clone() { ed.update(cx, |e, cx| e.toggle_history(cx)); }
                    })).into_any_element(),
                Item::Delete => menu_item("dm-delete", "bin", crate::l10n::text("删除"), false, false)
                    .on_hover(hover_sub(stay))
                    .on_click(cx.listener(move |w, _, _, cx| w.ask_delete(&del_id, cx))).into_any_element(),
                // in no other menu (the menu bar has none): here, with its key
                Item::Shortcuts => menu_item("dm-shortcuts", "keyboard", crate::l10n::text("快捷键"), false, false)
                    .shortcut(k("workspace::ToggleShortcuts", "⌘ + /"))
                    .on_hover(hover_sub(stay))
                    .on_click(cx.listener(|w, _, _, cx| {
                        w.close_doc_menu(cx);
                        w.shortcuts = true;
                        cx.notify();
                    })).into_any_element(),
            }
        };
        for item in &list { menu = menu.child(make(*item, None)); }
        // hung from the measured button; not yet measured: not drawn yet
        let Some(b) = self.more_btn_bounds.get() else { return vec![] };
        let (at, _) = crate::design::hang(b, crate::design::Align::End, None);
        let (right, menu_top) = (at.x, at.y);
        let mut out = vec![
            deferred(anchored().anchor(Anchor::TopRight).position(point(right, menu_top)).child(menu.fit(crate::design::room(point(right, menu_top), Anchor::TopRight))))
                .with_priority(2)
                .into_any_element(),
        ];
        // Submenus open to the left, 4px from their row's menu, level with their row; on the right when
        // the left has no room (`design::beside`). The outside press leaves the menu open on any of them.
        let record = self.doc_sub_bounds.clone();
        record.set(None);
        let recorder = move || {
            let record = record.clone();
            canvas(move |b, _, _| record.set(Some(record.get().map_or(b, |r| r.union(&b)))), |_, _, _, _| {}).absolute().inset_0()
        };
        let ws = cx.entity().downgrade();
        // Esc or ← in a submenu shuts it, back to the menu it came from
        let shut_to = move |to: Option<DocSub>| { let ws = ws.clone(); move |_: &mut Window, cx: &mut App| { let _ = ws.update(cx, |w, cx| { w.doc_sub = to; cx.notify(); }); } };
        // `w`: one of the menu widths, wide enough for a label beside its keys and its switch
        let sub_menu = |key: &'static str, rows: Vec<Item>, stay: DocSub, back: Option<DocSub>, w: f32| {
            rows.into_iter().fold(Popover::new(key).menu().submenu().keyboard(shut_to(back)).w(px(w)).child(recorder()), |m, i| m.child(make(i, Some(stay)))).into_any_element()
        };
        let lists = sub_items(page);
        // a submenu beside its row as last painted (shadcn's `DropdownMenuSubContent`): off the row's
        // edge, its top `SUB_RISE` above the row's
        let beside_row = |key: &'static str, el: AnyElement| crate::design::painted_row(key)
            .map(|row| deferred(crate::design::beside_row(row, true).child(el)).with_priority(2).into_any_element());
        let view = || sub_menu("dm-view-menu", lists.view.clone(), DocSub::View, None, crate::design::menu_w::LG);
        let subs: Vec<(&'static str, AnyElement)> = match sub {
            Some(DocSub::View) => vec![("dm-view", view())],
            Some(DocSub::Copy) => vec![("dm-copy-menu", sub_menu("dm-copy-sub", lists.copy.clone(), DocSub::Copy, None, crate::design::menu_w::LG))],
            Some(DocSub::Export) => {
                let (pdf, md) = (id.clone(), id.clone());
                let mut m = Popover::new("dm-export-menu").menu().submenu().keyboard(shut_to(None)).w(px(crate::design::menu_w::SM)).child(recorder())
                    .when(crate::printing::SUPPORTED, |d| d.child(sub_item("dm-pdf", "PDF").on_click(cx.listener(move |w, _, window, cx| { w.close_menus(); cx.notify(); let d = w.page_now(&pdf, cx); crate::export::pdf(d, window, cx) }))))
                    // a board file has no Markdown; a board (open or a file) has its picture and its `.excalidraw`
                    .when(page != Page::BoardFile, |d| d.child(sub_item("dm-md", "Markdown").on_click(cx.listener(move |w, _, window, cx| w.open_export_md(&md, window, cx)))))
                    .when(matches!(page, Page::Board | Page::BoardFile), |d| d
                        .child(sub_item("dm-board-image", "PNG / SVG…").on_click(cx.listener(|w, _, window, cx| w.board_files(false, window, cx))))
                        .child(sub_item("dm-board-scene", "Excalidraw").on_click(cx.listener(|w, _, window, cx| w.board_files(true, window, cx)))));
                if crate::printing::SUPPORTED { m = m.child(divider()).child(make(Item::Print, Some(DocSub::Export))); }
                vec![("dm-export", m.into_any_element())]
            }
            Some(DocSub::Width) | None => vec![],
        };
        out.extend(subs.into_iter().filter_map(|(key, el)| beside_row(key, el)));
        if sub == Some(DocSub::Width) {
            let indent = (page == Page::Doc).then(|| make(Item::IndentAll, Some(DocSub::Width)));
            let panel = self.width_panel(width, indent, cx).submenu().keyboard(shut_to(None)).child(recorder()).into_any_element();
            out.extend(beside_row("dm-width", panel));
        }
        out
    }

    /// A phone's "…": as iOS presents more actions, a sheet up from the
    /// bottom edge (it scrolls on a short screen) instead of a tall menu off
    /// the button. The everyday four (置顶, 收藏, 查找, 移动到) are tiles on top,
    /// the rest grouped rows, 删除 red and last; 页宽设置 (a phone's page is
    /// its width), 打印 and 快捷键 (no keyboard) aren't offered.
    fn render_doc_sheet(&self, id: &str, (pinned, refs_shown, reading): (bool, bool, bool), (board, board_file): (bool, bool), window: &Window, cx: &mut Context<Self>) -> AnyElement {
        use crate::design::{color, icon, R};
        let t = crate::l10n::text;
        let tile = |tid: &'static str, glyph: &'static str, label: SharedString, on: bool| {
            div().id(tid).flex_1().min_w_0().h(px(72.)).flex().flex_col().items_center().justify_center().gap(px(6.))
                .rounded(px(R)).bg(color::muted()).cursor_pointer().active(|s| s.bg(color::accent()))
                .child(icon(glyph, 22., if on { color::primary() } else { color::foreground() }))
                .child(div().max_w_full().px(px(4.)).truncate().text_size(px(13.)).text_color(color::foreground()).child(label))
        };
        let row = |rid: &'static str, glyph: &'static str, label: SharedString, danger: bool| {
            let fg = if danger { color::destructive() } else { color::foreground() };
            div().id(rid).h(px(48.)).px(px(16.)).flex().items_center().gap(px(12.)).cursor_pointer().active(|s| s.bg(color::accent()))
                .child(icon(glyph, 22., fg))
                .child(div().flex_1().min_w_0().truncate().text_size(px(17.)).text_color(fg).child(label))
        };
        let card = |rows: Vec<AnyElement>| {
            let n = rows.len();
            div().w_full().flex_none().flex().flex_col().rounded(px(R)).overflow_hidden().bg(color::muted())
                .children(rows.into_iter().enumerate().flat_map(move |(i, r)| {
                    let sep = (i + 1 < n).then(|| div().ml(px(50.)).h(px(0.5)).bg(color::border()).into_any_element());
                    std::iter::once(r).chain(sep)
                }))
                .into_any_element()
        };
        let (pin_id, mv_id, del_id, dup_id, child_id, md_id) = (id.to_string(), id.to_string(), id.to_string(), id.to_string(), id.to_string(), id.to_string());
        let mut tiles = vec![
            tile("ds-pin", if pinned { "pin-off" } else { "pin" }, if pinned { t("从“置顶”移除") } else { crate::l10n::tr("置顶", "Pin") }.into(), pinned)
                .on_click(cx.listener(move |w, _, _, cx| { w.toggle_pin(&pin_id, cx); w.close_doc_menu(cx); })).into_any_element(),
        ];
        // 锁定 / 解锁 (lock_ui.rs); locked through its folder: says so, and unlocks that
        let (lock_id, locked) = (id.to_string(), self.store.lock_of(id));
        tiles.push(tile("ds-lock", "lock", if locked.is_some() { crate::l10n::tr("解锁", "Unlock") } else { crate::l10n::tr("锁定", "Lock") }.into(), locked.is_some())
            .on_click(cx.listener(move |w, _, window, cx| {
                w.close_doc_menu(cx);
                match w.store.lock_of(&lock_id) { None => w.set_locked(&lock_id, true, window, cx), Some(crate::store::LockedBy::Own) => w.set_locked(&lock_id, false, window, cx), Some(_) => { crate::lock_ui::refuse(&w.store, &lock_id, w.window, cx); } }
            })).into_any_element());
        if !board { tiles.push(tile("ds-find", "text-search", crate::l10n::tr("查找", "Find").into(), false)
            .on_click(cx.listener(|w, _, window, cx| w.find_in_doc(false, window, cx))).into_any_element()); }
        tiles.push(tile("ds-move", "folder-input", t("移动到").into(), false)
            .on_click(cx.listener(move |w, _, window, cx| { w.close_doc_menu(cx); w.open_move(vec![mv_id.clone()], window, cx); })).into_any_element());
        let mut make = vec![];
        // 新建子文档 is the desktop's (child pages kept low-key, for Feishu's documents)
        if !board_file && !cfg!(mobile) && self.takes_children(id) {
            make.push(row("ds-child", "plus", crate::l10n::tr("新建子文档", "New child page").into(), false)
                .on_click(cx.listener(move |w, _, window, cx| { w.close_doc_menu(cx); w.new_child(&child_id, window, cx); })).into_any_element());
        }
        make.push(row("ds-copy", "copy", t("创建副本").into(), false)
            .on_click(cx.listener(move |w, _, window, cx| w.duplicate_doc(&dup_id, window, cx))).into_any_element());
        let tpl_id = id.to_string();
        make.push(row("ds-template", "template", crate::l10n::tr("存为模板", "Save as Template").into(), false)
            .on_click(cx.listener(move |w, _, _, cx| { w.close_doc_menu(cx); w.row_menu = None; crate::templates::save_as(&w.store, &tpl_id, w.window, cx) })).into_any_element());
        if !board_file {
            make.push(row("ds-copy-md", "doc-md", t("复制为 Markdown").into(), false)
                .on_click(cx.listener(|w, _, _, cx| {
                    w.close_doc_menu(cx);
                    if let Some(ed) = w.editor.clone() { ed.update(cx, |e, cx| e.copy_markdown(cx)); w.show_toast(crate::l10n::text("已复制为 Markdown"), cx); }
                })).into_any_element());
        }
        make.push(row("ds-export-md", "export", crate::l10n::tr("导出 Markdown", "Export Markdown").into(), false)
            .on_click(cx.listener(move |w, _, window, cx| { w.close_doc_menu(cx); w.open_export_md(&md_id, window, cx); })).into_any_element());
        // Phones and tablets: the document's file to the share sheet (AirDrop, Messages, another app).
        if cfg!(mobile) && let Some(path) = self.store.file_path(id) {
            make.push(row("ds-share", "share", crate::l10n::tr("分享…", "Share…").into(), false)
                .on_click(cx.listener(move |w, _, _, cx| { w.close_doc_menu(cx); cx.open_with_system(&path); })).into_any_element());
        }
        let about = vec![
            row("ds-info", "info", t("文档信息").into(), false)
                .on_click(cx.listener(|w, _, window, cx| w.open_doc_info(window, cx))).into_any_element(),
            row("ds-history", "restore", crate::l10n::tr("版本历史", "Version history").into(), false)
                .on_click(cx.listener(|w, _, window, cx| { w.close_doc_menu(cx); if let Some(id) = w.current.clone() { w.open_history(&id, window, cx) } })).into_any_element(),
        ];
        let switches = (!board_file).then(|| vec![
            row("ds-read", "eye-open", t("阅读模式").into(), false).child(crate::design::Switch::new("ds-read-switch", reading))
                .on_click(cx.listener(move |w, _, window, cx| { crate::platform::haptic(crate::platform::Haptic::Selection); w.close_doc_menu(cx); w.set_mode(!reading, window, cx); })).into_any_element(),
            row("ds-refs", "list", t("显示引用列表").into(), false).child(crate::design::Switch::new("ds-refs-switch", refs_shown))
                .on_click(cx.listener(move |w, _, _, cx| { crate::platform::haptic(crate::platform::Haptic::Selection); w.close_doc_menu(cx); w.ask_refs(!refs_shown, cx); })).into_any_element(),
        ]);
        let delete = vec![row("ds-delete", "bin", t("删除").into(), true)
            .on_click(cx.listener(move |w, _, _, cx| { w.close_doc_menu(cx); w.ask_delete(&del_id, cx); })).into_any_element()];
        let body = div().id("doc-sheet-body").min_h_0().overflow_y_scroll().px(px(16.)).pb(px(16.)).flex().flex_col().gap(px(16.))
            .child(div().w_full().flex_none().flex().gap(px(8.)).children(tiles))
            .child(card(make))
            .child(card(about))
            .children(switches.map(card))
            .child(card(delete))
            .into_any_element();
        let title: SharedString = self.entries.iter().find(|e| e.id == id).map(|e| display_title(&e.title).to_string()).unwrap_or_default().into();
        crate::settings::phone_sheet("doc-sheet", title, false, body, |w, _, cx| w.close_doc_menu(cx), window, cx)
    }

    /// 为当前窗口选择合适页宽: 标准 / 较宽 / 全宽 cards (标准, not 默认: 设置 › 默认页宽 may be another). The panel takes its width from its
    /// contents (the caption, or three equal cards each as wide as the longest label) so no
    /// language wraps or runs into a card's edge; the cards share it equally.
    /// `indent`: 全文首行缩进's row, under the cards, page setup's other half.
    fn width_panel(&self, current: PageWidth, indent: Option<AnyElement>, cx: &Context<Self>) -> Popover {
        use crate::design::{color, geo};
        // A choice card: the focus ring round the picked one, `accent` under the pointer.
        let card = |id: &'static str, label: &'static str, w: PageWidth, line: f32| {
            let on = w == current;
            let line_color = if on { color::foreground() } else { color::muted_foreground() };
            div()
                .id(id)
                .min_w(px(64.))
                .h(px(66.))
                .px(px(8.))
                .pt(px(4.))
                .flex()
                .flex_col()
                .items_center()
                .rounded(px(geo().button_r))
                .border_1()
                // the picked card wears the focus ring (shadcn: a `ring` edge and a 3pt `ring/50`
                // halo), as a field with the keyboard in it does; not a thin near-black line
                .border_color(if on { color::ring() } else { color::border() })
                .when(on, |d| d.shadow(vec![crate::design::shadow::ring(color::focus_ring(), 3.)]))
                .bg(color::popover())
                .cursor_control()
                .when(!on, |d| d.hover(|s| s.bg(color::accent())))
                .child(
                    div()
                        .w(px(46.))
                        .h(px(28.))
                        .pt(px(7.))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(2.))
                        .rounded(px(2.))
                        .bg(color::muted())
                        .children((0..4).map(move |_| div().w(px(line)).h(px(2.)).flex_none().bg(line_color))),
                )
                .child(
                    div()
                        .mt(px(6.))
                        .whitespace_nowrap()
                        .text_size(px(geo().text_xs))
                        .line_height(px(18.))
                        .text_color(if on { color::foreground() } else { color::muted_foreground() })
                        .child(crate::l10n::label(label)),
                )
                .on_click(cx.listener(move |ws, _, _, cx| ws.set_page_width(w, cx)))
        };
        // ← → pick the width before or after (a radio group's arrows: the pick follows the keys)
        let order = [PageWidth::Standard, PageWidth::Wide, PageWidth::Full];
        let at = order.iter().position(|w| *w == current).unwrap_or(0);
        Popover::new("dm-width-panel")
            .on_key_down(cx.listener(move |ws, ev: &KeyDownEvent, _, cx| {
                let to = match ev.keystroke.key.as_str() { "left" | "up" => at.checked_sub(1), "right" | "down" => (at + 1 < order.len()).then_some(at + 1), _ => return };
                if let Some(i) = to { ws.set_page_width(order[i], cx); }
                cx.stop_propagation();
            }))
            .relative()
            .min_w(px(238.))
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .whitespace_nowrap()
                    .text_size(px(geo().text_xs))
                    .line_height(px(18.))
                    .text_color(color::muted_foreground())
                    .child(crate::l10n::text("为当前窗口选择合适页宽")),
            )
            .child(
                // three equal columns, each at least as wide as the longest label (CSS: an `fr`
                // track sized without room to fill takes its widest item's max-content)
                div()
                    .w_full()
                    .grid()
                    .grid_cols_min_content(3)
                    .gap(px(12.))
                    .child(card("pw-standard", crate::l10n::text("标准"), PageWidth::Standard, 20.))
                    .child(card("pw-wide", crate::l10n::text("较宽"), PageWidth::Wide, 28.))
                    .child(card("pw-full", crate::l10n::text("全宽"), PageWidth::Full, 38.)),
            )
            // a menu's rows, out to the menu's own inset: the panel's padding is a card's
            .when_some(indent, |d, row| d.child(div().mx(px(PAD - 16.)).mb(px(PAD - 16.)).flex().flex_col().child(divider()).child(row)))
    }
}
