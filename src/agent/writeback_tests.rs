//! UI-harness assertions; fixtures live exclusively in its temporary library.
use super::*;
use crate::app::Workspace;
use crate::editor::{core::{Core, Pos, Selection}, view::{CtxKind, EditorEvent, Menu}};
use crate::model::{Block, Document, RichText};

#[derive(Clone)]
struct Qa { window: WindowHandle<Workspace>, a: String, b: String }
impl Global for Qa {}

pub(crate) fn check(phase: &str, cx: &mut App) {
    if phase == "setup" {
        let window = cx.windows().into_iter().find_map(|w| w.downcast::<Workspace>()).unwrap();
        let mut store = cx.global::<crate::shared_store::SharedStore>().clone();
        let doc = Document { title: RichText::plain("Writeback A"),
            blocks: vec![Block::text("前缀：待润色文本：后缀"), Block::text("PRIVATE_FULL_DOCUMENT")], ..Default::default() };
        let a = store.create_from(&doc).unwrap();
        let b = store.create_from(&Document { title: RichText::plain("Writeback B"), blocks: vec![Block::text("OTHER_DOCUMENT")], ..Default::default() }).unwrap();
        window.update(cx, |w, window, cx| {
            w.open(&a, window, cx);
            w.editor.as_ref().unwrap().update(cx, |e, _| e.core.sel = Selection::caret(Pos::new(e.core.doc.blocks[0].id, 0)));
            w.agent.update(cx, |p, cx| {
                p.directory = Some(std::env::current_dir().unwrap());
                p.open = true;
                p.add_document(a.clone(), "Writeback A".into(), cx);
                p.input.update(cx, |f, cx| f.set_text("writeback-whole", cx));
                window.focus(&p.input.focus_handle(cx), cx);
            });
        }).unwrap();
        cx.set_global(Qa { window, a, b });
        return;
    }
    let qa = cx.global::<Qa>().clone();
    let panel = qa.window.read(cx).unwrap().agent.clone();
    match phase {
        "select" => {
            qa.window.update(cx, |w, window, cx| {
                let editor = w.editor.as_ref().unwrap();
                editor.update(cx, |e, cx| {
                    let block = e.core.doc.blocks[0].id;
                    e.core.sel = Selection { anchor: Pos::new(block, "前缀：".len()), head: Pos::new(block, "前缀：待润色文本".len()) };
                    e.menu = Some(Menu::Ctx { pos: point(px(60.), px(120.)), kind: CtxKind::Selection, sub: None });
                    window.focus(&e.focus_handle(cx), cx);
                    cx.notify();
                });
            }).unwrap();
        }
        "selection" => {
            let p = panel.read(cx);
            assert!(p.open && p.session().client.is_none() && p.session().messages.is_empty());
            assert!(p.references.is_empty());
            assert_eq!(p.selection.as_ref().unwrap().text, "待润色文本");
        }
        "polish" | "summarize" | "continue" => {
            let command = match phase { "polish" => 0, "summarize" => 1, _ => 2 };
            AnyWindowHandle::from(qa.window).update(cx, |_, window, cx| panel.update(cx, |p, cx| p.quick_prompt(command, window, cx))).unwrap();
            assert!(!panel.read(cx).input.read(cx).text.is_empty());
            assert!(!panel.read(cx).session().busy);
        }
        "move" => {
            // Moving the caret after generation must not redirect the replacement.
            qa.window.update(cx, |w, window, cx| {
                w.editor.as_ref().unwrap().update(cx, |e, _| e.core.sel = Selection::caret(Pos::new(e.core.doc.blocks[1].id, 0)));
                panel.update(cx, |p, cx| { assert!(!p.session().busy); window.focus(&p.input.focus_handle(cx), cx); });
            }).unwrap();
        }
        "replace" => {
            let editor = qa.window.read(cx).unwrap().editor.as_ref().unwrap().clone();
            assert_eq!(editor.read(cx).core.doc.blocks[0].text.text, "前缀：Fixture response 1：后缀");
            assert_eq!(editor.read(cx).core.doc.blocks[1].text.text, "PRIVATE_FULL_DOCUMENT");
            assert!(panel.read(cx).session().error.is_none());
        }
        "undo" | "redo" => {
            let editor = qa.window.read(cx).unwrap().editor.as_ref().unwrap().clone();
            let expected = if phase == "undo" { "前缀：待润色文本：后缀" } else { "前缀：Fixture response 1：后缀" };
            assert_eq!(editor.read(cx).core.doc.blocks[0].text.text, expected);
        }
        "guards" => {
            let target = Target::capture(qa.window.read(cx).unwrap(), cx).unwrap();
            let editor = qa.window.read(cx).unwrap().editor.as_ref().unwrap().clone();
            // Cursor changes are harmless; read-only and history views are never writable.
            qa.window.update(cx, |w, window, cx| {
                editor.update(cx, |e, _| e.read_only = true);
                assert!(target.apply(w, "FORBIDDEN", false, window, cx).is_err());
                editor.update(cx, |e, _| { e.read_only = false; e.preview = true; });
                assert!(target.apply(w, "FORBIDDEN", false, window, cx).is_err());
                editor.update(cx, |e, _| e.preview = false);
                assert!(target.apply(w, "", false, window, cx).is_err());
                assert!(target.apply(w, "FORBIDDEN", true, window, cx).is_err());
                editor.update(cx, |e, cx| { e.core.paste_text("USER_EDIT"); e.changed(window, cx); });
                let before = crate::docxml::serialize(&editor.read(cx).core.doc);
                assert!(target.apply(w, "FORBIDDEN", false, window, cx).is_err());
                assert_eq!(before, crate::docxml::serialize(&editor.read(cx).core.doc));
                w.open(&qa.b, window, cx);
                assert!(target.apply(w, "FORBIDDEN", false, window, cx).is_err());
                w.open(&qa.a, window, cx);
                assert!(target.apply(w, "FORBIDDEN", false, window, cx).is_err());
            }).unwrap();
        }
        "insert" => {
            qa.window.update(cx, |w, window, cx| {
                let editor = w.editor.as_ref().unwrap().clone();
                editor.update(cx, |e, cx| {
                    e.receive_document(&Core::new(Document { title: RichText::plain("Writeback A"), blocks: vec![Block::text("")], ..Default::default() }), cx);
                    e.core.sel = Selection::caret(Pos::new(e.core.doc.blocks[0].id, 0));
                });
                let target = Target::capture(w, cx).unwrap();
                target.apply(w, "## Heading\n\n**bold**\n\n- item", false, window, cx).unwrap();
                assert!(matches!(editor.read(cx).core.doc.blocks[0].kind, crate::model::BlockKind::Heading { level: 2, .. }));
                editor.update(cx, |e, cx| { e.core.undo(); e.changed(window, cx); });
                assert_eq!(editor.read(cx).core.doc.blocks.len(), 1);
                assert!(editor.read(cx).core.doc.blocks[0].text.text.is_empty());
                // The same snapshot cannot be applied twice, including after undo.
                assert!(target.apply(w, "FORBIDDEN", false, window, cx).is_err());
            }).unwrap();
        }
        "ask-again" => {
            qa.window.update(cx, |w, window, cx| {
                let editor = w.editor.as_ref().unwrap();
                editor.update(cx, |e, cx| {
                    e.core.paste_text("待润色文本");
                    let block = e.core.doc.blocks[0].id;
                    e.core.sel = Selection { anchor: Pos::new(block, 0), head: Pos::new(block, "待润色文本".len()) };
                    e.changed(window, cx);
                    cx.emit(EditorEvent::AskAgent);
                });
            }).unwrap();
        }
        _ => panic!("Unknown writeback QA phase: {phase}"),
    }
    eprintln!("agent-writeback: {phase} passed");
}
