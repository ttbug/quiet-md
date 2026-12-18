//! The window's side of `folder_card` (its `impl Workspace`): moved here from src/folder_card.rs,
//! which keeps the feature's own types and logic.
use fdl_core::vfs::PathExt as _;
use crate::app::Workspace; use crate::shell::RowMenu;
use crate::design::Pointer;
use crate::l10n::display_title;
use crate::design::motion::Spring;
use crate::store::Entry;
use crate::theme::{self, Theme, craft, ca};
use crate::ui::{TipExt, icon, ui_text};
use gpui::{prelude::FluentBuilder, *};
use std::collections::HashMap;
use web_time::Instant;
use crate::folder_card::{ART_H, ART_W, CHIP_H, CHIP_W, CardDrag, EDGE_SPEED, Face, FileDrop, FolderFx, MINI_H, MINI_W, PAPERS, Paper, Papers, Pose, SPRING, TAB, aim_reorder, back_plate, drag_order, edge_scroll, glass, seed};

impl Workspace {
    fn folder_papers(&self, id: &str, front: Option<&String>) -> (Vec<Entry>, usize) {
        let key = self.entries.generation();
        let mut p = self.folder_page.folders.papers.borrow_mut();
        if p.key != Some(key) {
            let _s = crate::devtools::span("papers-index");
            let mut children: HashMap<String, Vec<usize>> = HashMap::new();
            for (i, e) in self.entries.iter().enumerate() {
                if let Some(parent) = &e.meta.parent { children.entry(parent.clone()).or_default().push(i); }
            }
            *p = Papers { key: Some(key), children, cards: HashMap::new() };
        }
        if let Some(c) = p.cards.get(&(id.to_string(), front.cloned())) { return c.clone(); }
        let n = p.children.get(id).map_or(0, Vec::len);
        // Papers stand for documents. A folder drawn as a paper reads as a note
        // with the folder's name on it, so only documents are painted — but a
        // folder usually holds folders for a while before a document appears,
        // and its documents usually sit deeper, so look all the way down and
        // paint the newest ones (#123).
        let mut kids: Vec<&Entry> = vec![];
        self.documents_below(&p.children, id, &mut kids, 0);
        kids.sort_by(|a, b| {
            let lead = |e: &Entry| front.is_some_and(|f| *f == e.id);
            lead(b).cmp(&lead(a)).then(b.meta.opened.max(b.meta.modified).cmp(&a.meta.opened.max(a.meta.modified)))
        });
        let card = (kids.into_iter().take(PAPERS).cloned().collect(), n);
        p.cards.insert((id.to_string(), front.cloned()), card.clone());
        card
    }

    /// Every document anywhere under `id`, newest first once sorted by the caller.
    fn documents_below<'a>(&'a self, children: &HashMap<String, Vec<usize>>, id: &str, out: &mut Vec<&'a Entry>, depth: usize) {
        // A folder that contains itself would otherwise recurse forever.
        if depth > 32 {
            return;
        }
        for &i in children.get(id).map_or(&[][..], Vec::as_slice) {
            let e = &self.entries[i];
            if e.meta.folder.is_some() {
                self.documents_below(children, &e.id, out, depth + 1);
            } else {
                out.push(e);
            }
        }
    }

    /// `w`: the grid's column width, this frame's (the recorded bounds are last
    /// frame's, stale for a frame after the sidebar opens or closes).
    pub(crate) fn render_folder_card(&mut self, e: &Entry, w: f32, card_h: f32, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.folder_card(e, w, card_h, true, window, cx)
    }

    /// The card with its name alone, no count under it: the 瀑布流's row of subfolders.
    pub(crate) fn render_folder_card_named(&mut self, e: &Entry, w: f32, card_h: f32, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.folder_card(e, w, card_h, false, window, cx)
    }

    fn folder_card(&mut self, e: &Entry, w: f32, card_h: f32, counted: bool, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let id = e.id.clone();
        let h = card_h;
        // Carried away: its place an empty slot of a card's shape, below the tab as a document's.
        if self.card_dragging(&id) {
            return div().id(SharedString::from(format!("page-folder-{id}"))).relative().w_full().min_w_0().h(px(h)).flex().flex_col().justify_end()
                .child(self.record_card(&id))
                .child(crate::ui::squircle_surface(32., Theme::fill_hover()).w_full().h(px(h * (1. - TAB))))
                .into_any_element();
        }
        // Touch has no hover: a tap only opens the folder (the papers rise for a card held over it).
        let hot = self.folder_page.folders.hovered.as_ref() == Some(&id) && self.folder_page.folders.drag.is_none() && !crate::design::touch();
        let over = self.folder_page.folders.drag.as_ref().is_some_and(|d| d.started && !d.returning && d.over.as_ref() == Some(&id)) || self.file_drop_over(&id);
        let front = self.folder_page.folders.fx.get(&id).and_then(|f| f.front.clone());
        let (kids, count) = self.folder_papers(&id, front.as_ref());
        // A folder of pictures and no pages: its papers are its first pictures, the front one shown
        // and the two behind it blank, like prints in a stack (`masonry::folder_cover`).
        let (photos, pictured) = self.folder_cover(&id, if kids.is_empty() { PAPERS } else { 0 }, cx);
        let count = count + pictured;

        // ---- Springs.
        let fx = self.folder_page.folders.fx.entry(id.clone()).or_insert_with(FolderFx::new);
        let now = Instant::now();
        let dt = fx.last.replace(now).map_or(1. / 120., |t| now.duration_since(t).as_secs_f32().min(0.032));
        fx.open.to = if hot || over { 1. } else { 0. };
        fx.mouth.to = if over { 1. } else { 0. };
        for p in &mut fx.papers { p.to = fx.open.to + 0.35 * fx.mouth.to; }
        let mut moving = fx.open.step(dt) | fx.mouth.step(dt) | fx.dip.step(dt);
        for p in &mut fx.papers { moving |= p.step(dt); }
        let (o, m, dip) = (fx.open.p, fx.mouth.p, fx.dip.p);
        let lift = -5. * o - 2. * m + 3. * dip;
        let pose_of = |i: usize, r: f32| -> Paper {
            // (dx, top, tilt°) at rest; how far hover moves them; how far a held card parts them.
            let (rest, rise, part) = [
                // Kept inside the card: tilted corners stay clear of the neighbours.
                ((0.0, 0.16, 0.0), (0.0, -0.07, 0.0), (0.0, -0.03, 0.0)),
                ((0.03, 0.135, 2.5), (0.03, -0.055, 2.0), (0.01, -0.02, 1.5)),
                ((-0.035, 0.115, -3.0), (-0.03, -0.05, -2.5), (-0.01, -0.02, -1.5)),
            ][i];
            let (pw, ph) = (0.80 * w, 0.64 * h);
            let dx = (rest.0 + rise.0 * r + part.0 * m) * w;
            let top = (rest.1 + rise.1 * r + part.1 * m) * h + lift;
            Paper { cx: w / 2. + dx, cy: top + ph / 2., w: pw, h: ph, rot: (rest.2 + rise.2 * r + part.2 * m).to_radians(), seed: 0 }
        };
        let mut papers: Vec<Paper> = if photos.is_empty() { kids.iter().enumerate().map(|(i, k)| Paper { seed: seed(&k.id), ..pose_of(i, fx.papers[i].p) }).collect() }
            else { photos.iter().enumerate().map(|(i, p)| Paper { seed: seed(&p.to_string_lossy()), ..pose_of(i, fx.papers[i].p) }).collect() };
        if let Some((aid, s)) = &mut fx.arrival {
            let t = pose_of(0, fx.papers[0].p);
            s.target = [t.cx - t.w / 2., t.cy - t.h / 2., t.w, t.h];
            let still = !s.step(dt);
            moving |= !still;
            if let Some(first) = papers.first_mut().filter(|_| kids.first().is_some_and(|k| &k.id == aid)) {
                let [x, y, pw, ph] = s.p;
                *first = Paper { cx: x + pw / 2., cy: y + ph / 2., w: pw, h: ph, rot: 0., seed: first.seed };
            }
            if still { fx.arrival = None; }
        }
        if moving { window.request_animation_frame(); }
        let lean = 0.03 * h * o + 0.045 * h * m + 0.05 * h * dip;
        let pose = Pose { w, h, lift, open: o, yl: 0.49 * h + lean, yr: 0.54 * h + lean, inset: -(3. * o + 7. * m), papers };

        // ---- Elements: back canvas, the front paper's title, the glass, the labels.
        let record = self.folder_page.folders.bounds.clone();
        let rid = id.clone();
        // The front paper is never tilted, so it carries the document's real first page.
        let front_face = if kids.first().is_some_and(|k| k.meta.folder.is_none()) || !photos.is_empty() { Face::Content } else { Face::Titled };
        let blank = !photos.is_empty();
        let back = { let pose = pose.clone(); canvas(move |b, _, _| { record.borrow_mut().insert(rid.clone(), b); }, move |b, _, window, _| {
            back_plate(b.origin, &pose, window);
            for (i, p) in pose.papers.iter().enumerate().rev() { p.paint(b.origin, if i == 0 || blank { front_face } else { Face::Sketch }, window); }
        }).absolute().inset_0() };
        let photo = pose.papers.first().zip(photos.first()).map(|(p, path)| {
            // a hairline inside the print's edge, so a white picture still reads as a print
            div().absolute().left(px(p.cx - p.w / 2.)).top(px(p.cy - p.h / 2.)).w(px(p.w)).h(px(p.h)).p(px(4.)).rounded(px(10.)).overflow_hidden()
                .child(crate::pictures::picture(path, p.w.max(p.h)).size_full().rounded(px(7.)).object_fit(ObjectFit::Cover))
        });
        let title = pose.papers.first().zip(kids.first()).map(|(p, k)| if front_face == Face::Content {
            div().absolute().left(px(p.cx - p.w / 2.)).top(px(p.cy - p.h / 2.)).w(px(p.w)).h(px(p.h)).rounded(px(10.)).overflow_hidden()
                .child(self.thumb_page(k, 12.))
        } else {
            div().absolute().left(px(p.cx - p.w / 2. + 12.)).top(px(p.cy - p.h / 2. + 10.)).w(px(p.w - 24.))
                .flex().items_center().gap(px(4.)).overflow_hidden()
                .text_size(px(11.)).line_height(px(16.)).font_weight(FontWeight::SEMIBOLD).text_color(Theme::text())
                .when_some(k.icon.clone(), |d, em| d.child(div().flex_none().child(em)))
                .when(k.meta.folder.is_some(), |d| d.child(icon("folder", 12., Theme::icon())))
                .child(div().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(ui_text(display_title(&k.title))))
        });
        let front_glass = { let pose = pose.clone(); canvas(|_, _, _| {}, move |b, _, window, _| glass(b.origin, &pose, window)).absolute().inset_0() };
        let menu_on = self.row_menu.as_ref().is_some_and(|r| r.id == id);
        // The buttons come with hover only, not under a carried card.
        let reveal = if menu_on { 1. } else { (o - m).clamp(0., 1.) };
        let (open_id, menu_id, new_id) = (id.clone(), id.clone(), id.clone());
        let hover_id = id.clone();
        // Named alone, the buttons float over the label's end and the name gives way to them only
        // as they come, so a narrow card's name reads whole at rest.
        let float = !counted && self.batch.is_none();
        let room = if float { reveal * (2. * crate::design::geo().tool_h + 8.) } else { 0. };
        let label = div().absolute().left(px(16.)).right(px(14.)).bottom(px(14. - lift)).flex().items_end().gap(px(8.))
            .child(div().flex_1().min_w_0().mr(px(room)).flex().flex_col()
                .child(div().text_size(px(15.)).line_height(px(22.)).font_weight(FontWeight::SEMIBOLD).text_color(Theme::text())
                    .overflow_hidden().whitespace_nowrap().text_ellipsis().child(ui_text(display_title(&e.title))))
                .when(counted, |d| d.child(div().text_size(px(12.)).line_height(px(18.)).text_color(Theme::text_caption())
                    .child(crate::localized_count!(count, "{} 项", "{} item", "{} items", count)))))
            // touch: no hover to show them by (a long press is the folder's menu), and they would take the name's room
            .when(self.batch.is_none() && !crate::design::touch(), |d| d.child(div().flex().items_end().gap(px(8.)).when(float, |b| b.absolute().right_0().bottom_0())
                // Outline buttons floating on the tile, round.
                .child(crate::design::Button::outline(SharedString::from(format!("page-fnew-{id}"))).sized(crate::design::ButtonSize::Tool).rounded_full().opacity(reveal)
                    .tip(crate::l10n::tr("新建文档", "New document"), None)
                    .child(crate::design::icon("plus", 16., crate::design::color::muted_foreground()).with_transformation(Transformation::scale(size(0.7 + 0.3 * reveal, 0.7 + 0.3 * reveal))))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |w, _, window, cx| { cx.stop_propagation(); w.new_child(&new_id, window, cx); })))
                .child(self.card_more(e, format!("page-fmore-{id}"), cx).variant(crate::design::ButtonVariant::Outline).sized(crate::design::ButtonSize::Tool).rounded_full().opacity(reveal))));
        // 批量管理: checked like a document card, its box where a card's is (12 into the folder's body).
        let check = self.card_check(e).map(|c| div().absolute().left(px(12.)).top(px(TAB * h + 12. + lift)).child(c));
        div().id(SharedString::from(format!("page-folder-{id}"))).relative().w_full().min_w_0().h(px(h)).cursor_control()
            .on_hover(cx.listener(move |w, on: &bool, _, cx| {
                if *on { w.folder_page.folders.hovered = Some(hover_id.clone()); }
                else if w.folder_page.folders.hovered.as_ref() == Some(&hover_id) { w.folder_page.folders.hovered = None; }
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Left, cx.listener({ let id = id.clone(); move |w, ev: &MouseDownEvent, _, cx| {
                // A press sinks the front a little; the release springs it back (not a tap, which just opens it).
                if !crate::design::touch() && let Some(f) = w.folder_page.folders.fx.get_mut(&id) { f.dip.v += 2.2; }
                // Picked up like a document card (not in 批量管理, where a press checks it).
                if w.batch.is_none() { w.arm_card_drag(&id, ev.position, cx); }
                cx.notify();
            }}))
            .on_mouse_up(MouseButton::Middle, cx.listener({ let id = open_id.clone(); move |w, _, window, cx| if w.batch.is_none() { w.open_in(&id, crate::shell::OpenIn::Behind, window, cx); } }))
            .on_click(cx.listener(move |w, ev: &ClickEvent, window, cx| if w.batch.is_some() { w.card_click(&open_id, window, cx) } else { w.open_in(&open_id, crate::shell::OpenIn::click(&ev.modifiers(), cx), window, cx); }))
            .when(self.batch.is_none(), |d| d
                .on_mouse_down(MouseButton::Right, cx.listener(move |w, ev: &MouseDownEvent, _, cx| {
                    w.row_menu = Some(RowMenu { id: menu_id.clone(), pos: crate::design::menu::at_pointer(ev.position), corner: Anchor::TopLeft, sub: false, batch: false, from: None });
                    cx.notify();
                })))
            .child(back).children(photo).children(title).child(front_glass).child(label).children(check)
            // Touch: a long press picks it up (a phone's page: its menu first, `phone.rs`).
            .when(self.batch.is_none() && crate::design::touch(), |d| d.child(self.doc_card_hold(&id, cx)))
            .children(crate::devtools::anchor_probe(format!("card:{}", display_title(&e.title))))
            .into_any_element()
    }

    /// The card's bounds are kept for picking it up (and for the flight back).
    pub(crate) fn record_card(&self, id: &str) -> impl IntoElement {
        let record = self.folder_page.folders.bounds.clone();
        let id = id.to_string();
        canvas(move |b, _, _| { record.borrow_mut().insert(id.clone(), b); }, |_, _, _, _| {}).absolute().inset_0()
    }

    /// A card or list row picked up on a folder page. A document card is
    /// carried as a small page skeleton, a folder card or a row as its row's
    /// face. Dropped on a folder's middle it goes inside; under 手动排序, put
    /// anywhere else it takes the gap the others opened for it (Finder's icon
    /// view: the half of a card the pointer is on says before or after it).
    pub(crate) fn arm_card_drag(&mut self, id: &str, at: Point<Pixels>, _cx: &mut Context<Self>) {
        let Some(origin) = self.folder_page.folders.bounds.borrow().get(id).copied() else { return };
        let grab = (((at.x - origin.left()) / origin.size.width).clamp(0., 1.), ((at.y - origin.top()) / origin.size.height).clamp(0., 1.));
        let r = [f32::from(origin.left()), f32::from(origin.top()), f32::from(origin.size.width), f32::from(origin.size.height)];
        // a phone's page shows the folder's view as near as it can (`phone_list`)
        let list = if self.phone_paged() { self.phone_list() } else { !self.folder_page.grid };
        let chip = list || self.entries.iter().any(|e| e.id == id && e.meta.folder.is_some() && e.note.is_none());
        let slots: Vec<_> = if self.manual_page_sort() {
            let placed = self.folder_page.folders.slots.borrow();
            self.level_entries(self.folder_current.as_deref()).iter().map(|e| (e.id.clone(), placed.get(&e.id).copied())).collect()
        } else { vec![] };
        let target = slots.iter().position(|(k, _)| k == id).unwrap_or(0);
        let folder = self.entries.iter().any(|e| e.id == id && e.meta.folder.is_some());
        // the ways up of pages left behind
        self.folder_page.folders.ups.borrow_mut().clear();
        let excluded = if folder { crate::tree::Tree::new(&self.entries).subtree(id).into_iter().collect() } else { Default::default() };
        self.folder_page.folders.drag = Some(CardDrag { id: id.to_string(), start: at, at, started: false, grab, origin, rect: Spring::new(r), over: None, returning: false, last: None, slots, target, chip, list, touch: false, excluded, dwell: None, into: None, up: None });
    }

    /// Touch: a long press on a card or a folder page's row picks it up at once (there is
    /// no pointer to move 5pt first). Returns whether it did.
    fn touch_card_press(&mut self, id: &str, at: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        // A top-level folder never goes into a folder (as in the sidebar): its card keeps to its menu.
        let top = crate::shared_store::top_of_row(id).is_some();
        // A phone's page: the card's menu first; the finger moving on carries the card (`phone.rs`).
        if self.phone_paged() { self.hold_card(id, (!top).then_some(at), cx); return true; }
        if top { return false; }
        self.lift_card(id, at, cx)
    }

    pub(crate) fn lift_card(&mut self, id: &str, at: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        self.arm_card_drag(id, at, cx);
        let Some(d) = self.folder_page.folders.drag.as_mut() else { return false };
        d.started = true;
        d.touch = true;
        log::info!("touch: card {id} picked up at {at:?}");
        crate::platform::haptic(crate::platform::Haptic::Medium);
        self.row_menu = None;
        cx.notify();
        true
    }

    /// Touch: the rest of a long press that picked a card up.
    fn on_card_long_press(&mut self, ev: &LongPressEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.folder_page.folders.drag.as_ref().is_some_and(|d| d.touch) { return; }
        match ev.phase {
            TouchPhase::Started => {}
            TouchPhase::Moved => self.move_card_drag(ev.position, cx),
            TouchPhase::Ended => {
                log::info!("touch: card let go at {:?} over {:?}", ev.position, self.folder_page.folders.drag.as_ref().and_then(|d| d.over.clone()));
                self.move_card_drag(ev.position, cx);
                if !self.let_go_card_on_pages(window, cx) { self.end_card_drag(cx); }
            }
            // Taken away (a system gesture): it flies back.
            TouchPhase::Cancelled => {
                log::info!("touch: card drag cancelled");
                if let Some(d) = self.folder_page.folders.drag.as_mut() { d.over = None; }
                self.end_card_drag(cx);
            }
        }
    }

    /// Touch: a card's or a row's long press, which picks it up. The hitbox makes
    /// a menu or the sidebar's drawer over the card take the press instead.
    pub(crate) fn doc_card_hold(&self, id: &str, cx: &mut Context<Self>) -> impl IntoElement {
        let (id, ws) = (id.to_string(), cx.entity());
        canvas(|b, window, _| window.insert_hitbox(b, HitboxBehavior::Normal), move |_, hitbox, window, _| {
            window.on_mouse_event(move |ev: &LongPressEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble || ev.phase != TouchPhase::Started || !hitbox.is_hovered(window) { return; }
                if ws.update(cx, |w, cx| w.touch_card_press(&id, ev.position, cx)) { window.prevent_default(); cx.stop_propagation(); }
            });
        }).absolute().inset_0()
    }

    /// How far `id` stands from its own place in the drag's order (0 when nothing is reordered).
    fn drag_offset(&self, id: &str) -> [f32; 2] {
        let Some(d) = self.folder_page.folders.drag.as_ref().filter(|d| d.started && !d.returning && !d.slots.is_empty()) else { return [0., 0.] };
        let (Some(from), Some(to)) = (d.slots.iter().position(|(k, _)| k == id), drag_order(d).iter().position(|k| *k == id)) else { return [0., 0.] };
        match (d.slots[from].1, d.slots.get(to).and_then(|s| s.1)) {
            (Some(a), Some(b)) => [f32::from(b.left() - a.left()), f32::from(b.top() - a.top())],
            _ => [0., 0.],
        }
    }

    /// A card or list row in its layout place, moved aside by its spring while a drag reorders.
    pub(crate) fn card_motion(&self, id: &str, child: AnyElement) -> AnyElement {
        let target = self.drag_offset(id);
        let now = Instant::now();
        let mut motions = self.folder_page.folders.motion.borrow_mut();
        let (spring, last) = motions.entry(id.to_string()).or_insert((Spring::new([0., 0.]), now));
        spring.target = target;
        let dt = now.duration_since(*last).as_secs_f32().min(0.032);
        *last = now;
        let moving = spring.step(dt);
        let [x, y] = spring.p;
        if !moving && target == [0., 0.] { motions.remove(id); }
        let (slots, key) = (self.folder_page.folders.slots.clone(), id.to_string());
        div().relative().w_full().min_w_0()
            .child(canvas(move |b, _, _| { slots.borrow_mut().insert(key.clone(), b); }, move |_, _, window, _| if moving { window.request_animation_frame(); }).absolute().inset_0())
            .child(div().relative().left(px(x)).top(px(y)).child(child)
                // the keyboard's cursor item (`page_keys`)
                .when(self.page_nav.lit.borrow().as_deref() == Some(id), |d| d.child(crate::design::focus::ring(crate::ui::ROW_RADIUS + 4.))))
            .into_any_element()
    }

    /// The layout changed under the springs (a drop reordered the page, or took the carried
    /// card away): each keeps where it is drawn, measured from its new place.
    fn settle_card_motion(&self, order: &[&str]) {
        let Some(d) = self.folder_page.folders.drag.as_ref() else { return };
        let mut motions = self.folder_page.folders.motion.borrow_mut();
        for (to, id) in order.iter().enumerate() {
            let (Some(from), Some((spring, _))) = (d.slots.iter().position(|(k, _)| k == id), motions.get_mut(*id)) else { continue };
            if let (Some(a), Some(b)) = (d.slots[from].1, d.slots.get(to).and_then(|s| s.1)) {
                spring.p[0] -= f32::from(b.left() - a.left()); spring.p[1] -= f32::from(b.top() - a.top());
            }
            spring.target = [0., 0.];
        }
    }

    /// Before the drag starts the pointer is tracked by the folder page's body.
    pub(crate) fn track_card_press(&mut self, ev: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(d) = self.folder_page.folders.drag.as_mut().filter(|d| !d.started) else { return };
        if ev.pressed_button != Some(MouseButton::Left) { self.folder_page.folders.drag = None; return; }
        d.at = ev.position;
        if f32::from(d.at.x - d.start.x).hypot(f32::from(d.at.y - d.start.y)) >= 5. {
            d.started = true;
            self.row_menu = None;
            cx.notify();
        }
    }

    /// A folder that would take what is carried (its card or list row lights up).
    pub(crate) fn card_drop_over(&self, id: &str) -> bool {
        self.folder_page.folders.drag.as_ref().is_some_and(|d| d.started && !d.returning && d.over.as_deref() == Some(id))
    }

    pub(crate) fn card_dragging(&self, id: &str) -> bool {
        self.folder_page.folders.drag.as_ref().is_some_and(|d| d.started && d.id == id)
    }

    fn move_card_drag(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        if !self.folder_page.folders.drag.as_ref().is_some_and(|d| d.started && !d.returning) { return; }
        // Only folders on the page now: bounds linger for cards of pages left behind.
        let shown = self.level_entries(self.folder_current.as_deref());
        // never into itself or a folder inside it
        let takes = |id: &str| self.folder_page.folders.drag.as_ref().is_some_and(|d| id != d.id && !d.excluded.contains(id)) && shown.iter().any(|e| e.id == id && e.meta.folder.is_some() && e.note.is_none());
        let (over, target) = match self.folder_page.folders.drag.as_ref().filter(|d| !d.slots.is_empty()) {
            Some(d) => aim_reorder(d, at, &takes),
            None => (shown.iter().filter(|e| takes(&e.id))
                .find(|e| self.folder_page.folders.bounds.borrow().get(&e.id).is_some_and(|b| b.contains(&at)))
                .map(|e| e.id.clone()), None),
        };
        // Touch: a way up under the finger (never one into itself or a folder inside it).
        let up = self.folder_page.folders.drag.as_ref().filter(|d| d.touch).and_then(|d| self.folder_page.folders.ups.borrow().iter()
            .find(|(k, b)| b.contains(&at) && **k != d.id && !d.excluded.contains(*k)).map(|(k, _)| k.clone()));
        // by a pane's edge or on a strip it would open there (tabs.rs): not into a folder, nor among the others
        let pages = self.doc_drop_at(at, true);
        let (over, target) = if pages.is_some() { (None, self.folder_page.folders.drag.as_ref().and_then(|d| d.slots.iter().position(|(k, _)| *k == d.id))) } else { (over, target) };
        self.tabs.doc_drop = pages;
        let Some(d) = self.folder_page.folders.drag.as_mut() else { return };
        d.at = at;
        if let Some(t) = target { d.target = t; }
        if up.as_ref() != d.up.as_ref().map(|u| &u.0) {
            if up.is_some() { crate::platform::haptic(crate::platform::Haptic::Light); }
            d.up = up.map(|k| (k, Instant::now()));
        }
        if over != d.over {
            // The folder notices: a small dip as its mouth opens.
            if let Some(f) = over.as_ref().and_then(|k| self.folder_page.folders.fx.get_mut(k)) { f.dip.v -= 1.6; }
            // Touch: a tick as the card snaps to a folder, and the wait before it opens starts.
            if over.is_some() { crate::platform::haptic(crate::platform::Haptic::Light); }
            d.dwell = over.clone().filter(|_| d.touch).map(|k| (k, Instant::now()));
            d.over = over;
        }
        cx.notify();
    }

    /// Where the carried one flies back to: its card, or its row's face over its row.
    fn rest_rect(d: &CardDrag) -> [f32; 4] {
        let o = d.origin;
        if !d.chip { return [f32::from(o.left()), f32::from(o.top()), f32::from(o.size.width), f32::from(o.size.height)]; }
        let w = CHIP_W.min(f32::from(o.size.width));
        let x = f32::from(o.left()) + if d.list { 0. } else { (f32::from(o.size.width) - w) / 2. };
        [x, f32::from(o.top()) + (f32::from(o.size.height) - CHIP_H) / 2., w, CHIP_H]
    }

    pub(crate) fn has_card_drag(&self) -> bool { self.folder_page.folders.drag.is_some() }

    /// The button up on a carried card held by a pane's edge or on a strip: its page opens there and
    /// the card goes back. Says whether it did.
    fn let_go_card_on_pages(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let id = self.folder_page.folders.drag.as_ref().filter(|d| d.started && !d.returning).map(|d| d.id.clone());
        let (Some(at), Some(id)) = (self.tabs.doc_drop.take(), id) else { return false };
        self.folder_page.folders.drag = None;
        self.open_dropped(vec![id], at, window, cx);
        true
    }

    pub(crate) fn cancel_card_drag(&mut self, cx: &mut Context<Self>) {
        self.tabs.doc_drop = None;
        self.folder_page.folders.drag = None;
        cx.notify();
    }

    fn end_card_drag(&mut self, cx: &mut Context<Self>) {
        self.tabs.doc_drop = None;
        let Some(d) = self.folder_page.folders.drag.as_ref().filter(|d| d.started && !d.returning) else { self.folder_page.folders.drag = None; return };
        let target = d.over.clone().and_then(|f| self.folder_page.folders.bounds.borrow().get(&f).copied().map(|b| (f, b)));
        let source = d.slots.iter().position(|(k, _)| *k == d.id);
        if target.is_none() && source.is_some_and(|s| s != d.target) {
            // 手动排序: into the gap. The others stay where they are drawn; the card
            // comes down from where the carried one was let go.
            let (id, order) = (d.id.clone(), drag_order(d).into_iter().map(str::to_string).collect::<Vec<_>>());
            let before = order.iter().skip_while(|k| **k != id).nth(1).cloned();
            let [x, y, ..] = d.rect.p;
            let landing = d.slots.get(d.target).and_then(|s| s.1).map(|b| [x - f32::from(b.left()), y - f32::from(b.top())]);
            self.settle_card_motion(&order.iter().map(String::as_str).collect::<Vec<_>>());
            if let Some(p) = landing {
                self.folder_page.folders.motion.borrow_mut().insert(id.clone(), (Spring::from_to(p, [0., 0.]), Instant::now()));
            }
            self.folder_page.folders.drag = None;
            self.reorder_page_item(&id, before, cx);
            return;
        }
        // Let go on the page of a folder it opened (touch, held over that folder): it goes in there.
        if target.is_none() && let Some(into) = d.into.clone() {
            let id = d.id.clone();
            self.folder_page.folders.drag = None;
            let parent = self.entries.iter().find(|e| e.id == id).and_then(|e| e.meta.parent.clone());
            if parent.as_deref() != Some(into.as_str()) {
                crate::platform::haptic(crate::platform::Haptic::Medium);
                self.move_into_folder(&id, &into, cx);
            }
            cx.notify();
            return;
        }
        let Some((folder, b)) = target else {
            // Not over a folder, nor moved: the carried one flies back and becomes the card again.
            let Some(d) = self.folder_page.folders.drag.as_mut() else { return };
            d.returning = true;
            d.rect.target = Self::rest_rect(d);
            cx.notify();
            return;
        };
        let id = d.id.clone();
        // Hand the paper to the folder where it is; it slides in behind the glass.
        let [x, y, w, h] = d.rect.p;
        let local = [x - f32::from(b.left()), y - f32::from(b.top()), w, h];
        // The others close the gap it leaves, from where they are drawn.
        let rest: Vec<&str> = d.slots.iter().map(|(k, _)| k.as_str()).filter(|k| *k != id).collect();
        self.settle_card_motion(&rest);
        self.folder_page.folders.drag = None;
        let fx = self.folder_page.folders.fx.entry(folder.clone()).or_insert_with(FolderFx::new);
        fx.arrival = Some((id.clone(), Spring::new(local)));
        fx.front = Some(id.clone());
        fx.dip.v += 5.5;
        self.move_into_folder(&id, &folder, cx);
    }

    /// Touch: a card held over a folder long enough opens that folder under it, as
    /// Finder's spring-loaded folders do; the drag goes on there (only into a folder
    /// from then on, or into the opened folder itself where it is let go).
    fn spring_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(d) = self.folder_page.folders.drag.as_ref() else { return };
        // Held on 「‹」 or a path's folder: back up there, again and again while it stays.
        let up = d.up.clone();
        let Some((folder, since)) = up.or_else(|| d.dwell.clone().filter(|(k, _)| d.over.as_ref() == Some(k))) else { return };
        let left = SPRING - since.elapsed().as_secs_f32();
        // still waiting: frames keep coming while the finger rests
        if left > 0. { window.request_animation_frame(); return; }
        log::info!("touch: card held over folder {folder}: opening it");
        if let Some(f) = self.folder_page.folders.fx.get_mut(&folder) { f.dip.v += 4.; }
        crate::platform::haptic(crate::platform::Haptic::Medium);
        // The ways up are drawn again for the page opened: the one held now goes a level further.
        self.folder_page.folders.ups.borrow_mut().clear();
        let opened = if self.phone_nav_back_to(&folder) { self.go_back(window, cx); true } else { self.open_folder(&folder, window, cx) };
        if !opened { if let Some(d) = self.folder_page.folders.drag.as_mut() { d.dwell = None; d.up = None; } return; }
        let Some(d) = self.folder_page.folders.drag.as_mut() else { return };
        // The page under it is another: no gap among the cards left behind, nothing held over yet.
        d.slots.clear();
        d.target = 0;
        d.over = None;
        d.dwell = None;
        d.up = None;
        d.into = Some(folder);
        cx.notify();
    }

    /// Touch: `folder`'s way up (「‹」, a path's folder), which a carried card held on goes back to.
    pub(crate) fn up_target(&self, folder: &str) -> impl IntoElement {
        let (ups, key) = (self.folder_page.folders.ups.clone(), folder.to_string());
        canvas(move |b, _, _| { ups.borrow_mut().insert(key.clone(), b); }, |_, _, _, _| {}).absolute().inset_0()
    }

    /// A carried card is held on `folder`'s way up: it lights up.
    pub(crate) fn up_lit(&self, folder: &str) -> bool {
        self.folder_page.folders.drag.as_ref().is_some_and(|d| d.started && !d.returning && d.up.as_ref().is_some_and(|u| u.0 == folder))
    }

    pub(crate) fn render_card_drag_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !matches!(self.view, crate::shell::View::Default | crate::shell::View::Folder) { self.folder_page.folders.drag = None; return None; }
        let now = Instant::now();
        let dt = self.folder_page.folders.drag.as_ref().and_then(|d| d.last).map_or(1. / 120., |t| now.duration_since(t).as_secs_f32().min(0.032));
        // Touch: held near the grid's top or bottom, the grid scrolls under the
        // card, and the folder under it is looked for again.
        if let Some((at, list)) = self.folder_page.folders.drag.as_ref().filter(|d| d.touch && d.started && !d.returning).map(|d| (d.at, d.list)) {
            let scroll = self.phone_grid_scroll().unwrap_or_else(|| if list { self.folder_page.folder_list_scroll.0.borrow().base_handle.clone() } else { self.page_grid_scroll() });
            let (v, off, max) = (scroll.bounds(), scroll.offset(), scroll.max_offset());
            let dir = edge_scroll(f32::from(at.y), f32::from(v.top()), f32::from(v.bottom()));
            let y = (off.y - px(dir * EDGE_SPEED * dt)).clamp(-max.y, px(0.));
            if y != off.y { scroll.set_offset(point(off.x, y)); }
            self.move_card_drag(at, cx);
            self.spring_open(window, cx);
        }
        let folder_bounds = self.folder_page.folders.drag.as_ref().and_then(|d| d.over.clone()).and_then(|f| self.folder_page.folders.bounds.borrow().get(&f).copied());
        let d = self.folder_page.folders.drag.as_mut().filter(|d| d.started)?;
        d.last = Some(now);
        if !d.returning {
            // The size a paper has inside a folder, from pickup to drop; a row's face, a chip's.
            let (w, h) = if d.chip { (CHIP_W.min(f32::from(d.origin.size.width)), CHIP_H) } else { (MINI_W, MINI_H) };
            let grab_x = if d.chip { (d.grab.0 * f32::from(d.origin.size.width)).min(w - 24.).max(24.) / w } else { d.grab.0 };
            let (mut x, mut y) = (f32::from(d.at.x) - grab_x * w, f32::from(d.at.y) - if d.chip { 0.5 } else { d.grab.1 } * h);
            if let Some(b) = folder_bounds {
                // Drawn toward the folder's mouth, held just above the glass (a list row: toward its row).
                let (fx, fy) = if d.list { (x, f32::from(b.center().y) - h / 2.) } else { (f32::from(b.center().x) - w / 2., f32::from(b.top()) + 0.56 * f32::from(b.size.height) - h) };
                x += (fx - x) * 0.45; y += (fy - y) * 0.45;
            }
            d.rect.target = [x, y, w, h];
        }
        let moving = d.rect.step(dt);
        if d.returning && !moving { self.folder_page.folders.drag = None; cx.notify(); return None; }
        window.request_animation_frame();
        let [x, y, w, h] = d.rect.p;
        let e = self.entries.iter().find(|e| e.id == d.id)?.clone();
        let chip = d.chip;
        // The carried card is a page's skeleton (a heading bar and lines of text),
        // painted straight onto the GPU: nothing is laid out while it moves.
        let paper = Paper { cx: w / 2., cy: h / 2., w, h, rot: 0., seed: seed(&e.id) };
        let lines = canvas(|_, _, _| {}, move |b, _, window, _| paper.paint(b.origin, Face::Sketch, window)).absolute().inset_0();
        // A folder or a list row: its face as the sidebar draws it, on a lifted card.
        let face = chip.then(|| div().size_full().flex().items_center().pr(px(10.)).rounded(px(10.)).bg(theme::raised(Theme::bg_body())).text_color(Theme::text())
            .child(crate::sidebar_drag::row_face(&e).pl(px(10.))));
        let ws = cx.entity();
        let held = canvas(|_, _, _| {}, move |_, _, window, _| {
            window.on_mouse_event(move |ev: &LongPressEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble { ws.update(cx, |w, cx| w.on_card_long_press(ev, window, cx)); }
            });
        }).absolute().inset_0();
        let layer = div().id("page-drag-overlay").absolute().inset_0().occlude().cursor(CursorStyle::ClosedHand).child(held)
            .on_mouse_move(cx.listener(|w, ev: &MouseMoveEvent, _, cx| {
                if ev.pressed_button != Some(MouseButton::Left) { w.cancel_card_drag(cx); return; }
                w.move_card_drag(ev.position, cx);
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|w, ev: &MouseUpEvent, window, cx| {
                let p = ev.position;
                let size = window.viewport_size();
                if p.x < px(0.) || p.y < px(0.) || p.x >= size.width || p.y >= size.height { w.cancel_card_drag(cx); return; }
                w.move_card_drag(p, cx);
                if !w.let_go_card_on_pages(window, cx) { w.end_card_drag(cx); }
            }))
            .children(self.render_doc_drop(false, window))
            .child(div().absolute().left(px(x)).top(px(y)).w(px(w)).h(px(h))
                .shadow(crate::design::shadow::toast()).rounded(px(10.))
                .map(|d| match face { Some(f) => d.child(f), None => d.child(lines) }))
            .children(self.render_doc_drop(true, window));
        Some(deferred(layer).with_priority(5).into_any_element())
    }
}

impl Workspace {
    /// Files dragged over a folder's page (the pointer, the folder
    /// card under it, whether it is over the tray).
    pub(crate) fn file_drag_move(&mut self, ev: &DragMoveEvent<ExternalPaths>, cx: &mut Context<Self>) {
        // Every listener hears every move: off the page (over the sidebar) it steps back.
        if !ev.bounds.contains(&ev.event.position) {
            if let Some(d) = self.folder_page.folders.file_drop.as_mut() { d.leave(); cx.notify(); }
            return;
        }
        let paths = ev.drag(cx).paths().to_vec();
        self.file_drag_at(ev.event.position, paths, cx);
    }

    /// `file_drag_move` from a position and the dragged paths (scripted runs too).
    pub(crate) fn file_drag_at(&mut self, at: Point<Pixels>, paths: Vec<std::path::PathBuf>, cx: &mut Context<Self>) {
        if !matches!(self.view, crate::shell::View::Default | crate::shell::View::Folder) { return; }
        let fresh = self.folder_page.folders.file_drop.as_ref().is_none_or(|d| d.landed.is_some());
        if fresh { self.folder_page.folders.file_drop = Some(FileDrop::new(paths)); }
        let shown = self.level_entries(self.folder_current.as_deref());
        let over = shown.iter().filter(|e| e.meta.folder.is_some() && e.note.is_none())
            .find(|e| self.folder_page.folders.bounds.borrow().get(&e.id).is_some_and(|b| b.contains(&at)))
            .map(|e| e.id.clone());
        let Some(d) = self.folder_page.folders.file_drop.as_mut() else { return };
        d.leaving = false;
        if over != d.over {
            // The folder notices, as it does for a dragged card.
            if let Some(f) = over.as_ref().and_then(|k| self.folder_page.folders.fx.get_mut(k)) { f.dip.v -= 1.6; }
            d.over = over;
        }
        d.at = at;
        d.inside = d.zone.get().is_some_and(|z| z.contains(&at));
        cx.notify();
    }

    /// Let go over the list: import into the folder under the pointer, the
    /// folder page shown, or the top of 我的文档; nothing to import, a shake.
    pub(crate) fn file_dropped(&mut self, paths: &ExternalPaths, window: &mut Window, cx: &mut Context<Self>) {
        self.file_drop_paths(paths.paths().to_vec(), window, cx);
    }

    pub(crate) fn file_drop_paths(&mut self, paths: Vec<std::path::PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(self.view, crate::shell::View::Default | crate::shell::View::Folder) { return; }
        // The first listing still running: Markdown files and folders open where they are, as from the Finder.
        if self.store.loading() {
            self.folder_page.folders.file_drop = None;
            let open: Vec<_> = paths.into_iter().filter(|p| p.fs_is_dir() || crate::local_files::is_markdown_path(p)).collect();
            if open.is_empty() { self.still_loading(cx); } else { self.open_paths(&open, crate::local_files::Landing::Tab, window, cx); }
            return;
        }
        if self.folder_page.folders.file_drop.is_none() { self.folder_page.folders.file_drop = Some(FileDrop::new(paths)); }
        let page = if self.view == crate::shell::View::Folder { self.folder_current.clone() } else { None };
        let Some(d) = self.folder_page.folders.file_drop.as_mut() else { return };
        if d.importable() == 0 {
            d.shake.v += 34.;
            d.leaving = true;
            cx.notify();
            return;
        }
        let target = d.over.clone().or(page);
        d.landed = Some(target.clone());
        d.drop_at = d.at;
        d.land.to = 1.;
        d.dip.v += 5.5;
        if let Some(f) = d.over.as_ref().and_then(|k| self.folder_page.folders.fx.get_mut(k)) { f.dip.v += 5.5; }
        // Files and folders in one import: one at a time, a second would be dropped while the first runs.
        let paths: Vec<_> = d.paths.iter().filter(|p| p.fs_is_dir() || crate::local_files::is_markdown_path(p) || p.extension().is_some_and(|x| x.eq_ignore_ascii_case("xml"))
            || crate::transfer::is_csv_path(p) || crate::transfer::is_siyuan_zip(p)).cloned().collect();
        if !paths.is_empty() { self.import_paths(&paths, target, false, window, cx); }
        cx.notify();
    }

    pub(crate) fn file_drop_over(&self, id: &str) -> bool {
        self.folder_page.folders.file_drop.as_ref().is_some_and(|d| d.landed.is_none() && !d.leaving && d.importable() > 0 && d.over.as_deref() == Some(id))
    }

    /// The veil and the tray, over the page while files are dragged in.
    pub(crate) fn render_file_drop(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !matches!(self.view, crate::shell::View::Default | crate::shell::View::Folder) { self.folder_page.folders.file_drop = None; return None; }
        let dragging = cx.has_active_drag() || crate::devtools::file_drag();
        let target_title = |w: &Self, id: Option<&String>| id.and_then(|id| w.entries.iter().find(|e| &e.id == id)).map(|e| display_title(&e.title))
            .unwrap_or_else(|| w.front_top_name());
        let page = if self.view == crate::shell::View::Folder { self.folder_current.clone() } else { None };
        let d = self.folder_page.folders.file_drop.as_ref()?;
        let place = target_title(self, d.landed.clone().flatten().as_ref().or(d.over.as_ref()).or(page.as_ref()));
        let d = self.folder_page.folders.file_drop.as_mut()?;
        // The drag went away without a drop here (left the window, or let go elsewhere).
        if !dragging && d.landed.is_none() { d.leaving = true; }
        let now = Instant::now();
        let dt = d.last.replace(now).map_or(1. / 120., |t| now.duration_since(t).as_secs_f32().min(0.032));
        let reject = d.importable() == 0;
        // Over a folder card (and after a drop into one) the folder answers; the tray steps back.
        let over = d.over.is_some() && !reject && d.landed.as_ref().is_none_or(|t| t.is_some() && *t == d.over);
        d.show.to = if d.leaving { 0. } else { 1. };
        d.veil.to = if d.leaving { 0. } else if over { 0.12 } else { 1. };
        d.arm.to = if !reject && !d.leaving && (d.inside || d.landed.is_some()) { 1. } else { 0. };
        for (i, r) in d.rise.iter_mut().enumerate() { r.to = if d.leaving && d.landed.is_none() { 0. } else { 1. - 0.12 * i as f32 }; }
        let zone = d.zone.get();
        d.tilt.target = match zone.filter(|_| d.inside && d.landed.is_none()) {
            Some(z) => [((d.at.x - z.center().x) / (z.size.width / 2.)).clamp(-1., 1.), ((d.at.y - z.center().y) / (z.size.height / 2.)).clamp(-1., 1.)],
            None => [0., 0.],
        };
        for f in [&mut d.show, &mut d.veil, &mut d.arm, &mut d.dip, &mut d.land, &mut d.shake] { f.step(dt); }
        d.tilt.step(dt);
        for r in &mut d.rise { r.step(dt); }
        // Landed and settled: the tray goes.
        if d.landed.is_some() && d.land.p > 0.97 && !d.leaving { d.leaving = true; }
        if d.leaving && d.show.p < 0.01 && d.veil.p < 0.01 { self.folder_page.folders.file_drop = None; cx.notify(); return None; }
        // The tray breathes while it waits, so it draws every frame while shown.
        window.request_animation_frame();

        // ---- The illustration's pose.
        // `lit`: the pane's glow, full while the pointer is over it. The glass folder
        // opens only a little with it, so it keeps its shape.
        let (show, lit, land, dip) = (d.show.unit(), d.arm.p, d.land.p, d.dip.p);
        let arm = 0.3 * lit;
        let t = d.born.elapsed().as_secs_f32();
        let breath = 0.5 + 0.5 * (t * std::f32::consts::TAU / 1.8).sin();
        let shake = d.shake.p * (t * 46.).sin() * 0.35;
        let n = d.importable().clamp(1, PAPERS);
        let (w, h) = (ART_W, ART_H);
        let (o, m) = (arm.max(0.35 * show), arm);
        let lift = -5. * o - 2. * m + 3. * dip + 6. * land;
        let [tx, ty] = d.tilt.p;
        let pose_of = |i: usize, r: f32| -> Paper {
            let (rest, rise, part) = [
                ((0.0, 0.16, 0.0), (0.0, -0.07, 0.0), (0.0, -0.03, 0.0)),
                ((0.03, 0.135, 2.5), (0.03, -0.055, 2.0), (0.06, -0.02, 4.0)),
                ((-0.035, 0.115, -3.0), (-0.03, -0.05, -2.5), (-0.06, -0.02, -4.0)),
            ][i];
            let (pw, ph) = (0.62 * w, 0.62 * h);
            // Out of the folder by `r`, higher while armed, sunk back in by `land`.
            let up = r * (1.6 + 1.1 * arm) - 2.4 * land;
            let dx = (rest.0 + rise.0 * up + part.0 * m) * w + tx * (5. + 3. * i as f32) * (1. - land);
            let top = (rest.1 + rise.1 * up + part.1 * m) * h + lift + ty * 3. * (1. - land);
            Paper { cx: w / 2. + dx, cy: top + ph / 2., w: pw, h: ph, rot: (rest.2 + rise.2 * up + part.2 * m + 2.5 * tx * (1. - land)).to_radians(), seed: 7 + i as u64 }
        };
        let papers: Vec<Paper> = (0..n).map(|i| pose_of(i, d.rise[i].p)).collect();
        let lean = 0.03 * h * o + 0.045 * h * m + 0.05 * h * dip;
        let pose = Pose { w, h, lift, open: o, yl: 0.49 * h + lean, yr: 0.54 * h + lean, inset: -(3. * o + 7. * m), papers };
        let tag = d.tag();
        // The front paper's name: the first file of the kind it shows.
        let first = d.paths.iter().find(|p| match tag { Some("MD") => crate::local_files::is_markdown_path(p), Some("CSV") => crate::transfer::is_csv_path(p), Some(_) => p.extension().is_some_and(|x| x.eq_ignore_ascii_case("xml")), None => p.fs_is_dir() })
            .or(d.paths.first()).and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let summary = d.summary();
        let record = d.zone.clone();
        let (at, drop_at, landed, veil_p, shake_x) = (d.at, d.drop_at, d.landed.is_some(), d.veil.p, shake * 18.);

        // ---- Elements.
        let accent = Theme::primary();
        let quiet = if reject { 1. } else { 0. };
        let (title, sub) = if reject {
            (crate::l10n::tr("这些文件不能导入", "These files can't be imported").to_string(), crate::l10n::tr("支持 Markdown、DocxXML 文件和文件夹", "Markdown, DocxXML files and folders are supported").to_string())
        } else if d.landed.is_some() {
            (crate::localized_format!("已复制到「{}」", "Copied into “{}”", place), crate::l10n::tr("原文件没有改动", "The originals are untouched").to_string())
        } else {
            // 导入 copies: say so where the drop lands, and that the originals stay as they are.
            let _ = over;
            (crate::localized_format!("松手即复制到「{}」", "Release to copy into “{}”", place), crate::localized_format!("{} · 原文件不变", "{} · originals untouched", summary))
        };
        let back = { let pose = pose.clone(); canvas(|_, _, _| {}, move |b, _, window, _| {
            back_plate(b.origin, &pose, window);
            // The front paper is the first file: its kind and name in place of a heading.
            for (i, p) in pose.papers.iter().enumerate().rev() { p.paint(b.origin, if i == 0 { Face::Titled } else { Face::Sketch }, window); }
        }).absolute().inset_0() };
        let chip = pose.papers.first().copied().map(|p| div().absolute().left(px(p.cx - p.w / 2. + 10.)).top(px(p.cy - p.h / 2. + 9.)).w(px(p.w - 20.))
            .flex().items_center().gap(px(5.)).overflow_hidden()
            .map(|d| match tag {
                Some(t) => d.child(div().flex_none().px(px(4.)).h(px(14.)).rounded(px(4.)).bg(accent).flex().items_center()
                    .text_size(px(8.5)).line_height(px(12.)).font_weight(FontWeight::BOLD).text_color(gpui::white()).child(t)),
                None => d.child(icon("folder", 12., Theme::icon())),
            })
            .child(div().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().text_size(px(10.)).line_height(px(14.))
                .font_weight(FontWeight::SEMIBOLD).text_color(Theme::text()).child(ui_text(first.clone()))));
        let front = { let pose = pose.clone(); canvas(|_, _, _| {}, move |b, _, window, _| glass(b.origin, &pose, window)).absolute().inset_0() };
        let grow = 0.9 + 0.1 * show + 0.05 * lit;
        let art = div().relative().flex_none().w(px(w)).h(px(h)).ml(px(shake_x)).opacity(1. - 0.35 * quiet)
            .child(back).children(chip).child(front);
        // The middle: the glass folder on a halo of the accent, the line under it. No box:
        // the whole pane is the place to drop.
        let middle = div().relative().flex().flex_col().items_center().gap(px(6.))
            .opacity(show * (0.08 + 0.92 * ((veil_p - 0.12) / 0.88).clamp(0., 1.)).min(show))
            .child(div().relative().flex_none().w(px(w * grow)).h(px(h * grow)).flex().items_center().justify_center()
                .child(div().absolute().left(px(w * grow / 2. - 40.)).top(px(h * grow / 2. - 30.)).size(px(80.)).rounded_full()
                    .shadow(vec![BoxShadow { color: if reject { ca(craft::N1000, 0.06) } else { accent.opacity(0.10 + 0.10 * lit + 0.06 * breath) }, offset: point(px(0.), px(0.)), blur_radius: px(90.), spread_radius: px(40. + 24. * lit), inset: false }]))
                .child(art))
            .child(div().mt(px(14.)).text_size(px(18.)).line_height(px(26.)).font_weight(FontWeight::SEMIBOLD)
                .text_color(if reject { Theme::text_caption() } else { Theme::text() }).child(ui_text(title)))
            .child(div().text_size(px(13.)).line_height(px(20.)).text_color(Theme::text_caption()).child(ui_text(sub)));
        // The pane's edge: a glow breathing in from every side, a dashed line settling
        // onto it, a halo under the pointer, and on a drop a
        // ripple from where it landed while the edge flares.
        let flare = if landed { (land * std::f32::consts::PI).sin().max(0.) } else { 0. };
        let edge = canvas(move |b, _, _| record.set(Some(b)), move |b, _, window, _| window.with_content_mask(Some(ContentMask { bounds: b }), |window| {
            let tint = if reject { ca(craft::N1000, 1.) } else { accent };
            let clear = tint.opacity(0.);
            let (x0, y0, wd, ht) = (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
            let rect = |x: f32, y: f32, w: f32, h: f32| Bounds::new(point(px(x), px(y)), size(px(w.max(0.)), px(h.max(0.))));
            // A dashed edge, set in from the pane: the place to let go. It settles
            // from further inside onto its place as it shows.
            let inset = 22. + 30. * (1. - show);
            let r: f32 = 88.;
            let ring = rect(x0 + inset + shake_x * 0.4, y0 + inset, wd - 2. * inset, ht - 2. * inset);
            // The glow starts at the dashed line and fades inward: the blurred shadow of a
            // frame just outside it, seen only inside. Blur keeps the falloff continuous
            // and rounds the corners.
            let depth = (46. + 34. * lit + 30. * flare) * show;
            let a = if reject { 0.10 } else { (0.16 + 0.06 * breath + 0.16 * lit + 0.2 * flare) * show };
            let (l, t, rw, rh, big) = (f32::from(ring.left()), f32::from(ring.top()), f32::from(ring.size.width), f32::from(ring.size.height), 400.);
            let glow = [BoxShadow { color: tint.opacity(a), offset: point(px(0.), px(0.)), blur_radius: px(depth), spread_radius: px(0.), inset: false }];
            // Masks are only rectangles, so the ring's squircle inside (see `ui::squircle_path`)
            // is cut in 1px rows through the corner bands (the dashed line covers the steps);
            // one rect between.
            let rr = r.min(rw / 2.).min(rh / 2.).max(0.);
            let n = rr.ceil() as usize;
            let rows = (0..n).flat_map(|i| {
                let (y, hh) = (i as f32, (rr - i as f32).min(1.));
                let dx = rr - (rr.powi(4) - (rr - y - hh / 2.).powi(4)).max(0.).powf(0.25);
                [rect(l + dx, t + y, rw - 2. * dx, hh), rect(l + dx, t + rh - y - hh, rw - 2. * dx, hh)]
            }).chain([rect(l, t + rr, rw, rh - 2. * rr)]);
            for clip in rows {
                window.with_content_mask(Some(ContentMask { bounds: clip }), |window| {
                    // Each strip reaches a point inside, or GPUI culls a shadow wholly outside the clip.
                    for side in [rect(l - big, t - big, rw + 2. * big, big + 1.), rect(l - big, t + rh - 1., rw + 2. * big, big + 1.), rect(l - big, t, big + 1., rh), rect(l + rw - 1., t, big + 1., rh)] {
                        window.paint_drop_shadows(side, px(0.).into(), &glow);
                    }
                });
            }
            // The halo under the pointer.
            if !reject && !landed {
                let c = point(at.x.max(b.left()).min(b.right()), at.y.max(b.top()).min(b.bottom()));
                window.paint_drop_shadows(Bounds::centered_at(c, size(px(40.), px(40.))), px(20.).into(),
                    &[BoxShadow { color: accent.opacity(0.12 * lit * show), offset: point(px(0.), px(0.)), blur_radius: px(120.), spread_radius: px(70.), inset: false }]);
            }
            let ring_a = if reject { 0.22 } else { (0.40 + 0.12 * breath + 0.35 * lit + 0.2 * flare).min(1.) } * show;
            if let Some(p) = crate::ui::squircle_path(ring, r, 1., PathBuilder::stroke(px(2.)).dash_array(&[px(6.), px(5.)])) { window.paint_path(p, tint.opacity(ring_a)); }
            // The ripple from the drop.
            if landed {
                let far = wd.hypot(ht);
                for (k, delay) in [(0, 0.), (1, 0.18)] {
                    let q = ((land - delay) / (1. - delay)).clamp(0., 1.);
                    if q <= 0. { continue; }
                    let e = 1. - (1. - q).powi(3);
                    let rad = 30. + e * far * 0.8;
                    let c = point(drop_at.x, drop_at.y);
                    window.paint_quad(quad(Bounds::centered_at(c, size(px(2. * rad), px(2. * rad))), px(rad), clear, px(3. - k as f32), accent.opacity(0.5 * (1. - q)), BorderStyle::Solid));
                }
            }
        })).absolute().inset_0();
        let veil = theme::raised(Theme::bg_body()).opacity(0.86 * d.veil.p.clamp(0., 1.));
        Some(div().absolute().inset_0().bg(veil).child(edge).flex().items_center().justify_center().child(middle).into_any_element())
    }
}
