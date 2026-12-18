//! A reply belongs to the document and selection captured when its prompt was sent.
use crate::shell::View;
use crate::app::Workspace;
use crate::editor::{core::{Selection, TITLE}, view::Editor};
use crate::l10n::tr;
use gpui::*;

#[derive(Clone)]
pub(super) struct Target {
    pub id: String,
    editor: WeakEntity<Editor>,
    generation: u64,
    selection: Selection,
    end: crate::editor::core::Pos,
    pub title: String,
    pub text: String,
}

impl Target {
    pub fn capture(w: &Workspace, cx: &App) -> Option<Self> {
        if w.view != View::Doc || w.preview.is_some() { return None }
        let editor = w.editor.as_ref()?;
        let e = editor.read(cx);
        if e.read_only || e.preview || e.core.in_block_mode() || e.core.cell_sel.is_some()
            || e.core.sel.anchor.block == TITLE || e.core.sel.head.block == TITLE { return None }
        Some(Self { id: w.current.clone()?, editor: editor.downgrade(), generation: e.core.generation,
            selection: e.core.sel, end: e.core.ordered().1,
            title: crate::model::display_title(&e.core.doc.title.text),
            text: if e.core.sel.is_collapsed() { String::new() } else { e.core.selected_text() } })
    }

    pub fn has_selection(&self) -> bool { !self.selection.is_collapsed() && !self.text.trim().is_empty() }

    fn editor(&self, w: &Workspace, cx: &App) -> Result<Entity<Editor>, &'static str> {
        let error = tr("原文档已切换或修改，请重新发起请求", "The original document changed or was closed. Please ask again.");
        if w.view != View::Doc || w.preview.is_some() || w.current.as_ref() != Some(&self.id) { return Err(error) }
        let editor = self.editor.upgrade().ok_or(error)?;
        if w.editor.as_ref() != Some(&editor) { return Err(error) }
        let e = editor.read(cx);
        if e.read_only || e.preview { return Err(tr("文档处于只读模式", "The document is read-only")) }
        if e.core.generation != self.generation { return Err(error) }
        Ok(editor)
    }

    pub fn validate(&self, w: &Workspace, cx: &App) -> Result<(), &'static str> { self.editor(w, cx).map(|_| ()) }

    pub fn apply(&self, w: &Workspace, text: &str, replace: bool, window: &mut Window, cx: &mut App) -> Result<(), &'static str> {
        if text.trim().is_empty() { return Err(tr("回复为空", "The reply is empty")) }
        if replace && !self.has_selection() { return Err(tr("没有可替换的原选区", "There is no original selection to replace")) }
        let editor = self.editor(w, cx)?;
        editor.update(cx, |e, cx| {
            e.core.clear_block_sel();
            e.core.cell_sel = None;
            e.core.sel = if replace { self.selection } else { Selection::caret(self.end) };
            // Core's paste operations checkpoint once and freshen block IDs, just like ordinary paste.
            if e.core.is_code(e.core.sel.head.block) { e.core.paste_text(text); }
            else {
                let blocks = super::markdown::parse(text);
                let blocks = if e.markdown { crate::markdown::keepable(blocks) } else { blocks };
                e.core.paste_blocks(blocks);
            }
            window.focus(&e.focus_handle(cx), cx);
            e.changed(window, cx);
        });
        Ok(())
    }
}
