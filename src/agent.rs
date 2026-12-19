//! Floating agent conversation card. The selected directory is independent of the note library.

mod backend;
mod claude;
mod codex;
mod context;
mod document;
mod markdown;
mod tools;
#[cfg(feature = "devtools")]
mod writeback_tests;
#[cfg(feature = "devtools")]
pub(crate) use writeback_tests::check as check_writeback;
#[cfg(feature = "devtools")]
pub(crate) use tools::check as check_library_tools;

use crate::design::{self, color, scroll, shadow, Badge, Button, ButtonSize, MenuItem, Popover, Textarea};
use crate::input::{TextField, TextFieldEvent};
use crate::l10n::tr;
use crate::ui;
use crate::ui::{TipExt, TitleBarExt};
use backend::{Backend, Client, Control, Event, Model};
use context::{DocumentContext, SentReferences, compose_prompt};
use document::Target;
use tools::LibraryContext;
use gpui::{prelude::FluentBuilder, *};
use serde_json::Value;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role { User, Assistant }

/// `stale`: `text` grew since `blocks` was parsed; `poll` reparses once per batch of events, not per delta.
struct Message { id: String, role: Role, text: String, references: Vec<String>, blocks: Vec<crate::model::Block>, stale: bool, target: Option<Target> }
struct Reference { id: String, title: String }

fn document_context(id: &str, doc: &crate::model::Document) -> DocumentContext {
    DocumentContext { id: id.into(), title: crate::model::display_title(&doc.title.text), markdown: crate::markdown::export(doc, &Default::default()).text, path: None, library: None }
}

/// The assistant's mark: dual sparkles on a round primary badge.
fn avatar(size: f32, icon_size: f32) -> Div {
    div().size(px(size)).flex_none().rounded_full().bg(color::primary()).flex().items_center().justify_center()
        .child(ui::icon("sparkles", icon_size, color::primary_foreground()))
}

struct Session {
    client: Option<Client>,
    messages: Vec<Message>,
    approvals: Vec<(Value, String)>,
    busy: bool,
    status: String,
    error: Option<String>,
    scroll: ScrollHandle,
    models: Vec<Model>,
    selected_model: Option<String>,
    models_loading: bool,
    model_error: Option<String>,
    turn_target: Option<Target>,
    sent_references: SentReferences,
    sent_library: Option<LibraryContext>,
}

impl Session {
    fn invalidate_context(&mut self) {
        // Retain IDs so removing all references after an error still sends an empty manifest.
        for hash in self.sent_references.values_mut() { *hash = None; }
        self.sent_library = None;
    }

    fn new() -> Self {
        Self {
            client: None, messages: vec![], approvals: vec![], busy: false, status: String::new(),
            error: None, scroll: ScrollHandle::new(), models: vec![], selected_model: None,
            models_loading: false, model_error: None, turn_target: None, sent_references: SentReferences::new(), sent_library: None,
        }
    }

    fn reset(&mut self) {
        self.client = None;
        self.messages.clear();
        self.approvals.clear();
        self.busy = false;
        self.status.clear();
        self.error = None;
        self.models.clear();
        self.selected_model = None;
        self.models_loading = false;
        self.model_error = None;
        self.turn_target = None;
        self.sent_references.clear();
        self.sent_library = None;
    }
}

pub struct Panel {
    pub open: bool,
    workspace: WeakEntity<crate::app::Workspace>,
    references: Vec<Reference>,
    selection: Option<Target>,
    directory: Option<PathBuf>,
    backend: Backend,
    sessions: [Session; 2],
    poll_task: Option<Task<()>>,
    /// Workers ping `wake`; `poll_task` sleeps on `wake_rx` while nothing happens.
    wake: async_channel::Sender<()>,
    wake_rx: async_channel::Receiver<()>,
    input: Entity<TextField>,
    backend_menu: bool,
    backend_anchor: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    model_menu: bool,
    model_anchor: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    _subscriptions: Vec<Subscription>,
}

pub struct Toggled;
impl EventEmitter<Toggled> for Panel {}

impl Panel {
    pub fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open = !self.open;
        if !self.open { self.model_menu = false; self.backend_menu = false; window.blur(cx); }
        cx.emit(Toggled);
        cx.notify();
    }

    pub fn is_focused(&self, window: &Window, cx: &App) -> bool { self.open && self.input.read(cx).is_focused(window) }

    pub fn new(workspace: WeakEntity<crate::app::Workspace>, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| { let mut f = TextField::new(tr("询问关于这篇文档的任何内容…", "Ask anything about this document…"), cx); f.wrap = true; f });
        let sub = cx.subscribe(&input, |w, _, ev: &TextFieldEvent, cx| {
            if *ev == TextFieldEvent::Submit { w.send(cx); }
            else if *ev == TextFieldEvent::Cancel && (w.model_menu || w.backend_menu) {
                w.model_menu = false; w.backend_menu = false; cx.notify();
            }
        });
        let quit = cx.on_app_quit(|w, _| { for s in &mut w.sessions { s.client = None; } async {} });
        let settings = cx.global::<crate::shared_store::SharedStore>().settings();
        let directory = settings.agent_directory.map(PathBuf::from);
        let backend = settings.agent_backend.as_deref().map(Backend::from_id).unwrap_or_default();
        let (wake, wake_rx) = async_channel::bounded(1);
        Self {
            open: false, workspace, references: vec![], selection: None, directory, backend,
            sessions: [Session::new(), Session::new()], poll_task: None, wake, wake_rx, input,
            backend_menu: false, backend_anchor: Default::default(),
            model_menu: false, model_anchor: Default::default(), _subscriptions: vec![sub, quit],
        }
    }

    fn session(&self) -> &Session { &self.sessions[self.backend.index()] }
    fn session_mut(&mut self) -> &mut Session { &mut self.sessions[self.backend.index()] }
    fn any_busy(&self) -> bool { self.sessions.iter().any(|s| s.busy) }
    fn any_connected(&self) -> bool { self.sessions.iter().any(|s| s.client.is_some()) }

    pub fn add_document(&mut self, id: String, title: String, cx: &mut Context<Self>) {
        if self.selection.is_some() { return }
        if let Some(r) = self.references.iter_mut().find(|r| r.id == id) { r.title = title; }
        else { self.references.push(Reference { id, title }); }
        cx.notify();
    }

    fn read_reference(&self, reference: &Reference, cx: &App) -> anyhow::Result<DocumentContext> {
        // Reopening a document creates a new Editor entity; prefer that live buffer.
        let mut ctx = None;
        if let Some(workspace) = self.workspace.upgrade() {
            let w = workspace.read(cx);
            if w.current.as_deref() == Some(reference.id.as_str()) && let Some(editor) = &w.editor {
                ctx = Some(if let Some(preview) = &w.versions.read(cx).preview { document_context(&reference.id, &preview.core.doc) }
                    else { document_context(&reference.id, &editor.read(cx).core.doc) });
            }
        }
        if ctx.is_none() {
            for window in cx.windows().into_iter().filter_map(|w| w.downcast::<crate::app::Workspace>()) {
                let Ok(w) = window.read(cx) else { continue };
                if w.current.as_deref() == Some(reference.id.as_str()) && let Some(editor) = &w.editor {
                    ctx = Some(if let Some(preview) = &w.versions.read(cx).preview { document_context(&reference.id, &preview.core.doc) }
                        else { document_context(&reference.id, &editor.read(cx).core.doc) });
                    break;
                }
            }
        }
        let store = cx.global::<crate::shared_store::SharedStore>();
        let mut ctx = match ctx { Some(ctx) => ctx, None => document_context(&reference.id, &store.load(&reference.id)?) };
        ctx.path = store.file_path(&reference.id);
        if store.local_path(&reference.id).is_none() {
            ctx.library = store.top_of(&reference.id).and_then(|key| store.top_path(&key));
        }
        Ok(ctx)
    }

    fn reset_active(&mut self, cx: &mut Context<Self>) {
        self.selection = None;
        self.session_mut().reset();
        self.input.update(cx, |f, cx| f.set_text("", cx));
        self.model_menu = false;
        self.backend_menu = false;
        if !self.any_connected() { self.poll_task = None; }
        cx.notify();
    }

    fn current_target(&self, cx: &App) -> Option<Target> {
        Target::capture(self.workspace.upgrade()?.read(cx), cx)
    }

    pub fn ask_selection(&mut self, workspace: &crate::app::Workspace, window: &mut Window, cx: &mut Context<Self>) {
        if self.session().busy { return }
        let Some(target) = Target::capture(workspace, cx).filter(Target::has_selection) else { return };
        self.begin_selection(target, window, cx);
    }

    fn begin_selection(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        // A fresh thread makes "selection only" true even after a whole-document conversation.
        self.reset_active(cx);
        self.references.clear();
        self.selection = Some(target);
        self.open = true;
        window.focus(&self.input.focus_handle(cx), cx);
        cx.notify();
    }

    fn quick_prompt(&mut self, command: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.session().busy { return }
        if self.selection.is_none() && let Some(target) = self.current_target(cx) {
            if target.has_selection() { self.begin_selection(target, window, cx); }
            else { self.add_document(target.id, target.title, cx); }
        }
        let prompt = match command {
            0 => tr("润色所提供的文本，保留原意和语言，只输出润色后的正文。", "Polish the provided text, preserving its meaning and language. Output only the revised text."),
            1 => tr("总结所提供的文本，提炼要点，使用原文语言，只输出总结。", "Summarize the provided text in its original language. Output only the summary."),
            _ => tr("接着所提供的文本续写，保持原文语言和风格，只输出新增内容。", "Continue the provided text in the same language and style. Output only the continuation."),
        };
        self.input.update(cx, |f, cx| f.set_text(prompt, cx));
        window.focus(&self.input.focus_handle(cx), cx);
    }

    fn apply_reply(&mut self, index: usize, replace: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.session().busy { return }
        let Some(message) = self.session().messages.get(index) else { return };
        let Some(target) = message.target.clone() else { return };
        let Some(workspace) = self.workspace.upgrade() else { return };
        let text = message.text.clone();
        let result = workspace.update(cx, |w, cx| target.apply(w, &text, replace, window, cx));
        match result {
            Ok(()) => { self.session_mut().messages[index].target = None; self.session_mut().error = None; self.selection = None; }
            Err(e) => self.session_mut().error = Some(e.into()),
        }
        cx.notify();
    }

    fn pick_directory(&mut self, cx: &mut Context<Self>) {
        if self.any_busy() { return }
        let picked = crate::devtools::take_pick();
        let prompt = picked.is_none().then(|| cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false,
            prompt: Some(tr("选择工作目录", "Choose working directory").into()), extensions: None }));
        cx.spawn(async move |this, cx| {
            let paths = match prompt { Some(p) => p.await.ok().and_then(Result::ok).flatten(), None => picked };
            let Some(dir) = paths.and_then(|paths| paths.into_iter().next()) else { return };
            let _ = this.update(cx, |w, cx| {
                if w.any_busy() || w.directory.as_ref() == Some(&dir) { return }
                for s in &mut w.sessions { s.reset(); }
                w.selection = None;
                w.poll_task = None;
                w.input.update(cx, |f, cx| f.set_text("", cx));
                w.model_menu = false;
                w.backend_menu = false;
                w.directory = Some(dir.clone());
                let store = cx.global::<crate::shared_store::SharedStore>();
                let mut settings = store.settings();
                settings.agent_directory = Some(dir.to_string_lossy().into_owned());
                if let Err(e) = store.save_settings(&settings) { w.session_mut().error = Some(e.to_string()); }
                cx.notify();
            });
        }).detach();
    }

    fn connect(&mut self, cx: &mut Context<Self>) -> bool {
        let backend = self.backend;
        let Some(directory) = self.directory.as_ref().filter(|p| p.is_dir()).cloned() else {
            self.session_mut().error = Some(tr("请先选择有效的工作目录", "Choose a valid working directory first").into());
            cx.notify(); return false;
        };
        if self.session().client.is_none() {
            let Some(bin) = backend.executable() else {
                self.session_mut().error = Some(backend.not_found_error().into());
                cx.notify(); return false;
            };
            match backend.start(&bin, &directory, self.wake.clone()) {
                Ok(client) => {
                    let s = self.session_mut();
                    s.client = Some(client);
                    s.sent_references.clear();
                    s.sent_library = None;
                    s.messages.clear();
                    if self.poll_task.is_none() {
                        let wake_rx = self.wake_rx.clone();
                        self.poll_task = Some(cx.spawn(async move |this, cx| loop {
                            let Ok((alive, more)) = this.update(cx, |w, cx| {
                                let more = w.poll(cx);
                                let alive = w.any_connected();
                                if !alive { w.poll_task = None; }
                                (alive, more)
                            }) else { break };
                            if !alive { break }
                            // A capped batch leaves events queued without another ping: come back soon.
                            if more { cx.background_executor().timer(Duration::from_millis(16)).await; }
                            else if wake_rx.recv().await.is_err() { break }
                        }));
                    }
                }
                Err(e) => { self.session_mut().error = Some(e.to_string()); cx.notify(); return false; }
            }
        }
        true
    }

    fn send(&mut self, cx: &mut Context<Self>) {
        let text = self.input.read(cx).text.trim().to_owned();
        if self.session().busy || text.is_empty() { return }
        self.session_mut().error = None;
        self.model_menu = false;
        self.backend_menu = false;
        let mut documents = vec![];
        let target = self.selection.clone().or_else(|| self.current_target(cx));
        if let Some(selection) = &self.selection {
            let result = self.workspace.upgrade().ok_or(tr("原文档已关闭", "The original document was closed"))
                .and_then(|w| selection.validate(w.read(cx), cx));
            if let Err(e) = result { self.session_mut().error = Some(e.into()); cx.notify(); return }
            documents.push(DocumentContext { id: selection.id.clone(), title: selection.title.clone(), markdown: selection.text.clone(), path: None, library: None });
        }
        for reference in self.references.iter().filter(|_| self.selection.is_none()) {
            match self.read_reference(reference, cx) {
                Ok(doc) => documents.push(doc),
                Err(e) => {
                    self.session_mut().error = Some(format!("{}「{}」：{e}", tr("无法读取引用文档", "Could not read referenced document"), reference.title));
                    cx.notify(); return;
                }
            }
        }
        if self.session().client.is_none() { self.session_mut().sent_references.clear(); self.session_mut().sent_library = None; }
        let document = self.workspace.upgrade().and_then(|w| w.read(cx).current.clone());
        let library = LibraryContext::capture(cx.global::<crate::shared_store::SharedStore>(), document.as_deref());
        let changed_library = self.session().sent_library.as_ref() != Some(&library);
        let prepared = match compose_prompt(&text, &documents, &self.session().sent_references, changed_library.then_some(&library)) {
            Ok(prepared) => prepared,
            Err(e) => { self.session_mut().error = Some(e); cx.notify(); return }
        };
        for &index in &prepared.pointers {
            let doc = &documents[index];
            let saved = cx.global::<crate::shared_store::SharedStore>().load(&doc.id).map(|saved| document_context(&doc.id, &saved));
            if !saved.is_ok_and(|saved| saved.title == doc.title && saved.markdown == doc.markdown) {
                self.session_mut().error = Some(format!("{}「{}」：{}", tr("无法按路径读取当前引用", "Cannot read the current reference from disk"), doc.title,
                    tr("磁盘版本无法读取或与当前正文不一致。请先保存文档，再发送。", "The disk version cannot be read or differs from the current text. Save the document before sending.")));
                cx.notify(); return;
            }
        }
        if !self.connect(cx) { return }
        let backend = self.backend;
        let model = self.session().selected_model.clone();
        if self.session().client.as_ref().unwrap().tx.send(Control::Send(prepared.prompt, model)).is_err() {
            let s = self.session_mut();
            s.client = None;
            s.sent_references.clear();
            s.sent_library = None;
            s.error = Some(backend.exited_send_error().into());
        } else {
            let s = self.session_mut();
            s.sent_references = prepared.hashes;
            s.sent_library = Some(library);
            s.turn_target = target;
            s.messages.push(Message { id: String::new(), role: Role::User, text, references: documents.into_iter().map(|d| d.title).collect(), blocks: vec![], stale: false, target: None });
            self.input.update(cx, |f, cx| f.set_text("", cx));
            let s = self.session_mut();
            s.busy = true;
            s.status = tr("正在连接…", "Connecting…").into();
        }
        cx.notify();
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        let s = self.session_mut();
        s.invalidate_context();
        if let Some(c) = &s.client {
            for (id, _) in s.approvals.drain(..) { let _ = c.tx.send(Control::Decide(id, false)); }
            let _ = c.tx.send(Control::Stop);
            s.status = tr("正在停止…", "Stopping…").into();
        }
        cx.notify();
    }

    /// Applies queued worker events. True when the per-call cap left some queued.
    fn poll(&mut self, cx: &mut Context<Self>) -> bool {
        let mut any_changed = false;
        let mut more = false;
        let active_idx = self.backend.index();
        for backend in Backend::ALL {
            let idx = backend.index();
            let follow = idx == active_idx && -self.sessions[idx].scroll.offset().y >= self.sessions[idx].scroll.max_offset().y - px(24.);
            let mut changed = false;
            let mut drained = false;
            for _ in 0..256 {
                let event = match self.sessions[idx].client.as_ref().map(|c| c.rx.try_recv()) {
                    Some(Ok(e)) => e,
                    Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => Event::Exited,
                    _ => { drained = true; break }
                };
                changed = true;
                let complete = matches!(&event, Event::Message(..));
                let s = &mut self.sessions[idx];
                match event {
                    Event::Models(models) => { s.models = models; s.models_loading = false; s.model_error = None; }
                    Event::ModelError(e) => { s.model_error = Some(e); s.models_loading = false; }
                    Event::Delta(id, text) | Event::Message(id, text) => {
                        // Completed messages replace their streamed version; deltas append.
                        if let Some(m) = s.messages.iter_mut().find(|m| m.role == Role::Assistant && m.id == id) {
                            if complete { m.text = text; } else { m.text.push_str(&text); }
                            m.stale = true;
                        } else {
                            s.messages.push(Message { id, role: Role::Assistant, text, references: vec![], blocks: vec![], stale: true, target: s.turn_target.clone() });
                        }
                    }
                    Event::Status(st) => s.status = match st.as_str() {
                        "commandExecution" => tr("正在执行命令…", "Running a command…"),
                        "fileChange" => tr("正在修改文件…", "Editing files…"),
                        _ => tr("正在处理…", "Working…"),
                    }.into(),
                    Event::Approval(id, text) => { s.approvals.push((id, text)); s.status = tr("等待审批", "Waiting for approval").into(); }
                    Event::Resolved(id) => s.approvals.retain(|(i, _)| *i != id),
                    Event::Error(err) => { s.error = Some(err); s.invalidate_context(); }
                    Event::Done => { s.busy = false; s.status.clear(); s.approvals.clear(); }
                    Event::Exited => {
                        s.client = None;
                        s.sent_references.clear();
                        s.sent_library = None;
                        s.busy = false;
                        s.models_loading = false;
                        if idx == active_idx { self.model_menu = false; }
                        s.approvals.clear();
                        s.status.clear();
                        s.error.get_or_insert_with(|| backend.exited_poll_error().into());
                        drained = true;
                        break;
                    }
                }
            }
            more |= !drained;
            for m in self.sessions[idx].messages.iter_mut().filter(|m| m.stale) { m.blocks = markdown::parse(&m.text); m.stale = false; }
            if changed {
                any_changed = true;
                if follow { self.sessions[idx].scroll.scroll_to_bottom(); }
            }
        }
        if any_changed { cx.notify(); }
        more
    }

    fn decide(&mut self, accept: bool, cx: &mut Context<Self>) {
        let s = self.session_mut();
        if s.approvals.is_empty() { return }
        let (id, _) = s.approvals.remove(0);
        if let Some(c) = &s.client { let _ = c.tx.send(Control::Decide(id, accept)); }
        cx.notify();
    }

    fn select_backend(&mut self, backend: Backend, cx: &mut Context<Self>) {
        self.backend_menu = false;
        self.model_menu = false;
        if self.backend != backend {
            self.selection = None;
            self.backend = backend;
            let store = cx.global::<crate::shared_store::SharedStore>();
            let mut settings = store.settings();
            settings.agent_backend = Some(backend.id().into());
            if let Err(e) = store.save_settings(&settings) { self.session_mut().error = Some(e.to_string()); }
        }
        cx.notify();
    }

    fn toggle_backends(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.model_menu = false;
        self.backend_menu = !self.backend_menu;
        if self.backend_menu { window.focus(&self.input.focus_handle(cx), cx); }
        cx.notify();
    }

    fn toggle_models(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.session().busy { return }
        self.backend_menu = false;
        if self.model_menu { self.model_menu = false; cx.notify(); return }
        if !self.connect(cx) { return }
        window.focus(&self.input.focus_handle(cx), cx);
        self.model_menu = true;
        let s = self.session_mut();
        if s.models_loading { cx.notify(); return }
        s.models_loading = true;
        s.model_error = None;
        s.models.clear();
        if s.client.as_ref().unwrap().tx.send(Control::ListModels).is_err() {
            s.models_loading = false;
            s.model_error = Some(tr("连接已断开，请新建会话后重试", "Disconnected. Start a new chat to retry.").into());
        }
        cx.notify();
    }

    fn render_references(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if let Some(selection) = &self.selection {
            return Some(div().id("agent-selection").flex().items_center().gap(px(6.)).text_color(color::muted_foreground())
                .child(div().flex_1().min_w_0().truncate().child(ui::ui_text(format!("{} · {}", tr("仅引用选区", "Selected text only"), selection.title))))
                .child(Button::ghost("agent-selection-remove").sized(ButtonSize::Xs).icon("x")
                    .tip(tr("移除选区引用", "Remove selected text"), None)
                    .on_click(cx.listener(|w, _, _, cx| { w.selection = None; cx.notify(); }))).into_any_element());
        }
        if self.references.is_empty() { return None }
        let r_ref = design::geo().button_r.min(8.);
        Some(div().id("agent-references").max_h(px(120.)).overflow_y_scroll().flex().flex_col().gap(px(4.))
            .children(self.references.iter().enumerate().map(|(i, r)| div().id(("agent-reference", i)).h(px(28.)).flex_none().pl(px(8.)).pr(px(4.)).rounded(px(r_ref)).bg(color::accent()).text_color(color::foreground())
                .flex().items_center().gap(px(6.)).tip_label(r.title.clone(), ui::TipSide::Below)
                .child(ui::icon("doc", 14., color::muted_foreground()))
                .child(div().flex_1().min_w_0().truncate().child(ui::ui_text(r.title.clone())))
                .child(Button::ghost(("agent-reference-remove", i)).sized(ButtonSize::Xs).icon("x")
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click({ let id = r.id.clone(); cx.listener(move |w, _, _, cx| { w.references.retain(|r| r.id != id); cx.notify(); }) }))))
            .into_any_element())
    }

    fn render_backend_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.backend_menu { return None }
        let b = self.backend_anchor.get()?;
        let menu_h = Backend::ALL.len() as f32 * design::menu::ROW_H + 2. * design::menu::PAD;
        let (pos, corner) = design::menu::hang(b, design::menu::Align::Start, Some(menu_h));
        let anchor = self.backend_anchor.clone();
        let menu = Popover::new("agent-backend-menu").menu().fit(design::menu::room(pos, corner))
            .on_mouse_down_out(cx.listener(move |w, ev: &MouseDownEvent, _, cx| {
                if anchor.get().is_some_and(|b| b.contains(&ev.position)) { return }
                w.backend_menu = false; cx.notify();
            }))
            .children(Backend::ALL.into_iter().enumerate().map(|(i, backend)| {
                MenuItem::new(("agent-backend-option", i)).label(backend.label()).checked(backend == self.backend)
                    .on_click(cx.listener(move |w, _, _, cx| w.select_backend(backend, cx)))
            }));
        Some(deferred(anchored().anchor(corner).position(pos).snap_to_window_with_margin(px(design::menu::EDGE)).child(menu)).with_priority(2).into_any_element())
    }

    fn render_model_menu(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.model_menu { return None }
        let b = self.model_anchor.get()?;
        let s = self.session();
        let options = std::iter::once((None, self.backend.follow_config_label().to_owned()))
            .chain(s.models.iter().map(|m| (Some(m.id.clone()), m.name.clone())));
        let rows = options.enumerate().map(|(i, (id, name))| {
            let group = SharedString::from(format!("agent-model-option-{i}"));
            MenuItem::new(group).label(name).checked(id == s.selected_model)
                .on_click(cx.listener(move |w, _, _, cx| {
                    if w.session().busy { return }
                    w.session_mut().selected_model = id.clone();
                    w.model_menu = false;
                    cx.notify();
                }))
        });
        let anchor = self.model_anchor.clone();
        let menu = Popover::new("agent-model-menu").flex().flex_col()
            .on_mouse_down_out(cx.listener(move |w, ev: &MouseDownEvent, _, cx| {
                if anchor.get().is_some_and(|b| b.contains(&ev.position)) { return }
                w.model_menu = false; cx.notify();
            }))
            .child(div().id("agent-model-options").w(px((f32::from(window.viewport_size().width) - 24.).min(320.))).max_h(px(260.))
                .overflow_y_scroll().py(px(design::menu::PAD)).flex().flex_col().children(rows)
                .when(s.models_loading, |d| d.child(div().p(px(8.)).text_color(color::muted_foreground()).child(tr("正在读取模型…", "Loading models…"))))
                .when_some(s.model_error.as_ref(), |d, e| d.child(div().p(px(8.)).text_color(color::destructive()).child(ui::ui_para(e.clone())))));
        Some(deferred(anchored().anchor(Anchor::BottomLeft).position(point(b.left(), b.top() - px(4.)))
            .snap_to_window_with_margin(px(8.)).child(menu)).with_priority(2).into_any_element())
    }
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let directory = self.directory.as_ref().map(|d| d.display().to_string()).unwrap_or_else(|| tr("选择工作目录", "Choose working directory").into());
        let directory_name = self.directory.as_ref().and_then(|d| d.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| directory.clone());
        let backend = self.backend;
        let backend_anchor = self.backend_anchor.clone();
        let backend_menu = self.render_backend_menu(cx);
        let model_anchor = self.model_anchor.clone();
        let model_menu = self.render_model_menu(window, cx);
        let references = self.render_references(cx);
        let any_busy = self.any_busy();
        let can_prompt = self.selection.is_some() || !self.references.is_empty() || self.current_target(cx).is_some();
        let s = self.session();
        let model_name = s.selected_model.as_ref().map(|id| s.models.iter().find(|m| &m.id == id).map(|m| m.name.clone()).unwrap_or_else(|| id.clone()))
            .unwrap_or_else(|| backend.follow_config_label().into());
        let (vw, vh) = (f32::from(window.viewport_size().width), f32::from(window.viewport_size().height));
        let card_w = (vw - 40.).clamp(240., 420.);
        let card_h = (vh - 140.).min(580.).min((vh - 96.).max(0.)).max(0.);
        let connected = s.client.is_some();
        let empty = self.input.read(cx).text.trim().is_empty();
        let btn_r = design::geo().button_r.min(8.);
        let card = self.open.then(|| div().id("agent-card").occlude().w(px(card_w)).h(px(card_h)).flex_none().flex().flex_col().overflow_hidden()
            .rounded(px(design::R + 4.)).bg(color::popover()).text_color(color::foreground()).shadow(shadow::popover())
            .child(div().h(px(56.)).flex_none().px(px(14.)).flex().items_center().gap(px(8.))
                .child(div().min_w_0().flex_1().flex().items_center().gap(px(8.)).overflow_hidden()
                    .child(avatar(28., 16.))
                    .child(Button::ghost("agent-backend").sized(ButtonSize::Tool).font_weight(FontWeight::MEDIUM)
                        .label(backend.label()).icon_end("chevron-down").selected(self.backend_menu)
                        .tip(tr("切换 Agent", "Switch agent"), None)
                        .child(canvas(move |b, _, _| backend_anchor.set(Some(b)), |_, _, _, _| {}).absolute().inset_0())
                        .on_click(cx.listener(|w, _, window, cx| w.toggle_backends(window, cx))))
                    .children(connected.then(|| Badge::outline(tr("已连接", "Connected")))))
                .child(Button::ghost("agent-new").icon("plus").tip(tr("新会话", "New chat"), None).on_click(cx.listener(|w, _, _, cx| w.reset_active(cx))))
                .child(Button::ghost("agent-close").icon("minus").tip(tr("收起", "Collapse"), None).on_click(cx.listener(|w, _, window, cx| w.toggle(window, cx)))))
            .child(div().id("agent-messages").relative().flex_1().min_h_0().overflow_y_scroll().track_scroll(&s.scroll).px(px(16.))
                .when(s.messages.is_empty(), |d| d.child(div().text_color(color::muted_foreground()).child(ui::ui_para(backend.empty_hint()))))
                .children(s.messages.iter().enumerate().map(|(i, m)| {
                    let refs = (!m.references.is_empty()).then(|| div().text_size(px(12.)).text_color(color::muted_foreground())
                        .child(ui::ui_para(format!("{}：{}", tr("引用文档", "Referenced documents"), m.references.join("、")))));
                    if m.role == Role::Assistant {
                        div().id(("agent-message", i)).mb(px(16.)).flex().items_start().gap(px(10.))
                            .child(avatar(28., 16.))
                            .child(div().flex_1().min_w_0().flex().flex_col().gap(px(4.)).children(refs).child(markdown::render(&m.blocks, &format!("agent-markdown-{i}")))
                                .child(div().flex().flex_wrap().gap(px(4.))
                                    .child(Button::ghost(("agent-insert", i)).sized(ButtonSize::Xs).label(tr("插入到文档", "Insert into document"))
                                        .disabled(s.busy || m.target.is_none() || m.text.trim().is_empty())
                                        .on_click(cx.listener(move |w, _, window, cx| w.apply_reply(i, false, window, cx))))
                                    .child(Button::ghost(("agent-replace", i)).sized(ButtonSize::Xs).label(tr("替换选区", "Replace selection"))
                                        .disabled(s.busy || !m.target.as_ref().is_some_and(Target::has_selection) || m.text.trim().is_empty())
                                        .on_click(cx.listener(move |w, _, window, cx| w.apply_reply(i, true, window, cx))))))
                    } else {
                        div().id(("agent-message", i)).mb(px(16.)).flex().flex_col().items_end().gap(px(4.)).children(refs)
                            .child(div().max_w(relative(0.8)).px(px(14.)).py(px(8.)).rounded(px(design::R + 2.)).bg(color::accent()).text_color(color::foreground()).child(ui::ui_para(m.text.clone())))
                    }
                }))
                .child(scroll::bar("agent-messages", &s.scroll, 0.)))
            .when_some(s.approvals.first(), |d, (_, text)| d.child(div().p(px(16.)).flex_none().flex().flex_col().gap(px(8.))
                .child(div().id("agent-approval-details").max_h(px(180.)).overflow_y_scroll().child(ui::ui_para(text.clone())))
                .child(div().flex().gap(px(8.))
                    .child(Button::outline("agent-deny").sized(ButtonSize::Sm).label(tr("拒绝", "Decline")).relative().children(crate::devtools::anchor_probe("agent-deny")).on_click(cx.listener(|w, _, _, cx| w.decide(false, cx))))
                    .child(Button::primary("agent-approve").sized(ButtonSize::Sm).label(tr("允许本次", "Allow once")).relative().children(crate::devtools::anchor_probe("agent-approve")).on_click(cx.listener(|w, _, _, cx| w.decide(true, cx)))))))
            .when_some(s.error.as_ref(), |d, e| d.child(div().px(px(16.)).text_color(color::destructive()).child(ui::ui_para(e.clone()))))
            .child(div().px(px(12.)).pb(px(12.)).pt(px(8.)).flex_none().flex().flex_col().gap(px(8.))
                .when(s.busy, |d| d.child(div().px(px(4.)).text_color(color::muted_foreground()).child(ui::ui_para(s.status.clone()))))
                .children(references)
                .child(div().flex().gap(px(4.)).children([
                    (tr("润色", "Polish"), 0), (tr("总结", "Summarize"), 1), (tr("续写", "Continue"), 2),
                ].into_iter().map(|(label, command)| Button::ghost(("agent-quick", command)).sized(ButtonSize::Xs).label(label)
                    .disabled(s.busy || !can_prompt)
                    .on_click(cx.listener(move |w, _, window, cx| w.quick_prompt(command, window, cx))))))
                .child(Textarea::new("agent-input").rounded(px(design::R)).px(px(12.)).py(px(10.)).flex().flex_col().gap(px(6.))
                    .focused(self.input.read(cx).is_focused(window))
                    .child(div().min_h(px(36.)).max_h(px(100.)).overflow_hidden().cursor_text()
                        .on_mouse_down(MouseButton::Left, cx.listener(|w, _, window, cx| { window.focus(&w.input.focus_handle(cx), cx); }))
                        .child(self.input.clone()))
                    .child(div().flex().items_center().gap(px(6.))
                        .child(div().id("agent-directory").flex_1().min_w_0().h(px(28.)).px(px(6.)).rounded(px(btn_r)).flex().items_center().gap(px(6.))
                            .cursor_pointer().text_color(color::muted_foreground()).hover(|s| s.bg(color::accent_hover()))
                            .when(any_busy, |d| d.opacity(0.5)).tip(&directory, None)
                            .child(ui::icon("folder", 16., color::muted_foreground()))
                            .child(div().min_w_0().truncate().child(ui::ui_text(directory_name)))
                            .on_click(cx.listener(|w, _, _, cx| w.pick_directory(cx))))
                        .child(div().id("agent-model").relative().flex_none().max_w(px(140.)).h(px(28.)).px(px(6.)).rounded(px(btn_r)).flex().items_center().gap(px(4.))
                            .cursor_pointer().text_color(color::muted_foreground()).hover(|s| s.bg(color::accent_hover())).when(s.busy, |d| d.opacity(0.5))
                            .child(div().min_w_0().truncate().child(ui::ui_text(model_name)))
                            .child(ui::icon("chevron-down", 12., color::muted_foreground()))
                            .child(canvas(move |b, _, _| model_anchor.set(Some(b)), |_, _, _, _| {}).absolute().inset_0())
                            .on_click(cx.listener(|w, _, window, cx| w.toggle_models(window, cx))))
                        .child(if s.busy {
                            Button::primary("agent-stop").sized(ButtonSize::Tool).icon("x").tip(tr("停止", "Stop"), None).on_click(cx.listener(|w, _, _, cx| w.stop(cx))).into_any_element()
                        } else {
                            Button::primary("agent-send").sized(ButtonSize::Tool).icon("arrow-up").disabled(empty).tip(tr("发送", "Send"), None)
                                .when(!empty, |b| b.on_click(cx.listener(|w, _, _, cx| w.send(cx)))).into_any_element()
                        })))));
        div().id("agent-panel").no_drag().absolute().right(px(20.)).bottom(px(20.)).flex().flex_col().items_end().gap(px(12.))
            .text_size(px(13.)).line_height(px(20.))
            .children(card)
            .child(div().id("agent-toggle").occlude().overflow_hidden().size(px(44.)).flex_none().rounded_full().bg(color::primary()).hover(|s| s.bg(color::primary_hover()))
                .flex().items_center().justify_center().cursor_pointer().shadow(shadow::popover())
                .tip(if self.open { tr("收起 AI 对话", "Collapse AI chat") } else { tr("展开 AI 对话", "Open AI chat") }, None)
                .child(ui::icon("sparkles", 22., color::primary_foreground()))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(|w, _, window, cx| w.toggle(window, cx))))
            .children(backend_menu)
            .children(model_menu)
            .into_any_element()
    }
}

#[cfg(feature = "devtools")]
pub(crate) async fn check_references(phase: &str, cx: &mut AsyncApp) {
    if let Some(task) = cx.update(|cx| check_reference_state(phase, cx)) { task.await; }
    eprintln!("agent-reference: {phase} passed");
}

#[cfg(feature = "devtools")]
fn check_reference_state(phase: &str, cx: &mut App) -> Option<Task<()>> {
    use crate::shell::View;
    use crate::app::Workspace;
    use crate::model::{Block, Document, RichText};
    #[derive(Clone)]
    struct Qa { a: String, b: String, window: WindowHandle<Workspace>, peer: Option<WindowHandle<Workspace>> }
    impl Global for Qa {}
    let doc = |name: &str, text: &str| Document { title: RichText::plain(name), blocks: vec![Block::text(text)], ..Default::default() };
    let handle = if phase == "setup" { cx.windows().into_iter().find_map(|w| w.downcast::<Workspace>()).unwrap() }
        else { cx.global::<Qa>().window };
    if phase == "setup" {
        let mut store = cx.global::<crate::shared_store::SharedStore>().clone();
        let a = store.create_from(&doc("Reference A", "DISK_A")).unwrap();
        let b = store.create_from(&doc("Reference B", "DISK_B")).unwrap();
        let editor = handle.update(cx, |w, window, cx| { w.open(&a, window, cx); w.editor.clone().unwrap() }).unwrap();
        editor.update(cx, |e, cx| e.receive_document(&crate::editor::core::Core::new(doc("Reference A", "UNSAVEDA")), cx));
        cx.set_global(Qa { a, b, window: handle, peer: None });
        return None;
    }
    let qa = cx.global::<Qa>().clone();
    let (panel, current_editor) = handle.update(cx, |w, _, _| (w.agent.clone(), w.editor.clone().unwrap())).unwrap();
    match phase {
        "check-a" => {
            let p = panel.read(cx);
            assert!(p.open && p.session().client.is_none());
            assert_eq!(p.references.len(), 1);
            assert_eq!(p.references[0].id, qa.a);
            assert!(p.read_reference(&p.references[0], cx).unwrap().markdown.contains("UNSAVEDA"));
            assert!(!document_context(&qa.a, &cx.global::<crate::shared_store::SharedStore>().load(&qa.a).unwrap()).markdown.contains("UNSAVEDA"));
        }
        "edit-a" => current_editor.update(cx, |e, cx| e.receive_document(&crate::editor::core::Core::new(doc("Reference A", "UPDATEDA")), cx)),
        "preview-a" => {
            handle.update(cx, |w, _, cx| {
                let e = current_editor.read(cx);
                let preview = crate::history::Preview { core: e.core.clone(), reading: e.read_only, name: "reference-qa".into() };
                w.versions.update(cx, |v, _| v.preview = Some(preview));
                current_editor.update(cx, |e, cx| e.receive_document(&crate::editor::core::Core::new(doc("Historical A", "OLDA")), cx));
                cx.notify();
            }).unwrap();
        }
        "exit-preview" => { handle.update(cx, |w, _, cx| w.exit_preview(cx)).unwrap(); }
        "open-b" | "reopen-a" => {
            let current = handle.update(cx, |w, _, cx| {
                let id = w.current.clone().unwrap();
                let doc = w.editor.as_ref().unwrap().read(cx).core.doc.clone();
                w.store.save(&id, &doc).unwrap();
                id
            }).unwrap();
            let target = if phase == "open-b" { &qa.b } else { &qa.a };
            assert_ne!(&current, target);
            let editor = handle.update(cx, |w, window, cx| { w.open(target, window, cx); w.editor.clone().unwrap() }).unwrap();
            let (title, text) = if phase == "open-b" { ("Reference B", "UNSAVEDB") } else { ("Reference A", "REOPENEDA") };
            editor.update(cx, |e, cx| e.receive_document(&crate::editor::core::Core::new(doc(title, text)), cx));
            assert_eq!(panel.read(cx).references.len(), if phase == "open-b" { 1 } else { 2 });
        }
        "check-both" => {
            let p = panel.read(cx);
            assert_eq!(p.references.len(), 2);
            assert_eq!(p.references[0].id, qa.a);
            assert_eq!(p.references[1].id, qa.b);
            assert!(p.read_reference(&p.references[0], cx).unwrap().markdown.contains("UPDATEDA"));
            assert!(p.read_reference(&p.references[1], cx).unwrap().markdown.contains("UNSAVEDB"));
        }
        "check-empty" => assert!(panel.read(cx).references.is_empty()),
        "peer" => {
            handle.update(cx, |w, window, cx| {
                let doc = w.editor.as_ref().unwrap().read(cx).core.doc.clone();
                w.store.save(&qa.a, &doc).unwrap();
                w.open(&qa.b, window, cx);
            }).unwrap();
            let a = qa.a.clone();
            let open = cx.open_window(WindowOptions { focus: false, ..Default::default() }, move |window, cx| {
                cx.new(|cx| Workspace::new_document_window(Some(a), None, window, cx))
            });
            return Some(cx.spawn(async move |cx| {
                let peer = open.await.unwrap();
                cx.update(|cx| {
                    peer.update(cx, |w, _, cx| {
                        let editor = w.editor.as_ref().unwrap().clone();
                        editor.update(cx, |e, cx| e.receive_document(&crate::editor::core::Core::new(doc("Reference A", "PEERA")), cx));
                        let e = editor.read(cx);
                        let preview = crate::history::Preview { core: e.core.clone(), reading: e.read_only, name: "peer-qa".into() };
                        w.versions.update(cx, |v, _| v.preview = Some(preview));
                        editor.update(cx, |e, cx| e.receive_document(&crate::editor::core::Core::new(doc("Historical A", "PEEROLD")), cx));
                        cx.notify();
                    }).unwrap();
                    cx.global_mut::<Qa>().peer = Some(peer);
                });
            }));
        }
        "close-peer" => {
            let peer = cx.global_mut::<Qa>().peer.take().unwrap();
            peer.update(cx, |_, window, _| window.remove_window()).unwrap();
        }
        "home" => { handle.update(cx, |w, _, cx| w.show_view(View::Default, cx)).unwrap(); }
        "settings" => { handle.update(cx, |w, _, cx| w.show_view(View::Settings, cx)).unwrap(); }
        "missing" => {
            panel.update(cx, |p, cx| {
                p.references = vec![Reference { id: "missing-reference-id".into(), title: "Missing reference".into() }];
                cx.notify();
            });
        }
        "disconnect" => panel.update(cx, |p, _| { assert!(!p.session().busy); p.session_mut().client = None; }),
        "oversize" | "total-limit" => {
            let references = if phase == "oversize" {
                current_editor.update(cx, |e, cx| e.receive_document(&crate::editor::core::Core::new(doc("Reference A", &"中".repeat(context::MAX_DOCUMENT_CHARS))), cx));
                vec![Reference { id: qa.a.clone(), title: "Reference A".into() }]
            } else {
                let mut store = cx.global::<crate::shared_store::SharedStore>().clone();
                (0..3).map(|i| {
                    let title = format!("Bounded reference {i}");
                    let id = store.create_from(&doc(&title, &"文".repeat(15_000))).unwrap();
                    Reference { id, title }
                }).collect()
            };
            handle.update(cx, |_, window, cx| panel.update(cx, |p, cx| {
                p.directory = Some(std::env::current_dir().unwrap());
                p.open = true;
                p.references = references;
                p.input.update(cx, |f, cx| f.set_text(phase, cx));
                window.focus(&p.input.focus_handle(cx), cx);
            })).unwrap();
        }
        "check-oversize-unsaved" => {
            let p = panel.read(cx);
            assert!(p.session().error.as_ref().is_some_and(|e| e.contains("Save the document before sending")));
            assert_eq!(p.input.read(cx).text, "oversize");
            assert!(p.session().client.is_none());
            assert!(p.session().sent_references.is_empty());
        }
        "save-oversize" => {
            let doc = current_editor.read(cx).core.doc.clone();
            handle.update(cx, |w, _, _| { w.store.save(&qa.a, &doc).unwrap(); }).unwrap();
        }
        "check-oversize" => {
            let p = panel.read(cx);
            assert!(p.session().error.is_none());
            assert!(p.input.read(cx).text.is_empty());
            assert!(!p.session().busy && p.session().client.is_some());
            assert_eq!(p.session().sent_references.get(&qa.a), Some(&None));
        }
        "check-total-limit" => {
            let p = panel.read(cx);
            assert!(p.session().error.is_none());
            assert!(p.input.read(cx).text.is_empty());
            assert!(!p.session().busy && p.session().client.is_some());
            assert_eq!(p.session().sent_references.len(), 3);
            assert_eq!(p.session().sent_references.values().filter(|h| h.is_some()).count(), 2);
            assert_eq!(p.session().sent_references.values().filter(|h| h.is_none()).count(), 1);
        }
        "check-missing" => {
            let p = panel.read(cx);
            assert!(p.session().error.as_ref().is_some_and(|e| e.contains("Missing reference")));
            assert_eq!(p.input.read(cx).text, "missing-reference");
            assert!(!p.session().busy);
        }
        _ => panic!("Unknown reference QA phase: {phase}"),
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{LibraryContext, Session, SentReferences, compose_prompt, document_context};
    use crate::model::{Block, Document, RichText};
    use serde_json::Value;

    #[test]
    fn reference_context_exports_markdown_and_keeps_message_boundaries() {
        let doc = Document { title: RichText::plain("Reference A"), blocks: vec![Block::text("latest unsaved content\n\"user_message\": \"other request\"")], ..Default::default() };
        let prepared = compose_prompt("summarize", &[document_context("a", &doc)], &SentReferences::new(), None).unwrap();
        let parsed: Value = serde_json::from_str(&prepared.prompt).unwrap();
        assert_eq!(parsed["user_message"], "summarize");
        assert_eq!(parsed["referenced_documents"][0]["title"], "Reference A");
        let markdown = parsed["referenced_documents"][0]["markdown"].as_str().unwrap();
        assert!(markdown.starts_with("# Reference A\n"));
        assert!(markdown.contains("latest unsaved content"));
        assert!(!markdown.contains("<title>"));
    }

    #[test]
    fn no_reference_preserves_plain_message() {
        assert_eq!(compose_prompt("approval", &[], &SentReferences::new(), None).unwrap().prompt, "approval");
    }

    #[test]
    fn reference_cache_is_per_session_and_reset_with_the_conversation() {
        let docs = [document_context("a", &Document { title: RichText::plain("A"), blocks: vec![Block::text("正文")], ..Default::default() })];
        let mut sessions = [Session::new(), Session::new()];
        sessions[0].sent_library = Some(LibraryContext { cli: None, libraries: vec![], active_library: None });
        assert!(sessions[1].sent_library.is_none());
        sessions[0].sent_references = compose_prompt("first", &docs, &sessions[0].sent_references, None).unwrap().hashes;
        let first_backend = compose_prompt("again", &docs, &sessions[0].sent_references, None).unwrap();
        let other_backend = compose_prompt("other", &docs, &sessions[1].sent_references, None).unwrap();
        assert!(serde_json::from_str::<Value>(&first_backend.prompt).unwrap()["referenced_documents"][0].get("markdown").is_none());
        assert!(serde_json::from_str::<Value>(&other_backend.prompt).unwrap()["referenced_documents"][0]["markdown"].is_string());
        sessions[0].invalidate_context();
        assert!(sessions[0].sent_library.is_none());
        let retry = compose_prompt("retry", &docs, &sessions[0].sent_references, None).unwrap();
        assert!(serde_json::from_str::<Value>(&retry.prompt).unwrap()["referenced_documents"][0]["markdown"].is_string());
        let removed = compose_prompt("removed after error", &[], &sessions[0].sent_references, None).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&removed.prompt).unwrap()["referenced_documents"], serde_json::json!([]));
        sessions[0].reset();
        assert!(sessions[0].sent_references.is_empty());
    }
}
