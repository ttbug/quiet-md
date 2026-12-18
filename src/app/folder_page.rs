//! The window's side of `folder_page` (its `impl Workspace`): moved here from src/folder_page.rs,
//! which keeps the feature's own types and logic.
use crate::app::Workspace; use crate::shell::RowMenu;
use crate::l10n::display_title;
use crate::model::BlockKind;
use crate::store::Entry;
use crate::theme::Theme;
use crate::trash::{empty_state, list_header_text, row_hover, row_line};
use crate::design::{MenuItem, MenuSeparator, Popover};
use crate::design::Pointer;
use crate::ui::{ROW_RADIUS, icon, ui_text};
use gpui::{prelude::FluentBuilder, *};
use std::collections::HashMap;
use std::rc::Rc;
use crate::folder_page::{CARD_ROOT, GRIDS, SORT_ROW, SORT_SUB};
use crate::folder_page::{CHECK_ROOM, COLS, Col, GRID_ROOM, KEPT, Level, Order, PageSort, SORTS, SortDir, SortSpec, Thumb, ThumbContent, bs, card_grid, cell_text, entry_icon, grid_of, has_subpage_list, held_generation, hold, modified, parse_folder_sorts, release_visits, shared_level, sort_col, sort_glyph, table_srcs, tables_time, thumb_block, thumb_blocks, weight3};

/// Reads the grids `card_grid` was asked for this frame on the background executor (the file, its
/// view run, cut to what a card shows), and draws the window again as each comes in; the main
/// thread only lays the cut copy out.
fn fetch_card_grids(cx: &mut Context<Workspace>) {
    let asked = GRIDS.with(|g| { let mut g = g.borrow_mut(); let asked = std::mem::take(&mut g.asked); for (k, _, _, _) in &asked { g.reading.insert(k.clone()); } asked });
    let (rows, width) = crate::table::still::Thumb::room();
    for (key, r, time, root) in asked {
        let read = cx.background_executor().spawn({ let r = r.clone(); async move { let _s = crate::devtools::span("card-grid-read"); fdl_core::table::block_still(&root, &r, rows, width) } });
        cx.spawn(async move |this, cx| {
            let still = read.await;
            GRIDS.with(|g| {
                let mut g = g.borrow_mut();
                g.reading.remove(&key);
                let thumb = still.map(|s| crate::table::still::Thumb::new(s, &r, key.3));
                if g.done.len() >= KEPT && !g.done.contains_key(&key) && let Some(old) = g.done.iter().min_by_key(|(_, (_, _, used))| *used).map(|(k, _)| k.clone()) { g.done.remove(&old); }
                g.done.insert(key, (time, thumb, web_time::Instant::now()));
                g.arrived += 1;
            });
            let _ = this.update(cx, |_, cx| cx.notify());
        }).detach();
    }
}

/// Opens (`true`) or shuts a folder menu's 排序 submenu; true when that changed something.
pub(crate) type SortSubSet = Rc<dyn Fn(&mut Workspace, bool) -> bool>;

/// `SortSubSet` for a row's menu (a folder's, a top-level folder's): its `sub`.
pub(crate) fn row_sort_sub() -> SortSubSet {
    Rc::new(|w, on| w.row_menu.as_mut().filter(|m| m.sub != on).map(|m| m.sub = on).is_some())
}

/// `SortSubSet` for the page's 显示 menu.
pub(crate) fn view_sort_sub() -> SortSubSet {
    Rc::new(|w, on| { let changed = w.folder_page.sort_sub != on; w.folder_page.sort_sub = on; changed })
}

impl Workspace {
    /// In 批量管理 a click checks or unchecks; otherwise it opens.
    pub(crate) fn card_click(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.batch.is_none() { return self.open(id, window, cx) }
        if !self.in_batch_scope(id) { return }
        if !self.toggle_check(id) {
            self.show_toast_kind(crate::ui::ToastKind::Error, &crate::localized_format!("一次最多选择 {} 项", "Select up to {} items at a time", crate::sidebar::BATCH_LIMIT), cx);
        }
        cx.notify();
    }

    /// The row's / card's checkbox while 批量管理 is on.
    pub(crate) fn card_check(&self, e: &Entry) -> Option<crate::design::Checkbox> {
        use crate::sidebar::{BATCH_LIMIT, Check, checkbox};
        let sel = self.batch.as_ref().filter(|_| self.in_batch_scope(&e.id))?;
        let on = sel.contains(&e.id);
        Some(checkbox(if on { Check::On } else { Check::Off }, !on && sel.len() >= BATCH_LIMIT))
    }

    /// One level of the tree as a folder's page shows it.
    /// Cards show no body, links or reminders: the entries come without them (`tree::face`).
    pub(crate) fn level_entries(&self, parent: Option<&str>) -> Rc<Vec<Entry>> {
        let (key, order) = (self.list_key(), self.level_order(parent));
        let mut level = self.folder_page.level.borrow_mut();
        if let Some(l) = level.as_ref().filter(|l| l.key == key && l.order == order && l.parent.as_deref() == parent) { return l.entries.clone(); }
        let entries = shared_level(&self.entries.shared(), parent, order);
        *level = Some(Level { key, parent: parent.map(str::to_string), order, entries: entries.clone() });
        entries
    }

    /// The order the rows under `parent` show in: the nearest folder set on its own
    /// (文件夹级排序) wins, else the global one — the sidebar's tree and the folder
    /// page both sort through this, so the two lists agree.
    pub(crate) fn level_order(&self, parent: Option<&str>) -> Order {
        self.folder_page.effective_order(parent, &self.entries)
    }

    /// Numbers the pages not yet placed by hand. `record`: as an undo step of its own (picking
    /// 手动排序); opening a folder (`open_folder`) writes it into whatever is being recorded, so
    /// ⌘Z never first undoes a renumbering nobody sees.
    pub(crate) fn prepare_manual_order(&mut self, record: bool, cx: &mut Context<Self>) -> bool {
        if self.tree_writes_pending() { return false; }
        let previous = self.store.track_file_changes();
        match self.store.initialize_manual_order() {
            Err(e) => { self.show_toast_kind(crate::ui::ToastKind::Error, &e.to_string(), cx); return false; }
            // Already in order: nothing written, the rows stand.
            Ok(false) => return true,
            Ok(true) => self.entries.set(self.store.list()),
        }
        if record { self.remember_files(previous, crate::l10n::tr("初始化手动排序", "Initialize manual order")); }
        true
    }

    pub(crate) fn manual_page_sort(&self) -> bool { self.folder_page.sort == PageSort::Manual }

    /// What the lists' cached orders depend on: the entries and the visits held (`HELD`).
    pub(crate) fn list_key(&self) -> (u64, u64) { (self.entries.generation(), held_generation()) }

    /// Before `store.touch(id)`: under 最近访问时间 the item keeps sorting by its visit until now.
    /// The order that matters is the one of the level the row is shown in — a folder the
    /// entry sits in may sort by visits on its own while the global setting does not.
    pub(crate) fn hold_visit(&self, id: &str) {
        let Some(e) = self.entries.iter().find(|e| e.id == id) else { return };
        if self.level_order(e.meta.parent.as_deref()).field != PageSort::Visited { return }
        hold(e)
    }

    /// A list header: clicking it sorts by that column; clicking the sorted
    /// one flips the direction. Headers without an order are not clickable.
    fn sort_head(&self, id: SharedString, label: &'static str, sorted: bool, on: Option<PageSort>, order: Order, cx: &mut Context<Self>) -> Stateful<Div> {
        let dir = order.dir;
        div()
            .id(id)
            .relative()
            .px(px(4.))
            .flex()
            .items_center()
            .gap(px(4.))
            .rounded(px(ROW_RADIUS))
            .text_size(px(13.))
            .line_height(px(24.))
            .text_color(if sorted { Theme::text() } else { list_header_text() })
            .when(sorted, |d| d.font_weight(FontWeight::SEMIBOLD))
            .when(on.is_some(), |d| d.cursor_control().hover(|s| s.bg(Theme::fill_hover())))
            .child(crate::l10n::label(label))
            .when(sorted, |d| d.child(sort_glyph(dir, 12.)))
            .when_some(on, |d, field| d.on_click(cx.listener(move |w, _, _, cx| w.sort_open_folder(field, cx))))
    }

    /// A column header on the open folder's page edits the order the page shows, where it is
    /// set: the folder's own sort, or the ancestor's it follows; otherwise (手动排序 too) the
    /// global order, as the header always did. A header never gives a folder a sort of its own.
    fn sort_open_folder(&mut self, field: PageSort, cx: &mut Context<Self>) {
        let owner = self.folder_page.sort_owner(self.folder_current.as_deref(), &self.entries).map(str::to_string);
        let Some((owner, own)) = owner.and_then(|o| Some((o.clone(), self.folder_page.own_sort(&o)?))) else { return self.sort_by(field, cx) };
        let dir = if own.field == field { own.dir.flip() } else { field.default_dir() };
        self.set_folder_sort(&owner, Some(SortSpec { field, dir }), cx);
    }

    /// Pick or clear (`None`: 跟随全局) a folder's own sort (文件夹级排序).
    pub(crate) fn set_folder_sort(&mut self, folder: &str, spec: Option<SortSpec>, cx: &mut Context<Self>) {
        self.folder_page.set_override(folder, spec);
        // A sort picked shows everything in it, the latest visits too.
        release_visits(None);
        self.save_page_view();
        self.folder_page.folder_grid_scroll.scroll_to_item(0, ScrollStrategy::Top);
        self.folder_page.folder_list_scroll.scroll_to_item(0, ScrollStrategy::Top);
        // a radio row: the menu stays (Base UI's `closeOnClick` off), the order shows behind it
        cx.notify();
    }

    /// A folder menu's 排序 row (文件夹级排序), `label` for its menu; its submenu (`folder_sort_sub`)
    /// is `open`. Off under 手动排序, which uses no folder's own sort.
    pub(crate) fn folder_sort_row(&self, id: &'static str, label: &'static str, open: bool, set: SortSubSet, cx: &mut Context<Self>) -> MenuItem {
        let manual = self.folder_page.sort == PageSort::Manual;
        let (hover, key, click) = (set.clone(), set.clone(), set);
        // a finger on the greyed row learns why (`open_folder_sort`)
        MenuItem::new(id).icon("sort-down").label(label).submenu(true).open(open && !manual).disabled(manual && !crate::design::touch())
            .child(canvas(|b, _, _| SORT_ROW.with(|r| r.set(Some(b))), |_, _, _, _| {}).absolute().inset_0())
            .on_hover(crate::design::sub_hover(cx.listener(move |w, on: &bool, window, cx| { if *on && !w.phone(window) && hover(w, true) { cx.notify(); } })))
            .opens(crate::app::docmenu::on_ws(cx, move |w, cx| { key(w, true); cx.notify(); }))
            // A click opens it too (Radix's sub-trigger), which is all a finger has: a tap leaves no
            // pointer resting on the row for the hover to open it (a phone's 显示 › 仅此文件夹 never did).
            // A phone has no room beside the menu: its sheet (`folder_sort_sheet`) in their place.
            .on_click(cx.listener(move |w, _, window, cx| {
                if w.phone(window) {
                    let id = w.row_menu.as_ref().filter(|m| m.from.is_none()).map(|m| m.id.clone()).or_else(|| w.folder_current.clone());
                    if let Some(id) = id { w.open_folder_sort(&id, cx) }
                } else if !manual { click(w, true); cx.notify(); }
            }))
    }

    /// For the menu holding the 排序 row: the pointer on any other row shuts its submenu (Radix),
    /// after the grace on the way to it (`design::sub_move`).
    pub(crate) fn sort_sub_shut(&self, set: SortSubSet, cx: &mut Context<Self>) -> impl Fn(&MouseMoveEvent, &mut Window, &mut App) + 'static {
        crate::design::sub_move(cx.listener(move |w, ev: &MouseMoveEvent, _, cx| {
            if SORT_ROW.with(|r| r.get()).is_some_and(|b| b.contains(&ev.position)) { return }
            if set(w, false) { cx.notify(); }
        }))
    }

    /// The 排序 row's submenu, beside the row, when `open`: 跟随全局, the five automatic orders,
    /// and 升序 / 降序 once `folder` sorts on its own. Picking the order it has flips it, as the
    /// global rows do.
    pub(crate) fn folder_sort_sub(&self, folder: &str, open: bool, set: SortSubSet, cx: &mut Context<Self>) -> Option<AnyElement> {
        let row = SORT_ROW.with(|r| r.get()).filter(|_| open && self.folder_page.sort != PageSort::Manual);
        let Some(row) = row else { SORT_SUB.with(|s| s.set(None)); return None };
        let pad = px(crate::design::menu::PAD);
        let own = self.folder_page.own_sort(folder);
        // the menu's span across, its top a row's padding above this one: the first row levels with it;
        // lifted as far as it would reach under a phone's home indicator (the window only snaps a menu
        // back that runs off its edge, not one that stops in the safe area)
        use crate::design::menu::{PAD, ROW_H, SEP_H};
        let h = 2. * PAD + if own.is_some() { 8. * ROW_H + 2. * SEP_H } else { 6. * ROW_H + SEP_H };
        let top = row.top() - px(crate::design::menu::SUB_RISE);
        let top = top - px((h - crate::design::room(point(row.left(), top), Anchor::TopLeft)).max(0.));
        let span = Bounds::new(point(row.left() - pad, top), size(row.size.width + pad * 2., px(0.)));
        let follow = folder.to_string();
        let mut sub = Popover::new("folder-sort-sub").menu().submenu().w(px(crate::design::menu_w::SM))
            .keyboard(crate::app::docmenu::on_ws(cx, move |w, cx| { set(w, false); cx.notify(); }))
            .child(canvas(|b, _, _| SORT_SUB.with(|s| s.set(Some(b))), |_, _, _, _| {}).absolute().inset_0())
            .child(MenuItem::new("folder-sort-follow").label(crate::l10n::tr("跟随全局", "Follow global")).checked(own.is_none())
                .on_click(cx.listener(move |w, _, _, cx| w.set_folder_sort(&follow, None, cx))))
            .child(MenuSeparator::new());
        for (index, field) in SORTS[1..].iter().copied().enumerate() {
            let f = folder.to_string();
            sub = sub.child(MenuItem::new(SharedString::from(format!("folder-sort-{index}"))).label(crate::l10n::label(field.label()))
                .checked(own.is_some_and(|s| s.field == field))
                .on_click(cx.listener(move |w, _, _, cx| {
                    let dir = match w.folder_page.own_sort(&f) { Some(s) if s.field == field => s.dir.flip(), _ => field.default_dir() };
                    w.set_folder_sort(&f, Some(SortSpec { field, dir }), cx);
                })));
        }
        if let Some(spec) = own {
            sub = sub.child(MenuSeparator::new());
            for (index, dir) in [SortDir::Asc, SortDir::Desc].into_iter().enumerate() {
                let f = folder.to_string();
                sub = sub.child(MenuItem::new(SharedString::from(format!("folder-dir-{index}"))).label(dir.label()).checked(spec.dir == dir)
                    .on_click(cx.listener(move |w, _, _, cx| w.set_folder_sort(&f, Some(SortSpec { field: spec.field, dir }), cx))));
            }
        }
        Some(deferred(crate::design::beside(span, crate::design::menu::SUB_GAP, false).child(sub)).with_priority(2).into_any_element())
    }

    /// A phone: `folder`'s own sort, in a sheet. Under 手动排序 no folder has one, which it says.
    pub(crate) fn open_folder_sort(&mut self, folder: &str, cx: &mut Context<Self>) {
        self.row_menu = None;
        self.folder_page.view_menu = false;
        if self.folder_page.sort == PageSort::Manual {
            self.show_toast(crate::l10n::tr("手动排序时，文件夹不能单独排序", "Folders can’t sort on their own while pages are sorted manually"), cx);
        } else { self.folder_page.sort_sheet = Some(folder.to_string()); }
        cx.notify();
    }

    /// The sheet `open_folder_sort` brings up: what `folder_sort_sub` lists. A pick shows behind it
    /// at once and the sheet stays, so the direction can be picked after the order.
    pub(crate) fn folder_sort_sheet(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let folder = self.folder_page.sort_sheet.clone().filter(|_| self.phone(window))?;
        let own = self.folder_page.own_sort(&folder);
        let pick = |id: SharedString, label: SharedString, on: bool, spec: Option<SortSpec>| {
            let f = folder.clone();
            MenuItem::new(id).label(label).checked(on).on_click(cx.listener(move |w, _, _, cx| {
                crate::platform::haptic(crate::platform::Haptic::Selection);
                w.set_folder_sort(&f, spec, cx);
            })).into_any_element()
        };
        let mut rows = vec![pick("folder-sort-follow".into(), crate::l10n::tr("跟随全局", "Follow global").into(), own.is_none(), None), MenuSeparator::new().into_any_element()];
        for (index, field) in SORTS[1..].iter().copied().enumerate() {
            let on = own.filter(|s| s.field == field);
            rows.push(pick(format!("folder-sort-{index}").into(), crate::l10n::label(field.label()).into(), on.is_some(), Some(on.unwrap_or(SortSpec { field, dir: field.default_dir() }))));
        }
        if let Some(spec) = own {
            rows.push(MenuSeparator::new().into_any_element());
            for (index, dir) in [SortDir::Asc, SortDir::Desc].into_iter().enumerate() {
                rows.push(pick(format!("folder-dir-{index}").into(), dir.label().into(), spec.dir == dir, Some(SortSpec { field: spec.field, dir })));
            }
        }
        let name = self.entries.iter().find(|e| e.id == folder).map(|e| display_title(&e.title).to_string()).unwrap_or_default();
        let title = crate::localized_format!("「{}」的排序", "Sort “{}”", name);
        Some(crate::settings::phone_sheet("folder-sort-sheet", title.into(), false, crate::settings::sheet_rows("folder-sort-list", rows), |w, _, cx| { w.folder_page.sort_sheet = None; cx.notify(); }, window, cx))
    }

    /// Pick a sort field. Picking the current one flips 升序 / 降序; picking
    /// 手动排序 freezes the order shown right now, so later edits cannot
    /// reshuffle it.
    pub(crate) fn sort_by(&mut self, field: PageSort, cx: &mut Context<Self>) {
        if field == PageSort::Manual {
            if self.folder_page.sort != PageSort::Manual && !self.prepare_manual_order(true, cx) { return; }
            self.folder_page.sort = PageSort::Manual;
        } else if self.folder_page.sort == field {
            self.folder_page.sort_dir = self.folder_page.sort_dir.flip();
        } else {
            self.folder_page.sort = field;
            self.folder_page.sort_dir = field.default_dir();
        }
        // A sort picked shows everything in it, the latest visits too.
        release_visits(None);
        self.save_page_view();
        self.folder_page.folder_grid_scroll.scroll_to_item(0, ScrollStrategy::Top);
        self.folder_page.folder_list_scroll.scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }

    fn thumb(&self, e: &Entry) -> Thumb {
        let root = self.store.top_of(&e.id).and_then(|k| self.store.top_path(&k));
        let was = CARD_ROOT.with(|r| r.replace(root));
        let t = self.thumb_in(e);
        CARD_ROOT.with(|r| *r.borrow_mut() = was);
        t
    }

    fn thumb_in(&self, e: &Entry) -> Thumb {
        use std::hash::{Hash, Hasher};
        let mut stamp = rustc_hash::FxHasher::default();
        e.meta.modified.hash(&mut stamp);
        crate::prefs::feishu().hash(&mut stamp);
        // a 数据库's rows live in its file, saved apart from the index: its time is the card's too
        let file_time = (e.meta.kind == crate::doc_kind::DocKind::Table).then(|| self.store.file_path(&e.id).and_then(|p| modified(&p))).flatten();
        file_time.hash(&mut stamp);
        // and a page's embedded tables: a row changed there redraws the card
        let cached_tables = self.folder_page.thumbs.borrow().get(&e.id).map(|(_, t, _)| tables_time(&t.tables)).unwrap_or(0);
        let mut page_stamp = stamp.clone();
        cached_tables.hash(&mut stamp);
        let base_stamp = stamp.finish();
        // If the preview contains no sibling subpages, modified + settings uniquely
        // identifies it without rebuilding the whole tree on every frame.
        let listed = (self.entries.generation(), base_stamp);
        if let Some((m, t, used)) = self.folder_page.thumbs.borrow_mut().get_mut(&e.id)
            && (if t.has_subpages { t.listed == listed } else { *m == base_stamp }) { *used = web_time::Instant::now(); return t.clone(); }
        // A phone's cards: not read and laid out in the frame that scrolls the card in. What
        // it showed last (or its title alone) stands in until `pump_thumbs` has built it.
        if self.folder_page.thumb_deferred.get() {
            let mut q = self.folder_page.thumb_queue.borrow_mut();
            let waits = self.folder_page.thumb_failed.borrow().get(&e.id).is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(2));
            if !waits && !q.contains(&e.id) { q.push(e.id.clone()); }
            return self.folder_page.thumbs.borrow().get(&e.id).map(|(_, t, _)| t.clone()).unwrap_or_else(|| Rc::new(ThumbContent { blocks: vec![], eqnos: HashMap::new(), grids: HashMap::new(), has_subpages: false, tables: vec![], listed: (0, 0) }));
        }
        // A child-page list shows the other pages in the document's folder, as in
        // the open document (`sync_sub_pages`).
        let tree = crate::tree::Tree::new(&self.entries);
        // A document with children (a folder's 正文) lists them.
        let level = if e.note.is_some() { Some(e.id.as_str()) } else { e.meta.parent.as_deref() };
        let children: Vec<&Entry> = tree.children(level).iter().copied().filter(|p| p.id != e.id).collect();
        let mut full_stamp = rustc_hash::FxHasher::default();
        e.meta.modified.hash(&mut full_stamp);
        file_time.hash(&mut full_stamp);
        crate::prefs::feishu().hash(&mut full_stamp);
        for child in &children { (&child.id, &child.title, &child.icon).hash(&mut full_stamp); }
        let mut children_stamp = full_stamp.clone();
        cached_tables.hash(&mut full_stamp);
        let full_stamp = full_stamp.finish();
        if let Some((m, t, used)) = self.folder_page.thumbs.borrow_mut().get_mut(&e.id)
            && *m == full_stamp {
            *used = web_time::Instant::now();
            if t.has_subpages && t.listed != listed { *t = Rc::new(ThumbContent { blocks: t.blocks.clone(), eqnos: t.eqnos.clone(), grids: t.grids.clone(), has_subpages: true, tables: t.tables.clone(), listed }); }
            return t.clone();
        }
        let _s = crate::devtools::span("thumb-miss");
        // The derived rows exist only in this preview tree and never enter the editor/store.
        fn subpages(blocks: &mut [crate::model::Block], entries: &[&Entry], budget: &mut usize) {
            for b in blocks {
                if matches!(b.kind, BlockKind::SubPageList) {
                    b.children = entries.iter().take(*budget).map(|e| crate::model::Block::text(&format!("{}{}", e.icon.as_ref().map(|i| format!("{i} ")).unwrap_or_default(), display_title(&e.title)))).collect();
                    *budget -= b.children.len();
                } else {
                    subpages(&mut b.children, entries, budget);
                    if let BlockKind::Table(t) = &mut b.kind { for row in &mut t.rows { for cell in row { subpages(&mut cell.blocks, entries, budget); } } }
                }
            }
        }
        // A phone's card is half a desktop one: what fits on it is all that is laid out.
        let mut budget = if crate::design::touch() { 8 } else { 32 };
        let (mut eqnos, mut grids) = (HashMap::new(), HashMap::new());
        let doc = { let _s = crate::devtools::span("thumb-load"); self.store.load(e.note.as_deref().unwrap_or(&e.id)) };
        let loaded = doc.as_ref().map(|doc| {
            // a table file: its grid, the card's whole face (its title is the card's)
            if e.meta.kind == crate::doc_kind::DocKind::Table {
                return doc.blocks.iter().filter_map(|b| match &b.kind {
                    BlockKind::DataTable(r) => { let g = card_grid(r, false)?; let copy = b.clone(); grids.insert(copy.id, g); Some(copy) }
                    _ => None,
                }).collect();
            }
            let numbers = crate::editor::equation_numbers(doc);
            thumb_blocks(&doc.blocks, &mut budget, 0, &numbers, &mut eqnos, &mut grids)
        });
        let read = loaded.is_ok();
        let mut blocks = loaded.unwrap_or_default();
        let has_subpages = has_subpage_list(&blocks);
        if has_subpages { subpages(&mut blocks, &children, &mut budget); }
        let mut tables = vec![];
        if let Ok(doc) = &doc { table_srcs(&doc.blocks, &mut tables); }
        // stamped with the tables just found, so the next frame finds it
        let tt = tables_time(&tables);
        let stamp = if has_subpages { tt.hash(&mut children_stamp); children_stamp.finish() } else { tt.hash(&mut page_stamp); page_stamp.finish() };
        let t: Thumb = Rc::new(ThumbContent { blocks, eqnos, grids, has_subpages, tables, listed });
        // A failed read (mid-write by another process, still in iCloud) is not
        // remembered: the card would stay blank until the document changes.
        if !read { return t; }
        let mut thumbs = self.folder_page.thumbs.borrow_mut();
        // Keep recent previews warm without retaining every document ever visited.
        if thumbs.len() >= 128 && !thumbs.contains_key(&e.id) {
            let oldest = thumbs.iter().min_by_key(|(_, (_, _, used))| *used).map(|(id, _)| id.clone());
            if let Some(id) = oldest { thumbs.remove(&id); }
        }
        thumbs.insert(e.id.clone(), (stamp, t.clone(), web_time::Instant::now()));
        t
    }

    /// Builds the previews a phone's cards asked for, one document a turn, each file read
    /// off the UI thread first: scrolling never waits for a card's document.
    pub(crate) fn pump_thumbs(&mut self, cx: &mut Context<Self>) {
        if self.folder_page.thumb_task.is_some() || self.folder_page.thumb_queue.borrow().is_empty() { return }
        self.folder_page.thumb_task = Some(cx.spawn(async move |this, cx| {
            loop {
                // The card asked for last is the one on screen now.
                let Ok(Some((id, path))) = this.update(cx, |w, _| { let id = w.folder_page.thumb_queue.borrow_mut().pop()?; let path = w.store.file_path(&id); Some((id, path)) }) else { break };
                // Warms the file for the read below.
                if let Some(path) = path { cx.background_executor().spawn(async move { let _ = std::fs::read(path); }).await; }
                let built = this.update(cx, |w, cx| {
                    let Some(e) = w.entries.iter().find(|e| e.id == id).cloned() else { return };
                    let was = w.folder_page.thumb_deferred.replace(false);
                    let _ = w.thumb(&e);
                    w.folder_page.thumb_deferred.set(was);
                    // the 数据库 grids it asked for, read off the main thread (the grid view does this per frame)
                    fetch_card_grids(cx);
                    if w.folder_page.thumbs.borrow().contains_key(&id) { w.folder_page.thumb_failed.borrow_mut().remove(&id); } else { w.folder_page.thumb_failed.borrow_mut().insert(id.clone(), web_time::Instant::now()); }
                    cx.notify();
                });
                if built.is_err() { break }
                cx.background_executor().timer(std::time::Duration::from_millis(1)).await;
            }
            let _ = this.update(cx, |w, _| w.folder_page.thumb_task = None);
        }));
    }

    /// The grid's scroll position (a carried card scrolls it).
    pub(crate) fn page_grid_scroll(&self) -> ScrollHandle { self.folder_page.folder_grid_scroll.0.borrow().base_handle.clone() }

    /// Folder pages as cards: the desktop's choice, or on a phone the folder's view as near as
    /// a phone shows it (`phone_list`; 批量管理 there keeps the cards it had).
    pub(crate) fn shows_grid(&self, window: &Window) -> bool {
        if crate::theme::compact(f32::from(window.viewport_size().width)) { !self.phone_list() || self.batch.is_some() } else { self.folder_page.grid }
    }

    fn open_row_menu(&mut self, id: &str, key: &str, cx: &mut Context<Self>) {
        let b = self.more_bounds.borrow().get(key).copied();
        let Some(b) = b else { return };
        let (pos, corner) = crate::design::hang(b, crate::design::Align::End, None);
        self.row_menu = Some(RowMenu { id: id.to_string(), pos, corner, sub: false, batch: false, from: Some(key.to_string()) });
        cx.notify();
    }

    pub(crate) fn card_more(&self, e: &Entry, key: String, cx: &mut Context<Self>) -> crate::design::Button {
        let id = e.id.clone();
        let (rec, k2) = (self.more_bounds.clone(), key.clone());
        let open = self.row_menu.as_ref().is_some_and(|m| m.id == e.id && m.from.as_deref() == Some(key.as_str()));
        crate::design::Button::ghost(SharedString::from(key.clone()))
            .sized(crate::design::ButtonSize::Xs)
            .relative()
            .icon("ellipsis")
            .has_popup().selected(open)
            .child(canvas(move |b, _, _| {
                rec.borrow_mut().insert(key.clone(), b);
            }, |_, _, _, _| {}).absolute().inset_0())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |w, _, _, cx| {
                cx.stop_propagation();
                w.open_row_menu(&id, &k2, cx);
            }))
    }

    /// A newly opened folder page starts at its top.
    pub(crate) fn reset_folder_scroll(&self) {
        self.folder_page.folder_grid_scroll.scroll_to_item(0, ScrollStrategy::Top);
        self.folder_page.folder_list_scroll.scroll_to_item(0, ScrollStrategy::Top);
        self.folder_page.masonry.scroll.set_offset(point(px(0.), px(0.)));
    }

    /// The folder pages' view and sort order are remembered (`settings.json`).
    pub(crate) fn load_page_view(&mut self) {
        let s = self.store.settings();
        self.folder_page.grid = grid_of(&s);
        self.folder_page.hidden_cols = COLS.into_iter().filter(|c| s.page_hidden_cols.iter().any(|k| k == c.key())).collect();
        self.folder_page.folders_first = s.page_folders_first.unwrap_or(true);
        // Never set: 手动排序, the sidebar's own order; one picked stays as it was saved.
        self.folder_page.sort = s.page_sort.as_deref().map(PageSort::of).unwrap_or(PageSort::Manual);
        release_visits(None);
        // Settings from before directions existed keep the order they used to show.
        self.folder_page.sort_dir = s.page_sort_dir.as_deref().map(SortDir::of).unwrap_or_else(|| self.folder_page.sort.default_dir());
        // 文件夹级排序: unknown orders are not used, and they and stale folder ids are saved back as they were.
        self.folder_page.overrides = Rc::new(parse_folder_sorts(&s.folder_sorts));
        self.folder_page.saved_sorts = s.folder_sorts;
        self.store.set_place_by_hand(self.folder_page.sort == PageSort::Manual);
    }

    pub(crate) fn save_page_view(&mut self) {
        let mut s = self.store.settings();
        s.page_folders_first = Some(self.folder_page.folders_first);
        s.page_phone_list = false;
        s.page_hidden_cols = self.folder_page.hidden_cols.iter().map(|c| c.key().to_string()).collect();
        (s.page_list, s.page_sort) = (!self.folder_page.grid, Some(self.folder_page.sort.key().to_string()));
        s.page_sort_dir = Some(self.folder_page.sort_dir.key().to_string());
        s.folder_sorts = self.folder_page.saved_sorts.clone();
        self.store.set_place_by_hand(self.folder_page.sort == PageSort::Manual);
        if let Err(e) = self.store.save_settings(&s) { eprintln!("无法保存文件夹视图：{e}"); }
    }

    /// No folder open (2.8): nothing to list or sort, a way to open one.
    pub(crate) fn render_empty(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let header = crate::app::regions::page_header_with(self, div(), 18., cx);
        div().flex_1().min_w_0().h_full().flex().flex_col().child(header).child(self.empty_main(cx)).into_any_element()
    }

    fn page_row_lit(&self, entry: &Entry) -> bool {
        self.folder_page.list_hover.as_ref().is_some_and(|h| *h == format!("page-row-{}", entry.id))
            || self.row_menu.as_ref().is_some_and(|m| m.id == entry.id)
    }

    pub(crate) fn render_page_list(&self, entries: &Rc<Vec<Entry>>, cx: &mut Context<Self>) -> AnyElement {
        let list_scroll = &self.folder_page.folder_list_scroll;
        self.page_nav.cols.set(1);
        let cols: Vec<Col> = COLS.into_iter().filter(|c| !self.folder_page.hidden_cols.contains(c)).collect();
        // The arrows and the lit title follow the order shown (文件夹级排序 included).
        let order = self.level_order(self.folder_current.as_deref());
        let sort = sort_col(order);
        // The title is sized at about three times a column.
        let title_cell = || div().flex_grow_1().flex_shrink_1().flex_basis(relative(0.)).min_w(px(200.));
        let col_cell = || div().flex_grow_1().flex_shrink_1().flex_basis(relative(0.)).max_w(px(240.)).min_w(px(120.));
        // The list: 13pt tertiary headers over a hairline; the
        // sorted column in the text colour, semibold, with its arrow.
        // A row is lit while hovered or holding its menu; the lines touching it hide.
        // its top where the grid's first row starts, 64pt down the window
        let mut header = div()
            .h(px(33.))
            .mt(px(8.))
            .flex_none()
            .flex()
            .items_center()
            .border_b_1()
            .border_color(row_line(entries.first().is_some_and(|e| self.page_row_lit(e))))
            .child(
                weight3(title_cell()).pl(px(20.)).child(
                    self.sort_head(SharedString::from("page-col-title"), "标题", order.field == PageSort::Title, Some(PageSort::Title), order, cx),
                ),
            );
        for c in &cols {
            let sorted = sort == Some(*c);
            header = header.child(
                col_cell().pl(px(20.)).child(
                    self.sort_head(SharedString::from(format!("page-col-{}", c.label())), c.label(), sorted, c.sort(), order, cx),
                ),
            );
        }
        header = header.child(div().w(px(60.)).flex_none());
        let entries = entries.clone();
        // Nothing here: the illustration in the rows' place, as before the rows were virtual.
        let rows = if entries.is_empty() {
            div().id("page-rows").flex_1().min_h_0().overflow_y_scroll().track_scroll(&list_scroll.0.borrow().base_handle).px(px(24.)).pb(px(24.))
                .child(div().pt(px(72.)).child(empty_state("illus/empty-list.svg", crate::l10n::text("当前列表暂无内容")))).into_any_element()
        } else { uniform_list("page-rows", entries.len(), cx.processor(move |ws, range: std::ops::Range<usize>, _, cx| {
            ws.folder_page.folders.clear_row_bounds();
            range.map(|i| {
                let e = &entries[i];
                let (id, id2, arm) = (e.id.clone(), e.id.clone(), e.id.clone());
                let menu_on = ws.row_menu.as_ref().is_some_and(|m| m.id == e.id);
                let check = ws.card_check(e);
                let key = SharedString::from(format!("page-row-{}", e.id));
                // Carried away: its place an empty row, as a card's is.
                if ws.card_dragging(&e.id) {
                    let slot = div().id(key).relative().h(px(56.)).child(ws.record_card(&e.id))
                        .child(div().absolute().inset_0().rounded(px(ROW_RADIUS)).bg(Theme::fill_hover()));
                    return div().px(px(24.)).child(ws.card_motion(&e.id, slot.into_any_element())).into_any_element();
                }
                let over = ws.card_drop_over(&e.id);
                let mut row = div()
                    .id(key.clone())
                    .relative().child(ws.record_card(&e.id)).children(crate::devtools::anchor_probe(format!("list:{}", display_title(&e.title))))
                    .when(check.is_none(), |d| d.on_mouse_down(MouseButton::Left, cx.listener(move |w, ev: &MouseDownEvent, _, cx| w.arm_card_drag(&arm, ev.position, cx))))
                    // Touch: a long press picks the row up, as a card's.
                    .when(check.is_none() && crate::design::touch(), |d| d.child(ws.doc_card_hold(&e.id, cx)))
                    .when(over, |d| d.bg(Theme::sidebar_drop()).rounded(px(ROW_RADIUS)))
                    .h(px(56.))
                    .flex()
                    .items_center()
                    .when(i > 0, |d| d.border_t_1().border_color(row_line(ws.page_row_lit(&entries[i - 1]) || ws.page_row_lit(e))))
                    .cursor_default()
                    .hover(row_hover)
                    .on_hover(cx.listener(move |w, on: &bool, _, cx| if w.folder_page.hover_row(&key, *on) { cx.notify() }))
                    .when(menu_on, |d| d.bg(Theme::fill_hover()).rounded(px(ROW_RADIUS)))
                    .on_mouse_up(MouseButton::Middle, cx.listener({ let id = id.clone(); move |w, _, window, cx| if w.batch.is_none() { w.open_in(&id, crate::shell::OpenIn::Behind, window, cx); } }))
                    .on_click(cx.listener(move |w, ev: &ClickEvent, window, cx| if ev.modifiers().secondary(cx) && w.batch.is_none() { w.open_in(&id, crate::shell::OpenIn::Behind, window, cx); } else { w.card_click(&id, window, cx) }))
                    .when(check.is_none(), |d| d.on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |w, ev: &MouseDownEvent, _, cx| {
                            w.row_menu = Some(RowMenu { id: id2.clone(), pos: crate::design::menu::at_pointer(ev.position), corner: Anchor::TopLeft, sub: false, batch: false, from: None });
                            cx.notify();
                        }),
                    ))
                    .child(
                        weight3(title_cell())
                            .pl(px(24.))
                            .pr(px(16.))
                            .flex()
                            .items_center()
                            .when_some(check, |d, c| d.child(c.mr(px(12.))))
                            .child(entry_icon(e))
                            .child(div().min_w_0().text_size(px(15.)).line_height(px(22.)).overflow_hidden().whitespace_nowrap().text_ellipsis().child(ui_text(display_title(&e.title))))
                            .when(e.meta.pinned, |d| d.child(icon("pin-filled", 14., Theme::pinned()).ml(px(6.)))),
                    );
                for c in &cols {
                    row = row.child(col_cell().pl(px(24.)).text_size(px(13.)).text_color(Theme::text_caption()).whitespace_nowrap().overflow_hidden().child(cell_text(e, *c)));
                }
                row = row.child(div().w(px(60.)).flex_none().flex().justify_end().pr(px(12.)).when(ws.batch.is_none(), |d| d.child(ws.card_more(e, format!("page-more-{}", e.id), cx))));
                div().px(px(24.)).child(ws.card_motion(&e.id, row.into_any_element())).into_any_element()
            }).collect::<Vec<_>>()
        })).flex_1().min_h_0().pb(px(24.)).track_scroll(list_scroll).into_any_element() };
        div().flex_1().min_h_0().flex().flex_col().child(header.mx(px(24.)))
            .child(div().relative().flex_1().min_h_0().flex().flex_col()
                .on_mouse_move(cx.listener(|w, ev: &MouseMoveEvent, _, cx| w.track_card_press(ev, cx)))
                .child(rows).child(self.folder_page.list_scrollbar.render(&list_scroll.0.borrow().base_handle))).into_any_element()
    }

    pub(crate) fn render_page_grid(&self, entries: &Rc<Vec<Entry>>, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let grid_scroll = &self.folder_page.folder_grid_scroll;
        let main_w = self.pane_w(window);
        let avail = (main_w - 48.).max(1.);
        let entries = entries.clone();
        let mixed = entries.iter().any(|e| e.meta.folder.is_some() && e.note.is_none());
        // Folders spill past their cell (shadow, tab, the front flaring open), so
        // a level holding them gets more air between cells.
        let gap = if mixed { 24. } else { 16. };
        let wide_cols = (((avail + gap) / (200. + gap)).floor() as usize).max(1);
        let n = if wide_cols >= 4 { (((avail + gap) / (240. + gap)).floor() as usize).max(4) } else { (((avail + gap) / (160. + gap)).floor() as usize).clamp(1, 3) };
        // A card is always 5:6 at its column's width, a folder's too: its tab
        // inside that height, so folders and documents share top and bottom
        // edges (the maintainer, 2026-11-27).
        let col_w = (avail - gap * (n - 1) as f32) / n as f32;
        let card_h = col_w * (6. / 5.);
        let rows = entries.len().div_ceil(n);
        self.page_nav.cols.set(n);
        let grid = uniform_list("page-grid-area", rows, cx.processor(move |workspace, range: std::ops::Range<usize>, window, cx| {
            let cards: Vec<AnyElement> = range.map(|row| {
                let start = row * n;
                let end = (start + n).min(entries.len());
                div().w_full().h(px(card_h + gap)).px(px(24.)).pb(px(gap))
                    .grid().grid_cols(n as u16).gap(px(gap))
                    .children(entries[start..end].iter().map(|e| {
                        // A folder with a 正文 is a document with child pages: a document's card (#357).
                        let card = if e.meta.folder.is_some() && e.note.is_none() { workspace.render_folder_card(e, col_w, card_h, window, cx) }
                        else { workspace.render_doc_card(e, card_h, cx) };
                        workspace.card_motion(&e.id, card)
                    }))
                    .into_any_element()
            }).collect();
            fetch_card_grids(cx);
            cards
        }))
        // The last row's own 16 plus 32 more: 48 below the cards at the end,
        // clear of the window's rounded corner. (32: GPUI 0.2's uniform_list
        // counted its padding twice, and the cards end where that put them.)
        // The top padding sits inside the list's clip, so a folder's papers can
        // rise above the first row without being cut off — and that clip line is
        // where a row scrolling out of sight stops. It used to sit 4pt higher,
        // the list lifted into the tab row above it, so a scrolling row drew over
        // the tabs and the buttons beside them (#238). 16 under the header (the
        // maintainer, 2026-11-26): the first row's top 64pt down the window, the list
        // view's header where it starts; rows scroll right up to the header.
        .flex_1().min_h_0().pt(px(16.)).pb(px(32.)).track_scroll(grid_scroll);
        let scroll = grid_scroll.0.borrow().base_handle.clone();
        div().relative().flex_1().min_h_0().flex().flex_col()
            .on_mouse_move(cx.listener(|w, ev: &MouseMoveEvent, _, cx| w.track_card_press(ev, cx)))
            .child(grid).child(self.folder_page.grid_scrollbar.render(&scroll)).into_any_element()
    }

    /// A document's first page in miniature: a card's face, and the papers
    /// in a folder that show one (`folder_card.rs`). `pad`: its margin.
    pub(crate) fn thumb_page(&self, e: &Entry, pad: f32) -> Div {
        let thumb = self.thumb(e);
        self.thumb_page_with(e, &thumb, pad, 0., GRID_ROOM)
    }

    /// `indent`: room before the title for 批量管理's checkbox; `h`: the card's height (a table file's grid is drawn to it).
    fn thumb_page_with(&self, e: &Entry, thumb: &Thumb, pad: f32, indent: f32, h: f32) -> Div {
        if thumb.blocks.is_empty() && e.title.trim().is_empty() {
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .child(img(crate::trash::illus_for("illus/blank-doc.svg")).size(px(64.)))
                    .child(div().mt(px(4.)).text_size(px(14.)).line_height(px(22.)).text_color(Theme::text_placeholder()).child(crate::l10n::text("空白文档")))
            } else {
                let mut p = div().size_full().p(px(pad)).overflow_hidden().flex().flex_col();
                p = p.child(div().flex_none().flex().items_start().gap(px(6.)).mb(px(8.)).pl(px(indent))
                    .when_some(e.icon.as_ref(), |d, emoji| d.child(div().flex_none().text_size(px(14.)).line_height(px(20.)).child(emoji.clone())))
                    .child(div().min_w_0().text_size(px(14.)).line_height(px(20.)).font_weight(FontWeight::BOLD).child(e.title.clone())));
                // A 画板: its board, drawn to fit the rest of the card.
                if e.meta.kind == crate::doc_kind::DocKind::Board {
                    let board = thumb.blocks.iter().find_map(|b| match &b.kind { BlockKind::Board(bd) => Some(bd.clone()), _ => None }).unwrap_or_default();
                    return p.child(canvas(|_, _, _| {}, move |bounds, _, window, cx| crate::board::render::paint_card(&board, bounds, window, cx)).flex_1().w_full());
                }
                // A 数据库: its grid's top-left, the rows the card has room for.
                if e.meta.kind == crate::doc_kind::DocKind::Table {
                    return p.children(thumb.blocks.first().and_then(|b| thumb.grids.get(&b.id)).map(|g| g.element(bs::scale(), h - pad - 28.)));
                }
                for (i, block) in thumb.blocks.iter().enumerate() {
                    let (mt, _) = bs::gap(&block.kind);
                    let prev = if i == 0 { 0. } else { bs::gap(&thumb.blocks[i - 1].kind).1 };
                    p = p.child(div().flex_none().mt(px(mt.max(prev) * bs::scale())).child(thumb_block(block, 0, None, false, thumb)));
                }
                p
            }
    }

    pub(crate) fn render_doc_card(&self, e: &Entry, card_h: f32, cx: &mut Context<Self>) -> AnyElement { self.render_doc_card_with(e, card_h, true, cx) }

    /// `drag`: pressed, it starts a drag (not in a 瀑布流, whose order is the sort's).
    pub(crate) fn render_doc_card_with(&self, e: &Entry, card_h: f32, drag: bool, cx: &mut Context<Self>) -> AnyElement {
            const RING: f32 = 3.;
            let id = e.id.clone();
            let id2 = e.id.clone();
            let thumb = self.thumb(e);
            let radius = 32.;
            let menu_on = self.row_menu.as_ref().is_some_and(|m| m.id == e.id);
            let check = self.card_check(e);
            // 批量管理: the title steps aside for the checkbox, which sits on its first line.
            let page = self.thumb_page_with(e, &thumb, 18., if check.is_some() { CHECK_ROOM } else { 0. }, card_h);
            let arm = e.id.clone();
            // Carried away as a paper: its place stays as an empty slot of the
            // card's shape (no page, no cover), so nothing half-shows through.
            if self.card_dragging(&e.id) {
                return div().id(SharedString::from(format!("page-card-{}", e.id))).w_full().min_w_0().h(px(card_h)).relative()
                    .child(self.record_card(&e.id))
                    .child(crate::ui::squircle_surface(radius, Theme::fill_hover()).size_full())
                    .into_any_element();
            }
                div()
                    .id(SharedString::from(format!("page-card-{}", e.id)))
                    .when(check.is_none() && drag, |d| d.on_mouse_down(MouseButton::Left, cx.listener(move |w, ev: &MouseDownEvent, _, cx| w.arm_card_drag(&arm, ev.position, cx))))
                    .child(self.record_card(&e.id)).children(crate::devtools::anchor_probe(format!("card:{}", display_title(&e.title))))
                    .when(check.is_none(), |d| d.child(self.doc_card_hold(&e.id, cx)))
                    .w_full().min_w_0().h(px(card_h)).relative().group("page-card")
                    .flex_none()
                    // A loose sheet on a folder page: squircle corners, a 0.5pt
                    // hairline and the faintest lift; hover darkens the hairline.
                    .cursor_control()
                    // Inset as the folder card's shadow box is (6 a side, 10 from the top).
                    .child(div().absolute().left(px(6.)).right(px(6.)).top(px(10.)).bottom_0().rounded(px(radius * 0.6)).shadow(crate::design::shadow::sheet()))
                    .on_mouse_up(MouseButton::Middle, cx.listener({ let id = id.clone(); move |w, _, window, cx| if w.batch.is_none() { w.open_in(&id, crate::shell::OpenIn::Behind, window, cx); } }))
                    .on_click(cx.listener(move |w, ev: &ClickEvent, window, cx| if ev.modifiers().secondary(cx) && w.batch.is_none() { w.open_in(&id, crate::shell::OpenIn::Behind, window, cx); } else { w.card_click(&id, window, cx) }))
                    .when(check.is_none(), |d| d.on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |w, ev: &MouseDownEvent, _, cx| {
                            w.row_menu = Some(RowMenu { id: id2.clone(), pos: crate::design::menu::at_pointer(ev.position), corner: Anchor::TopLeft, sub: false, batch: false, from: None });
                            cx.notify();
                        }),
                    ))
                    .child(crate::ui::squircle_surface(radius, Theme::bg_body()).size_full().overflow_hidden().child(page.relative()))
                    .child(crate::ui::squircle_outline(radius, 0.5, Theme::line_sheet()))
                    // Hovered, or its menu open: a soft grey ring around the card.
                    .child(div().absolute().left(px(-RING)).right(px(-RING)).top(px(-RING)).bottom(px(-RING))
                        .when(!menu_on, |d| d.opacity(0.).group_hover("page-card", |s| s.opacity(1.)))
                        .child(crate::ui::squircle_outline(radius + RING, RING, Theme::ring_sheet())))
                    .when_some(check, |d, c| d.child(div().absolute().top(px(18.)).left(px(18.)).h(px(20.)).flex().items_center().child(c)))
                    .when(self.batch.is_none() && !crate::design::touch(), |d| d.child(
                        div().absolute().top(px(8.)).right(px(8.))
                            .when(!menu_on, |d| d.opacity(0.).group_hover("page-card", |s| s.opacity(1.)))
                            .child(self.card_more(e, format!("page-gmore-{}", e.id), cx).rounded_full().bg(Theme::bg_overlay())),
                    ))
            .into_any_element()
    }

    /// 显示设置 and the sort dropdown: the menu panel; the sort item is a
    /// native menu row.
    pub(crate) fn render_page_menus(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = vec![];
        if !matches!(self.view, crate::shell::View::Default | crate::shell::View::Folder) {
            return out;
        }
        let place = |pos: Point<Pixels>, corner: Anchor, menu: Popover| {
            deferred(anchored().anchor(corner).position(pos).snap_to_window_with_margin(crate::design::menu::margin()).child(menu.fit(crate::design::room(pos, corner)))).with_priority(2).into_any_element()
        };
        if self.folder_page.view_menu && let Some(b) = self.folder_page.anchor("page-view") {
            let (pos, corner) = crate::design::hang(b, crate::design::Align::End, None);
            out.push(place(pos, corner, self.view_menu(self.phone_pages(window), cx)));
            if let Some(folder) = self.folder_current.as_deref() { out.extend(self.folder_sort_sub(folder, self.folder_page.sort_sub, view_sort_sub(), cx)); }
        }
        out
    }
}
