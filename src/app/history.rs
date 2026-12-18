//! The window's side of `history` (its `impl Workspace`): moved here from src/history.rs,
//! which keeps the feature's own types and logic.
use crate::app::Workspace; use crate::design::HEADER_H;
use fdl_core::editor::core::Core;
use crate::input::{TextField, TextFieldEvent};
use crate::theme::{self, Theme};
use crate::ui::format_time;
use crate::design::{Button, ButtonSize, Popover, Segment, Segmented, menu as dmenu};
use fdl_core::changes::Change;
use fdl_core::model::BlockId;
use fdl_core::versions::Version;
use gpui::{prelude::FluentBuilder, *};
use std::collections::{HashMap, HashSet};
use crate::history::{BANNER_H, CLOUD, DRAWER_W, HistoryView, Preview, Row, UNDO, VersionRename, cloud_commit, cloud_row, day_key, day_label, delta_text, hhmm, merged, same_save, spaced, writers_named};

#[cfg(not(target_family = "wasm"))]
use crate::history::here;

/// Whether a top-level folder's menus offer 版本历史 (`history_folder`): the desktop, for a folder that
/// syncs (its history is the cloud's until the folder keeps its own, history-and-sync.md §5).
pub(crate) fn folder_history_offered(key: &str, cx: &App) -> bool {
    UNDO && cx.has_global::<crate::cloud::Cloud>() && crate::cloud::Cloud::folder(key, cx).is_some()
}

impl Workspace {
    /// A top-level folder's 版本历史 (never offered on the web).
    pub(crate) fn folder_history(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(not(target_family = "wasm"))]
        self.open_folder_history(key, window, cx);
        #[cfg(target_family = "wasm")]
        let _ = (key, window, cx);
    }
}

impl Workspace {
    pub fn open_history(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.flush(cx);
        let versions = self.store.versions(id);
        let mut delta = HashMap::new();
        for (i, v) in versions.iter().enumerate() {
            let Some(older) = versions.get(i + 1) else { continue };
            if let Ok(lines) = self.store.version_diff(id, &v.name, Some(&older.name)) {
                delta.insert(v.name.clone(), fdl_core::diff::counts(&lines));
            }
        }
        let first = versions.first().map(|v| v.name.clone());
        self.history = Some(HistoryView {
            id: id.to_string(),
            versions,
            selected: None,
            marks: true,
            named_only: false,
            delta,
            error: None,
            list_scroll: ScrollHandle::new(),
            cloud: vec![],
            cloud_from: None,
            past: None,
            authors: HashMap::new(),
            expanded: HashSet::new(),
            blocked: None,
            folder: None,
            pending: None,
        });
        self.read_cloud_versions(id, window, cx);
        self.doc_menu = false;
        self.doc_sub = None;
        self.mark_history_drawer(true, cx);
        match first {
            Some(name) => self.preview_version(&name, window, cx),
            None => {
                self.preview = None;
                window.focus(&self.focus, cx);
                cx.notify();
            }
        }
    }

    /// Show a snapshot in the page, read-only. The first call remembers what
    /// the editor held so 返回当前 can put it back untouched.
    pub fn preview_version(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let _ = window;
        let Some(h) = self.history.as_ref() else { return };
        if let Some(commit) = cloud_commit(name) { return self.preview_cloud(commit.to_string(), window, cx) }
        let id = h.id.clone();
        let marks_on = h.marks;
        let Some(index) = h.versions.iter().position(|v| v.name == name) else { return };
        let previous = h.versions.get(index + 1).map(|v| v.name.clone());
        let doc = match self.store.version_document(&id, name) {
            Ok(d) => d,
            Err(e) => return self.set_history_error(e.to_string(), cx),
        };
        // Marks must come from *this* parse: block ids are minted per parse,
        // so a separately parsed copy would tint nothing.
        let marks: HashMap<BlockId, Change> = match previous.filter(|_| marks_on) {
            Some(prev) => self.store.version_document(&id, &prev).ok()
                .map(|older| fdl_core::changes::block_changes(&older, &doc))
                .unwrap_or_default().into_iter().collect(),
            None => HashMap::new(),
        };
        if self.preview.is_none()
            && let Some(ed) = &self.editor
        {
            let e = ed.read(cx);
            self.preview = Some(Preview { core: e.core.clone(), reading: e.read_only, name: name.to_string() });
        }
        if let Some(ed) = &self.editor {
            ed.update(cx, |e, cx| {
                if e.table_file { e.reset_tables(); }
                e.receive_document(&Core::new(doc), cx);
                e.set_read_only(true, cx);
                e.set_preview(true, cx);
                e.diff_marks = (!marks.is_empty()).then_some(marks);
                // A much older version is often shorter: start at its top
                // instead of leaving the view past the end.
                e.list.scroll_to(ListOffset { item_ix: 0, offset_in_item: px(0.) });
                cx.notify();
            });
        }
        if let Some(p) = self.preview.as_mut() { p.name = name.to_string() }
        if let Some(h) = self.history.as_mut() {
            h.selected = Some(name.to_string());
            h.error = None;
        }
        cx.notify();
    }

    /// Back to the live document: the exact editor state from before.
    pub fn exit_preview(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.preview.take() else { return };
        if let Some(ed) = &self.editor {
            ed.update(cx, |e, cx| {
                if e.table_file { e.reset_tables(); }
                e.receive_document(&p.core, cx);
                e.diff_marks = None;
                e.set_preview(false, cx);
                e.set_read_only(p.reading || e.locked, cx);
                cx.notify();
            });
        }
        if let Some(h) = self.history.as_mut() { h.selected = None }
        cx.notify();
    }

    pub fn close_history(&mut self, cx: &mut Context<Self>) {
        self.exit_preview(cx);
        self.history = None;
        self.version_rename = None;
        self.mark_history_drawer(false, cx);
        cx.notify();
    }

    /// Tell the editor whether Esc belongs to the drawer.
    fn mark_history_drawer(&self, on: bool, cx: &mut Context<Self>) {
        if let Some(ed) = &self.editor {
            ed.update(cx, |e, cx| {
                e.history_drawer = on;
                cx.notify();
            });
        }
    }

    /// Flip 显示改动 without reloading the page: only the tints change.
    pub fn toggle_history_marks(&mut self, cx: &mut Context<Self>) {
        let Some(h) = self.history.as_mut() else { return };
        h.marks = !h.marks;
        let on = h.marks;
        let Some(name) = h.selected.clone() else { return };
        let (id, versions) = (h.id.clone(), h.versions.clone());
        let previous = versions.iter().position(|v| v.name == name).and_then(|i| versions.get(i + 1).map(|v| v.name.clone()));
        // The snapshot on screen is the one the ids must match, so compare
        // against the editor's own document rather than a fresh parse.
        let shown = self.editor.as_ref().map(|ed| ed.read(cx).core.doc.clone());
        let marks: HashMap<BlockId, Change> = match (previous.filter(|_| on), shown) {
            (Some(prev), Some(shown)) => self.store.version_document(&id, &prev).ok()
                .map(|older| fdl_core::changes::block_changes(&older, &shown))
                .unwrap_or_default().into_iter().collect(),
            _ => HashMap::new(),
        };
        if let Some(ed) = &self.editor {
            ed.update(cx, |e, cx| {
                e.diff_marks = (!marks.is_empty()).then_some(marks);
                cx.notify();
            });
        }
        cx.notify();
    }

    pub fn toggle_history_named(&mut self, cx: &mut Context<Self>) {
        if let Some(h) = self.history.as_mut() { h.named_only = !h.named_only }
        cx.notify();
    }

    /// 保存当前版本: bypasses the interval; identical text still adds nothing.
    pub fn save_version_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.flush(cx) { return }
        let Some(h) = self.history.as_ref() else { return };
        let id = h.id.clone();
        match self.store.save_version_now(&id) {
            Ok(true) => self.show_toast_kind(crate::editor_ui::ToastKind::Success, crate::l10n::tr("已保存当前版本", "Saved a version"), cx),
            // Identical text never adds a snapshot; say so rather than let the
            // click look broken.
            Ok(false) => self.show_toast_kind(crate::editor_ui::ToastKind::Info, crate::l10n::tr("与最新版本相同", "Same as the newest version"), cx),
            Err(e) => return self.set_history_error(e.to_string(), cx),
        }
        self.refresh_history(window, cx);
    }

    /// Re-read the list, keeping the preview where it is (or on the newest).
    fn refresh_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(h) = self.history.as_ref() else { return };
        let id = h.id.clone();
        let keep = h.selected.clone();
        let versions = self.store.versions(&id);
        let mut delta = HashMap::new();
        for (i, v) in versions.iter().enumerate() {
            let Some(older) = versions.get(i + 1) else { continue };
            if let Ok(lines) = self.store.version_diff(&id, &v.name, Some(&older.name)) {
                delta.insert(v.name.clone(), fdl_core::diff::counts(&lines));
            }
        }
        // Only follow a version if the page was already showing one: 保存当前
        // 版本 from the live document must leave the user on the live document.
        let was_previewing = self.preview.is_some();
        let target = keep
            .filter(|k| versions.iter().any(|v| &v.name == k))
            .or_else(|| was_previewing.then(|| versions.first().map(|v| v.name.clone())).flatten());
        if let Some(h) = self.history.as_mut() {
            h.versions = versions;
            h.delta = delta;
            h.error = None;
        }
        match target {
            Some(name) => self.preview_version(&name, window, cx),
            None => {
                // The last version went away: the page must not stay on it.
                if was_previewing { self.exit_preview(cx) }
                if let Some(h) = self.history.as_mut() { h.selected = None }
                cx.notify();
            }
        }
    }

    fn is_table(&self, id: &str) -> bool { self.entries.iter().any(|e| e.id == id && e.meta.kind == crate::doc_kind::DocKind::Table) }

    pub fn restore_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((id, name)) = self.history.as_ref().and_then(|h| h.selected.clone().map(|n| (h.id.clone(), n))) else { return };
        if cloud_commit(&name).is_some() { return self.restore_cloud(window, cx) }
        self.restore_to(&id, &name, window, cx);
    }

    /// In an agent's panel: another program (the agent, through the `quiet` CLI) changed the open
    /// document and the editor took it in. 撤销 writes back what the editor held before, as
    /// 版本历史 › 恢复 would (versions are kept only every so often, so not the newest of them).
    #[cfg(target_family = "wasm")]
    pub(crate) fn offer_undo_external(&mut self, id: &str, before: crate::model::Document, cx: &mut Context<Self>) {
        if !fdl_core::vfs::mirrored() { return }
        let (id, ws) = (id.to_string(), cx.entity().downgrade());
        self.show_toast_with(crate::design::Toast::new(crate::editor_ui::ToastKind::Info, crate::l10n::tr("这篇在别处改过，已载入", "Changed elsewhere, reloaded"))
            .action(crate::l10n::tr("撤销", "Undo"), move |window, cx| { let _ = ws.update(cx, |w, cx| if w.current.as_deref() == Some(id.as_str()) {
                w.put_back(&id, before.clone(), crate::l10n::tr("已撤销那次改动", "Undid that change"), window, cx) }); }), cx);
    }

    fn restore_to(&mut self, id: &str, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        // a 数据库 writes as it is edited: nothing of the present may be pending when its file is replaced
        let table = self.is_table(id);
        // a build without 数据库 leaves its file as it is
        if table { if let Some(ed) = self.editor.clone() { ed.update(cx, |e, cx| e.commit_tables(cx)); } crate::table::flush_all(cx); }
        let doc = match self.store.restore_version(id, name) {
            Ok(d) => d,
            Err(e) => return self.set_history_error(e.to_string(), cx),
        };
        self.put_back(id, doc, crate::l10n::tr("已恢复到所选版本", "Restored that version"), window, cx);
    }

    /// `doc` as `id`'s text, saved and shown.
    fn put_back(&mut self, id: &str, doc: crate::model::Document, done: &str, window: &mut Window, cx: &mut Context<Self>) {
        let table = self.is_table(id);
        // Leave the preview first: from here on the editor holds the live
        // document again, and `flush` must work.
        self.exit_preview(cx);
        self.history = None;
        if self.store.save(id, &doc).is_err() {
            self.show_toast_with(crate::design::Toast::new(crate::editor_ui::ToastKind::Error, crate::l10n::tr("恢复失败", "Restore failed"))
                .description(crate::l10n::tr("当前版本保持原样", "The current version stays as it was")), cx);
            return;
        }
        if table && let Some(p) = self.store.file_path(id) { crate::table::reload(&p, cx); }
        if let Some(ed) = &self.editor {
            ed.update(cx, |e, cx| { if e.table_file { e.reset_tables(); } e.receive_document(&Core::new(doc), cx) });
        }
        self.unsaved = false;
        self.status = crate::shell::SaveStatus::Saved;
        self.sync_document(window, cx);
        self.entries.set(self.store.list());
        self.sort();
        self.show_toast_kind(crate::editor_ui::ToastKind::Success, done, cx);
    }

    pub fn version_as_copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((id, name)) = self.history.as_ref().and_then(|h| h.selected.clone().map(|n| (h.id.clone(), n))) else { return };
        let meta = self.history.as_ref().and_then(|h| h.versions.iter().find(|v| v.name == name)).map(|v| (v.label.clone(), v.ms));
        if self.is_table(&id) {
            let (label, ms) = meta.unwrap_or_default();
            let tag = label.unwrap_or_else(|| match ms { 0 => String::new(), ms => hhmm(ms / 1000) });
            let base = self.entries.iter().find(|e| e.id == id).map(|e| crate::l10n::display_title(&e.title).to_string()).unwrap_or_default();
            let title = if tag.is_empty() { base } else { crate::localized_format!("{}（{}）", "{} ({})", base, tag) };
            match self.store.copy_table_version(&id, &name, &title) {
                Ok(new) => {
                    self.entries.set(self.store.list());
                    self.sort();
                    self.close_history(cx);
                    self.open(&new, window, cx);
                }
                Err(e) => self.set_history_error(e.to_string(), cx),
            }
            return;
        }
        match self.store.version_document(&id, &name) {
            Ok(mut doc) => {
                // Name the copy after *which* snapshot it is: a bare "副本" or
                // "的历史版本" says nothing when several exist side by side.
                let (label, ms) = meta.unwrap_or_default();
                let tag = label.unwrap_or_else(|| match ms { 0 => String::new(), ms => hhmm(ms / 1000) });
                let base = crate::l10n::display_title(&doc.title.text);
                let title = if tag.is_empty() { base.to_string() } else { crate::localized_format!("{}（{}）", "{} ({})", base, tag) };
                doc.title = crate::model::RichText::plain(title);
                match self.store.create_from(&doc) {
                    Ok(new) => {
                        self.entries.set(self.store.list());
                        self.sort();
                        self.close_history(cx);
                        self.open(&new, window, cx);
                    }
                    Err(e) => self.set_history_error(e.to_string(), cx),
                }
            }
            Err(e) => self.set_history_error(e.to_string(), cx),
        }
    }

    pub fn delete_selected_version(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((id, name)) = self.history.as_ref().and_then(|h| h.selected.clone().map(|n| (h.id.clone(), n))) else { return };
        if let Err(e) = self.store.delete_version(&id, &name) { return self.set_history_error(e.to_string(), cx) }
        self.refresh_history(window, cx);
    }

    /// 命名版本: the row turns into an input; Enter or clicking away saves.
    pub fn start_version_rename(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(label) = self.history.as_ref().and_then(|h| h.versions.iter().find(|v| v.name == name)).map(|v| v.label.clone().unwrap_or_default()) else { return };
        let field = cx.new(|cx| {
            let mut f = TextField::new(crate::l10n::tr("给这个版本起个名字", "Name this version"), cx);
            f.set_text(&label, cx);
            f.select_all_text(cx);
            f
        });
        let focus = field.focus_handle(cx);
        window.focus(&focus, cx);
        let subs = vec![
            cx.subscribe_in(&field, window, |w, _, ev: &TextFieldEvent, window, cx| match ev {
                TextFieldEvent::Submit => w.finish_version_rename(true, window, cx),
                TextFieldEvent::Cancel => w.finish_version_rename(false, window, cx),
                _ => {}
            }),
            cx.on_blur(&focus, window, |w, window, cx| w.finish_version_rename(true, window, cx)),
        ];
        self.version_rename = Some(VersionRename { name: name.to_string(), field, _subs: subs });
        cx.notify();
    }

    fn finish_version_rename(&mut self, save: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(r) = self.version_rename.take() else { return };
        let Some(h) = self.history.as_ref() else { return };
        let id = h.id.clone();
        let text = if save { r.field.read(cx).text.clone() } else { String::new() };
        let label = (!text.trim().is_empty()).then(|| text.trim().to_string());
        if self.store.set_version_label(&id, &r.name, label.as_deref()).is_err() {
            return self.set_history_error(crate::l10n::tr("重命名失败", "Could not rename").to_string(), cx);
        }
        if let Some(v) = self.history.as_mut().and_then(|h| h.versions.iter_mut().find(|v| v.name == r.name)) {
            v.label = label;
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    pub(crate) fn set_history_error(&mut self, msg: String, cx: &mut Context<Self>) {
        if let Some(h) = self.history.as_mut() { h.error = Some(msg) }
        cx.notify();
    }

    /// The mode bar above the page while a snapshot is on screen.
    pub(crate) fn render_history_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let h = self.history.as_ref()?;
        let p = self.preview.as_ref()?;
        let v = h.versions.iter().find(|v| v.name == p.name);
        let cloud = cloud_commit(&p.name).and_then(|commit| h.cloud.iter().find(|c| c.commit == commit));
        let when = v.map_or_default(|v| format_time(v.ms / 1000));
        let title = if let Some(c) = cloud { crate::localized_format!("正在查看 {} 上 {} 的版本", "Viewing the version from {} on {}", c.device_name, format_time(c.time / 1000)) } else { match v.and_then(|v| v.label.clone()) {
            Some(label) => crate::localized_format!("正在查看「{}」· {}", "Viewing \u{201c}{}\u{201d} · {}", label, when),
            None => crate::localized_format!("正在查看 {} 的版本", "Viewing the version from {}", when),
        } };
        let (added, removed) = v.and_then(|v| h.delta.get(&v.name).copied()).unwrap_or((0, 0));
        let has_marks = h.versions.iter().position(|x| x.name == p.name).is_some_and(|i| i + 1 < h.versions.len());
        let on = h.marks && has_marks;
        Some(
            div().id("history-banner").flex_none().h(px(BANNER_H)).px(px(16.)).pr(px(DRAWER_W + 24.)).flex().items_center().gap(px(10.))
                .bg(theme::ca(crate::theme::craft::O50, 0.6))
                .border_b_1().border_color(Theme::line_divider())
                .child(div().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().text_size(px(12.)).text_color(Theme::text()).child(title))
                // A cloud version has no line counts against the one before it here.
                .when(cloud.is_none(), |d| d.child(div().flex_none().text_size(px(11.)).text_color(Theme::text_caption())
                    .child({ let t = crate::localized_format!("+{} 行 −{} 行", "+{} −{} lines", added, removed); if crate::l10n::english() && added + removed == 1 { t.replace(" lines", " line") } else { t } })))
                .child(div().flex_1())
                .child(
                    Button::ghost("history-marks").selected(on).disabled(!has_marks)
                        .when(has_marks, |d| d.on_click(cx.listener(|w, _, _, cx| w.toggle_history_marks(cx))))
                        .label(crate::l10n::tr("显示改动", "Show changes")),
                )
                .child(Button::outline("history-back").sized(ButtonSize::Tool).label(crate::l10n::tr("返回当前", "Back to now"))
                    .on_click(cx.listener(|w, _, _, cx| w.exit_preview(cx))))
                .child(Button::primary("history-restore").sized(ButtonSize::Tool).label(crate::l10n::tr("恢复到此版本", "Restore this version"))
                    .on_click(cx.listener(|w, _, window, cx| w.restore_selected(window, cx))))
                .into_any_element(),
        )
    }

    /// The 版本历史 drawer: a floating card like the app's other panels (popover surface, 13pt text,
    /// rows as menu rows). Header: title, count, 全部 / 已命名; then the versions by day; at the foot,
    /// 保存当前版本 and, for the version being previewed, 另存副本 and 删除.
    pub(crate) fn render_history(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let h = self.history.as_ref()?;
        #[cfg(not(target_family = "wasm"))]
        if h.folder.is_some() { return self.render_folder_history(window, cx) }
        let selected = h.selected.clone();
        let renaming = self.version_rename.as_ref().map(|r| (r.name.clone(), r.field.clone()));
        let (locals, clouds) = merged(&h.versions, &h.cloud);
        let all = locals.len() + clouds.len();
        let visible: Vec<&Version> = locals.into_iter().filter(|v| !h.named_only || v.label.is_some()).collect();
        let mut rows: Vec<AnyElement> = vec![];
        let mut day: Option<(i64, u32, u32)> = None;
        // the snapshots kept here and (not under 已命名) the cloud's versions, newest first, strictly by time
        let mut listed: Vec<Row> = visible.into_iter().map(Row::Local).chain(clouds.into_iter().filter(|_| !h.named_only).map(Row::Cloud)).collect();
        listed.sort_by_key(|r| std::cmp::Reverse(r.ms()));
        // An agent's round saved several times in a row: one row, opened to show each.
        let round = |r: &Row| match r { Row::Cloud(c) => h.authors.get(&c.commit).and_then(|a| a.1.clone()), _ => None };
        let rounds: Vec<Option<String>> = listed.iter().map(round).collect();
        let run = |i: usize| (i..rounds.len()).take_while(|&j| rounds[j].is_some() && rounds[j] == rounds[i]).count();
        for (i, r) in listed.iter().enumerate() {
            let member = rounds[i].is_some() && i > 0 && rounds[i - 1] == rounds[i];
            if member && !rounds[i].as_ref().is_some_and(|b| h.expanded.contains(b)) { continue }
            let key = day_key(r.ms() / 1000);
            if day != Some(key) {
                day = Some(key);
                rows.push(
                    div().flex_none().h(px(30.)).px(px(13.)).flex().items_end().pb(px(4.))
                        .text_size(px(12.)).font_weight(FontWeight::MEDIUM).text_color(Theme::text_caption()).child(day_label(r.ms() / 1000)).into_any_element(),
                );
            }
            let v = match r {
                Row::Local(v) => *v,
                Row::Cloud(c) => {
                    let name = r.name();
                    let on = selected.as_deref() == Some(name.as_str());
                    let who = h.authors.get(&c.commit).map(|a| writers_named(&a.0)).unwrap_or_else(|| if c.device_name == fdl_core::device::device().label() { crate::l10n::tr("你", "You").to_string() } else { crate::localized_format!("云端 · {}", "Cloud · {}", c.device_name).to_string() });
                    // The newest of a round saved more than once heads it; the rest, opened, sit under it.
                    let n = if member { 1 } else { run(i) };
                    let head = rounds[i].clone().filter(|_| n > 1);
                    let open = head.as_ref().is_some_and(|b| h.expanded.contains(b));
                    let text = match &head { Some(_) => crate::localized_format!("{}的一轮 · {} 次保存", "{}’s round · {} saves", spaced(who.split(" · ").next().unwrap_or(&who)), n), None => who };
                    let toggle = head.clone();
                    rows.push(
                        cloud_row(("history-row", i), hhmm(c.time / 1000), text, on, member, head.is_some().then_some(open))
                            .on_click(cx.listener(move |w: &mut Workspace, _, window, cx| {
                                if let (Some(b), Some(h)) = (&toggle, w.history.as_mut()) && !h.expanded.remove(b) { h.expanded.insert(b.clone()); }
                                w.preview_version(&name, window, cx)
                            }))
                            .into_any_element(),
                    );
                    continue;
                }
            };
            let name = v.name.clone();
            let on = selected.as_deref() == Some(name.as_str());
            let group = format!("hrow-{i}");
            let delta = delta_text(&name, &h.delta);
            let label = v.label.clone();
            let editing = renaming.as_ref().is_some_and(|(n, _)| n == &name);
            let field = renaming.as_ref().filter(|(n, _)| n == &name).map(|(_, f)| f.clone());
            let click_name = name.clone();
            rows.push(
                div().id(("history-row", i)).group(group.clone()).flex_none().mx(px(dmenu::PAD))
                    .h(px(if label.is_some() { 48. } else { 36. })).px(px(8.))
                    .flex().flex_row().items_center().gap(px(10.)).rounded(px(crate::design::G.menu_row_r))
                    .when(on, |d| d.bg(crate::design::color::accent()))
                    .when(!editing && !on, |d| d.hover(|s| s.bg(Theme::fill_hover())))
                    .when(!editing, |d| d.cursor_default().on_click(cx.listener(move |w: &mut Workspace, _, window, cx| w.preview_version(&click_name, window, cx))))
                    .when(editing, |d| d.bg(Theme::fill_hover()))
                    .child(div().flex_none().w(px(40.)).text_size(px(13.)).text_color(crate::design::color::foreground())
                        .when(on, |d| d.font_weight(FontWeight::MEDIUM)).child(hhmm(v.ms / 1000)))
                    .child(match field {
                        Some(field) => div().flex_1().min_w_0().child(field).into_any_element(),
                        None => div().flex_1().min_w_0().flex().flex_col().justify_center()
                            .when_some(label.clone(), |d, l| d.child(div().text_size(px(13.)).line_height(px(20.)).font_weight(FontWeight::MEDIUM).text_color(Theme::text())
                                .overflow_hidden().whitespace_nowrap().text_ellipsis().child(l)))
                            .child(div().text_size(px(12.)).line_height(px(18.)).text_color(Theme::text_caption())
                                .overflow_hidden().whitespace_nowrap().text_ellipsis().child(crate::localized_format!("你 · {}", "You · {}", delta)))
                            .into_any_element(),
                    })
                    .when(!editing, |d| d.child(
                        Button::ghost(("history-rename", i)).sized(ButtonSize::Xs).icon("pen-line")
                            .invisible().group_hover(group.clone(), |s| s.visible())
                            .on_click(cx.listener(move |w: &mut Workspace, _, window, cx| w.start_version_rename(&name, window, cx))),
                    ))
                    .into_any_element(),
            );
        }
        let count = h.versions.iter().filter(|v| v.label.is_some()).count();
        let has_sel = selected.is_some();
        // 全部 / 已命名: a segmented control
        let tab = |id: &'static str, text: String, on: bool| Segment::new(id, text).selected(on);
        let header = div().flex_none().pt(px(14.)).pb(px(8.)).px(px(14.)).flex().flex_col().gap(px(10.))
            .child(div().flex().items_center().gap(px(8.))
                .child(div().flex_1().text_size(px(15.)).line_height(px(22.)).font_weight(FontWeight::SEMIBOLD).child(crate::l10n::tr("版本历史", "Version history")))
                .child(Button::ghost("history-close").sized(ButtonSize::Xs).icon("x").on_click(cx.listener(|w, _, _, cx| w.close_history(cx)))))
            .child(Segmented::new("history-tabs")
                .child(tab("history-all", crate::localized_format!("全部 {}", "All {}", all), !h.named_only)
                    .on_click(cx.listener(|w, _, _, cx| if w.history.as_ref().is_some_and(|h| h.named_only) { w.toggle_history_named(cx) })))
                .child(tab("history-named", crate::localized_format!("已命名 {}", "Named {}", count), h.named_only)
                    .on_click(cx.listener(|w, _, _, cx| if w.history.as_ref().is_some_and(|h| !h.named_only) { w.toggle_history_named(cx) }))));
        let empty = |title: &'static str, hint: &'static str| div().flex_1().flex().flex_col().items_center().justify_center().gap(px(6.)).px(px(28.)).pb(px(40.))
            .child(crate::ui::icon("restore", 28., Theme::text_placeholder()))
            .child(div().mt(px(4.)).text_size(px(13.)).font_weight(FontWeight::MEDIUM).text_color(Theme::text()).child(title))
            .child(div().text_size(px(12.)).line_height(px(18.)).text_color(Theme::text_caption()).text_center().child(hint));
        let cloud_sel = selected.as_deref().is_some_and(|s| cloud_commit(s).is_some());
        let list = if listed.is_empty() {
            if h.versions.is_empty() {
                empty(crate::l10n::tr("还没有历史版本", "No versions yet"), crate::l10n::tr("编辑时每 5 分钟自动保存一份；保留的份数在 设置 › 编辑 里调。", "A version is kept every 5 minutes as you edit. How many are kept is in Settings › Editing."))
            } else {
                empty(crate::l10n::tr("还没有命名版本", "Nothing named yet"), crate::l10n::tr("把鼠标移到某一版上，点铅笔给它起个名字。", "Hover a version and click the pencil to name it."))
            }.into_any_element()
        } else {
            crate::design::scroll::make_room(div().id("history-list").flex_1().min_h_0().overflow_y_scroll().track_scroll(&h.list_scroll).flex().flex_col().pb(px(6.)), "history-list", dmenu::PAD).children(rows).child(crate::design::scroll::bar_corners("history-list", &h.list_scroll, 0., crate::design::scroll::WINDOW_R)).into_any_element()
        };
        let act = |id: &'static str, text: &'static str| Button::ghost(id).label(text);
        // A cloud version selected: undoing what it (or its agent's round) did to the page, later edits kept.
        let undo = UNDO && cloud_sel;
        let round = undo && selected.as_deref().and_then(cloud_commit).and_then(|commit| h.cloud.iter().find(|c| c.commit == commit))
            .and_then(|c| h.authors.get(&c.commit)).is_some_and(|a| a.1.is_some());
        let footer = div().flex_none().border_t_1().border_color(Theme::line_divider()).p(px(12.)).flex().items_center().gap(px(4.))
            .when(undo, |d| d
                .when(round, |d| d.child(Button::outline("history-undo-round").sized(ButtonSize::Tool).disabled(h.past.is_none()).label(crate::l10n::tr("撤回这一轮", "Undo this round"))
                    .on_click(cx.listener(|w, _, window, cx| w.undo_cloud(true, false, window, cx)))))
                .child(div().flex_1())
                .child(Button::outline("history-undo-change").sized(ButtonSize::Tool).label(crate::l10n::tr("撤回这次改动", "Undo this change")).disabled(h.past.is_none())
                    .on_click(cx.listener(|w, _, window, cx| w.undo_cloud(false, false, window, cx)))))
            .when(!undo && self.store.keeps_history(), |d| d.child(Button::outline("history-snapshot").sized(ButtonSize::Tool).label(crate::l10n::tr("保存当前版本", "Save a version"))
                .on_click(cx.listener(|w, _, window, cx| w.save_version_now(window, cx)))))
            .when(!undo, |d| d.child(div().flex_1()))
            // these act on the version being previewed: shown only while there is one
            .when(has_sel && !cloud_sel, |d| d
                .child(act("history-copy", crate::l10n::tr("另存副本", "Save as copy")).on_click(cx.listener(|w, _, window, cx| w.version_as_copy(window, cx))))
                .child(Button::destructive("history-delete").sized(ButtonSize::Tool).label(crate::l10n::tr("删除", "Delete"))
                    .on_click(cx.listener(|w, _, window, cx| w.delete_selected_version(window, cx)))));
        Some(
            // Under the header and clear of the bars: the note pads its content by the status bar, which
            // an absolute child doesn't get (it covered half a phone's header, its foot on the home indicator).
            Popover::new("history-drawer").absolute().top(px(HEADER_H + 8. + f32::from(window.insets().safe_area.top))).right(px(8.))
                .bottom(px(8. + f32::from(window.insets().safe_area.bottom))).w(px(DRAWER_W))
                .flex().flex_col().overflow_hidden()
                .child(header)
                // A round edited again since is no failure: a notice (amber dot) with 仍然撤回; anything else, red.
                .children(h.error.clone().map(|e| div().flex_none().mx(px(14.)).mb(px(6.)).child(if h.blocked.is_some() {
                    crate::design::Notice::new(crate::l10n::tr("之后对这几段的修改会丢掉，历史里还能找回", "Later edits to these blocks are dropped; they stay in the history")).title(e).plain()
                        .action(Button::outline("history-undo-anyway").sized(ButtonSize::Tool).label(crate::l10n::tr("仍然撤回", "Undo anyway"))
                            .on_click(cx.listener(|w, _, window, cx| w.undo_anyway(window, cx))))
                        .into_any_element()
                } else {
                    div().text_size(px(12.)).line_height(px(18.)).text_color(Theme::danger()).child(e).into_any_element()
                })))
                .child(list)
                .child(footer)
                .into_any_element(),
        )
    }
}

// ---- cloud versions (cloud sync): the drawer lists the file's versions in the cloud beside the
// snapshots kept here, each with the computer it came from; one previews like a snapshot, and
// restoring writes it back as an ordinary edit (⌘Z takes it back, sync sends it on).
impl Workspace {
    /// Read the file's cloud versions in the background, if its folder syncs.
    fn read_cloud_versions(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !cx.has_global::<crate::cloud::Cloud>() { return }
        let Some(key) = self.store.top_of(id) else { return };
        if crate::cloud::Cloud::folder(&key, cx).is_none() { return }
        let (Some(file), Some(dir)) = (self.store.file_path(id), self.store.top_keys_dirs().into_iter().find(|(k, _)| *k == key).map(|(_, d)| d)) else { return };
        let Some(rel) = file.strip_prefix(&dir).ok().map(|r| r.to_string_lossy().replace('\\', "/")) else { return };
        if let Some(h) = self.history.as_mut() { h.cloud_from = Some((key.clone(), rel.clone())); }
        let task = crate::cloud::Cloud::history(&key, &rel, cx);
        let want = id.to_string();
        cx.spawn_in(window, async move |this, cx| {
            let r = task.await;
            let _ = this.update_in(cx, |w, window, cx| {
                let Some(h) = w.history.as_mut().filter(|h| h.id == want) else { return };
                match r {
                    // a version that removed the file has nothing to show
                    Ok(list) => h.cloud = list.into_iter().filter(|v| v.sha.is_some()).collect(),
                    Err(e) => h.error = Some(crate::localized_format!("读不到云端版本：{}", "Couldn’t read the cloud versions: {}", e)),
                }
                // a snapshot shown that is listed as its cloud version now: that version, as its row is
                let merged_away = h.selected.as_deref().filter(|s| cloud_commit(s).is_none())
                    .and_then(|s| h.versions.iter().find(|v| v.name == s && v.label.is_none()))
                    .and_then(|v| h.cloud.iter().find(|c| same_save(v, c)));
                let shown = h.pending.take().and_then(|c| h.cloud.iter().find(|v| v.commit == c)).or(merged_away).map(|v| v.commit.clone());
                if let Some(commit) = shown { w.preview_cloud(commit, window, cx) }
                cx.notify();
            });
        }).detach();
        #[cfg(not(target_family = "wasm"))]
        self.read_past(id, &key, dir, rel, window, cx);
    }

    /// The folder's history behind the cloud versions: who made each, and the rounds to undo.
    #[cfg(not(target_family = "wasm"))]
    fn read_past(&mut self, id: &str, key: &str, root: std::path::PathBuf, rel: String, window: &mut Window, cx: &mut Context<Self>) {
        let task = crate::cloud::Cloud::folder_history(key, root, cx);
        let want = id.to_string();
        cx.spawn_in(window, async move |this, cx| {
            let Ok(past) = task.await else { return };
            let _ = this.update(cx, |w, cx| {
                let Some(h) = w.history.as_mut().filter(|h| h.id == want) else { return };
                use fdl_core::history_ops as ops;
                h.authors = past.commits.iter().map(|c| {
                    let round = ops::batches(c).into_iter().find(|b| b.2.iter().any(|p| p == &rel || ops::under(&rel, p))).map(|b| b.1);
                    (c.id.clone(), (here(c, ops::who_of(c, &rel)), round))
                }).collect();
                h.past = Some(std::sync::Arc::new(past));
                cx.notify();
            });
        }).detach();
    }

    /// The page's 版本历史 with the cloud version of `commit` shown, once the cloud's list is read.
    #[cfg_attr(target_family = "wasm", allow(dead_code))]
    pub fn open_history_at(&mut self, id: &str, commit: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.open_history(id, window, cx);
        if let Some(h) = self.history.as_mut() { h.pending = Some(commit.to_string()) }
    }

    /// A cloud version on the page, read-only, as a snapshot is shown.
    fn preview_cloud(&mut self, commit: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some((key, rel)) = self.history.as_ref().and_then(|h| h.cloud_from.clone()) else { return };
        let name = format!("{CLOUD}{commit}");
        // Its contents, and the cloud version before it for the block marks (newest first, as the cloud lists them).
        let Some((sha, older)) = self.history.as_mut().and_then(|h| {
            h.selected = Some(name.clone()); h.error = None; h.blocked = None;
            let i = h.cloud.iter().position(|c| c.commit == commit)?;
            Some((h.cloud[i].sha.clone()?, h.cloud.get(i + 1).and_then(|c| c.sha.clone()).filter(|_| h.marks)))
        }) else { return };
        let task = crate::cloud::Cloud::version(&key, &sha, cx);
        let before = older.map(|o| crate::cloud::Cloud::version(&key, &o, cx));
        cx.spawn_in(window, async move |this, cx| {
            let r = task.await;
            let older = match before { Some(t) => t.await.ok(), None => None };
            let _ = this.update(cx, |w, cx| {
                if w.history.as_ref().and_then(|h| h.selected.as_deref()) != Some(name.as_str()) { return }
                let kind = fdl_core::merge_file::Kind::of_name(&rel);
                let doc = r.ok().and_then(|b| fdl_core::merge_file::parse_doc(&b, kind));
                let Some(doc) = doc else { return w.set_history_error(crate::l10n::tr("这个版本打不开", "This version can’t be opened").to_string(), cx) };
                let marks: HashMap<BlockId, Change> = older.and_then(|b| fdl_core::merge_file::parse_doc(&b, kind))
                    .map(|o| fdl_core::changes::block_changes(&o, &doc)).unwrap_or_default().into_iter().collect();
                if w.preview.is_none() && let Some(ed) = &w.editor {
                    let e = ed.read(cx);
                    w.preview = Some(Preview { core: e.core.clone(), reading: e.read_only, name: name.clone() });
                }
                if let Some(ed) = &w.editor {
                    ed.update(cx, |e, cx| {
                        e.receive_document(&Core::new(doc), cx);
                        e.set_read_only(true, cx);
                        e.set_preview(true, cx);
                        e.diff_marks = (!marks.is_empty()).then_some(marks);
                        e.list.scroll_to(ListOffset { item_ix: 0, offset_in_item: px(0.) });
                        cx.notify();
                    });
                }
                if let Some(p) = w.preview.as_mut() { p.name = name.clone() }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    /// 恢复此版本 on a cloud version: back to the live page, then the version written over it as one edit.
    fn restore_cloud(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = self.preview.as_ref().and(self.editor.as_ref()).map(|ed| ed.read(cx).core.doc.clone()) else { return };
        self.close_history(cx);
        if let Some(ed) = self.editor.clone() {
            ed.update(cx, |e, cx| { e.core.replace_document(doc); e.changed(window, cx); });
        }
        self.show_toast_kind(crate::editor_ui::ToastKind::Success, crate::l10n::tr("已恢复到所选版本", "Restored that version"), cx);
    }

    /// 撤回这一轮 / 撤回这次改动 on the selected cloud version: what it changed in this page undone,
    /// later edits kept (history_ops::revert, as `quiet revert`); written back as one edit, so ⌘Z takes it back.
    /// Where later edits touch the same blocks nothing is written until 仍然撤回 (`take`).
    #[cfg(not(target_family = "wasm"))]
    pub fn undo_cloud(&mut self, round: bool, take: bool, window: &mut Window, cx: &mut Context<Self>) {
        use fdl_core::history_ops as ops;
        let Some(h) = self.history.as_ref() else { return };
        let (Some(past), Some((_, rel)), Some(at)) = (h.past.clone(), h.cloud_from.clone(), h.selected.as_deref().and_then(cloud_commit)) else { return };
        let Some(v) = h.cloud.iter().find(|c| c.commit == at) else { return };
        let commit = v.commit.clone();
        let author = h.authors.get(&commit).cloned();
        let undo = match (round, author.as_ref().and_then(|a| a.1.clone())) {
            (true, Some(b)) => ops::Undo::Batch(b),
            (true, None) => return,
            _ => match past.commits.iter().position(|c| c.id == commit) { Some(i) => ops::Undo::Change(i), None => return },
        };
        let want = h.id.clone();
        // The page as it is now is what's merged with: save what's typed first.
        self.exit_preview(cx);
        self.flush(cx);
        let task = cx.background_executor().spawn({ let rel = rel.clone(); async move { past.revert(&undo, &|p| p == rel, &|_| take) } });
        cx.spawn_in(window, async move |this, cx| {
            let r = task.await;
            let _ = this.update_in(cx, |w, window, cx| {
                if w.history.as_ref().map(|h| h.id.as_str()) != Some(want.as_str()) { return }
                let r = match r { Ok(r) => r, Err(e) => return w.set_history_error(e.to_string(), cx) };
                if !r.left.is_empty() {
                    if let Some(h) = w.history.as_mut() { h.blocked = Some((round, commit)); }
                    return w.set_history_error(crate::l10n::tr("之后又改过同一段，没能自动撤回", "Edited again since; couldn’t undo it on its own").to_string(), cx);
                }
                let Some((_, bytes)) = r.writes.into_iter().find(|(p, _)| *p == rel) else {
                    return w.show_toast_kind(crate::editor_ui::ToastKind::Info, crate::l10n::tr("这一页已经是撤回后的样子", "This page already reads as it did before"), cx);
                };
                let Some(doc) = bytes.and_then(|b| fdl_core::merge_file::parse_doc(&b, fdl_core::merge_file::Kind::of_name(&rel))) else {
                    return w.set_history_error(crate::l10n::tr("这一页是那次新建的，撤回会把它删掉；要删请在文档菜单里删", "This page was made then; undoing would delete it — delete it from the page’s menu").to_string(), cx);
                };
                w.close_history(cx);
                if let Some(ed) = w.editor.clone() { ed.update(cx, |e, cx| { e.core.replace_document(doc); e.changed(window, cx); }); }
                let who = author.map(|a| writers_named(&a.0)).unwrap_or_default();
                let msg = if round { crate::localized_format!("已撤回{}的这一轮", "Undid {}’s round", spaced(who.split(" · ").next().unwrap_or(&who))) } else { crate::l10n::tr("已撤回这次改动", "Undid this change").to_string() };
                w.show_toast_kind(crate::editor_ui::ToastKind::Success, &msg, cx);
            });
        }).detach();
    }
    #[cfg(target_family = "wasm")]
    pub fn undo_cloud(&mut self, _round: bool, _take: bool, _window: &mut Window, _cx: &mut Context<Self>) {}

    /// 仍然撤回: the blocked undo again, later edits to those blocks dropped (they stay in the history).
    pub fn undo_anyway(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((round, commit)) = self.history.as_mut().and_then(|h| h.blocked.take()) else { return };
        if let Some(h) = self.history.as_mut() { h.selected = Some(format!("{CLOUD}{commit}")); h.error = None; }
        self.undo_cloud(round, true, window, cx);
    }
}
