//! The window's side of `tree_keys` (its `impl Workspace`): moved here from src/tree_keys.rs,
//! which keeps the feature's own types and logic.
use crate::app::Workspace; use crate::shell::RowMenu;
use gpui::*;
use crate::tree_keys::tree_step;

impl Workspace {
    /// The row the cursor is on, among `rows`: where it was, else the open page's or folder's, else none.
    fn tree_at(&self, rows: &[(String, usize)]) -> Option<usize> {
        let pick = |id: &Option<String>| id.as_ref().and_then(|id| rows.iter().position(|r| &r.0 == id));
        pick(&self.tree_cursor).or_else(|| pick(&self.current)).or_else(|| pick(&self.folder_current))
    }

    /// F6 into the sidebar: the keys here, the cursor on the open page's row (or where it was).
    pub(crate) fn enter_tree(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let rows = self.tree_rows();
        let Some(i) = self.tree_at(&rows).or((!rows.is_empty()).then_some(0)) else { return false };
        self.tree_cursor = Some(rows[i].0.clone());
        self.tree_reveal(i);
        window.focus(&self.focus, cx);
        crate::design::focus::show(window);
        cx.notify();
        true
    }

    /// A key with the keys on the sidebar: true when the tree took it.
    pub(crate) fn tree_key(&mut self, k: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.sidebar_open || self.focus_mode.on() || self.rename.is_some() || self.row_menu.is_some() || self.create_menu.is_some() { return false }
        let m = &k.modifiers;
        let menu = (k.key == "f10" && m.shift && !m.platform && !m.control && !m.alt) || k.key == "menu";
        if !menu && (m.modified() && !(m.shift && k.key == "f10")) { return false }
        let rows = self.tree_rows();
        let at = self.tree_at(&rows);
        let id_at = |i: usize| rows[i].0.clone();
        match k.key.as_str() {
            "enter" | "space" | "f2" if at.is_some() => {
                let id = id_at(at.unwrap());
                match k.key.as_str() {
                    "f2" => self.start_rename(&id, window, cx),
                    "space" => { self.sidebar_click(&id, window, cx); window.focus(&self.focus, cx); }
                    _ => self.sidebar_click(&id, window, cx),
                }
                cx.notify();
                return true;
            }
            _ if menu => {
                let Some(i) = at else { return false };
                let Some(b) = self.tree_row_box(i) else { return false };
                let pos = point(b.left() + px(24.), b.bottom());
                self.row_menu = Some(RowMenu { id: id_at(i), pos, corner: Anchor::TopLeft, sub: false, batch: false, from: None });
                cx.notify();
                return true;
            }
            _ => {}
        }
        let depths: Vec<usize> = rows.iter().map(|r| r.1).collect();
        let Some(step) = tree_step(&depths, at, &k.key, |i| self.tree_opens(&rows[i].0), |i| self.expanded.contains(&rows[i].0)) else { return false };
        match step {
            Ok(i) => { self.tree_cursor = Some(id_at(i)); self.tree_reveal(i); }
            Err(open) => {
                let id = id_at(at.unwrap());
                if open { crate::folder_page::release_visits(Some(&id)); self.expanded.insert(id.clone()); } else { self.expanded.remove(&id); }
                self.tree_cursor = Some(id);
            }
        }
        cx.notify();
        true
    }

    /// The row the focus ring goes on this frame, if any.
    pub(crate) fn tree_ring(&self, window: &Window) -> Option<String> {
        (crate::design::focus::visible() && self.focus.is_focused(window)).then(|| self.tree_cursor.clone()).flatten()
    }
}
