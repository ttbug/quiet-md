//! Claude Code CLI (`-p --input-format stream-json --output-format stream-json`) over stdio.
//! Only this module owns the child process.

use super::backend::{Client, Control, Event, Model, OwnedChild, Wake, find_executable};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Sender};

pub fn executable() -> Option<PathBuf> { find_executable("claude", &[".claude/local"]) }

pub fn start(bin: &Path, cwd: &Path, wake: Wake) -> std::io::Result<Client> {
    let mut command = Command::new(bin);
    command.args([
        "-p",
        "--input-format", "stream-json",
        "--output-format", "stream-json",
        "--verbose",
        "--include-partial-messages",
        "--permission-prompt-tool", "stdio",
        "--permission-mode", "default",
    ]).current_dir(cwd).env_remove("CLAUDECODE")
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    { use std::os::windows::process::CommandExt; command.creation_flags(0x08000000); }
    let mut child = OwnedChild(command.spawn()?);
    let stdout = child.0.stdout.take().expect("piped stdout");
    let mut stdin = child.0.stdin.take().expect("piped stdin");
    let (tx, controls) = mpsc::channel();
    let (events, rx) = mpsc::channel();
    // The reader feeds stdout lines into the control channel, so the worker blocks on one receiver and sleeps while idle.
    let lines_tx = tx.clone();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            if lines_tx.send(Control::Line(line)).is_err() { return }
        }
        let _ = lines_tx.send(Control::Eof);
    });
    let worker = std::thread::spawn(move || {
        let _child = child;
        let mut protocol = Protocol::new();
        let mut out = vec![];
        protocol.initialize(&mut out);
        loop {
            for v in out.drain(..) {
                if writeln!(stdin, "{v}").and_then(|_| stdin.flush()).is_err() { let _ = events.send(Event::Exited); let _ = wake.try_send(()); return }
            }
            let Ok(first) = controls.recv() else { return };
            for c in std::iter::once(first).chain(controls.try_iter().take(255)) {
                match c {
                    Control::Shutdown => return,
                    Control::Eof => { let _ = events.send(Event::Exited); let _ = wake.try_send(()); return }
                    Control::Line(Err(e)) => { let _ = events.send(Event::Error(e.to_string())); let _ = events.send(Event::Exited); let _ = wake.try_send(()); return }
                    Control::Line(Ok(line)) if line.trim().is_empty() => {}
                    Control::Line(Ok(line)) => match serde_json::from_str(&line) {
                        Ok(v) => protocol.receive(v, &mut out, &events),
                        Err(_) => { let _ = events.send(Event::Error("Invalid Claude Code protocol message".into())); let _ = events.send(Event::Exited); let _ = wake.try_send(()); return }
                    },
                    c => protocol.control(c, &mut out, &events),
                }
            }
            let _ = wake.try_send(());
        }
    });
    Ok(Client::new(tx, rx, worker))
}

fn tool_status(name: &str) -> &'static str {
    match name {
        "Bash" => "commandExecution",
        "Edit" | "Write" | "NotebookEdit" => "fileChange",
        _ => "working",
    }
}

fn format_approval(req: &Value) -> String {
    let tool = req["tool_name"].as_str().unwrap_or_default();
    let display = req["display_name"].as_str().filter(|s| !s.is_empty()).unwrap_or(tool);
    let title = match tool {
        "Bash" => "Run command",
        "Edit" | "Write" | "NotebookEdit" => "File changes",
        _ if !display.is_empty() => display,
        _ => "Tool request",
    };
    let mut parts = vec![title.to_owned()];
    if let Some(desc) = req["description"].as_str().filter(|s| !s.is_empty()) {
        parts.push(desc.to_owned());
    }
    let input = &req["input"];
    match tool {
        "Bash" => {
            if let Some(cmd) = input["command"].as_str().filter(|s| !s.is_empty()) { parts.push(cmd.to_owned()); }
        }
        "Edit" => {
            if let Some(path) = input["file_path"].as_str().filter(|s| !s.is_empty()) { parts.push(path.to_owned()); }
            if let (Some(old), Some(new)) = (input["old_string"].as_str(), input["new_string"].as_str()) {
                parts.push(format!("- {old}\n+ {new}"));
            }
        }
        "Write" => {
            if let Some(path) = input["file_path"].as_str().filter(|s| !s.is_empty()) { parts.push(path.to_owned()); }
            if let Some(content) = input["content"].as_str().filter(|s| !s.is_empty()) {
                let preview: String = content.chars().take(400).collect();
                parts.push(if content.chars().count() > 400 { format!("{preview}…") } else { preview });
            }
        }
        _ => {
            if input.as_object().is_some_and(|m| !m.is_empty())
                && let Ok(pretty) = serde_json::to_string_pretty(input) {
                parts.push(pretty);
            }
        }
    }
    parts.join("\n")
}

fn response_error(resp: &Value, fallback: &str) -> String {
    resp["error"].as_str()
        .or_else(|| resp["error"]["message"].as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback)
        .to_owned()
}

struct Protocol {
    ready: bool,
    busy: bool,
    stopping: bool,
    pending_prompt: Option<(String, Option<String>)>,
    active_model: Option<String>,
    pending_model_switch: Option<Option<String>>,
    models_requested: bool,
    models: Vec<Model>,
    next_req: u64,
    requests: HashMap<String, String>,
    approvals: HashMap<String, Value>,
    turn_seq: u64,
    stream_msg_id: Option<String>,
    emitted_message: bool,
}

impl Protocol {
    fn new() -> Self {
        Self {
            ready: false, busy: false, stopping: false, pending_prompt: None,
            active_model: None, pending_model_switch: None, models_requested: false,
            models: vec![], next_req: 0, requests: HashMap::new(), approvals: HashMap::new(),
            turn_seq: 0, stream_msg_id: None, emitted_message: false,
        }
    }

    fn request(&mut self, subtype: &str, mut body: Value, out: &mut Vec<Value>) {
        self.next_req += 1;
        let id = format!("req_{}", self.next_req);
        self.requests.insert(id.clone(), subtype.into());
        if let Some(obj) = body.as_object_mut() { obj.insert("subtype".into(), json!(subtype)); }
        out.push(json!({"type":"control_request","request_id":id,"request":body}));
    }

    fn initialize(&mut self, out: &mut Vec<Value>) {
        if !self.ready && !self.requests.values().any(|s| s == "initialize") {
            self.request("initialize", json!({}), out);
        }
    }

    fn begin(&mut self, out: &mut Vec<Value>) {
        if !self.ready || self.busy || self.pending_model_switch.is_some() { return }
        let Some((_, desired)) = &self.pending_prompt else { return };
        if desired != &self.active_model {
            let desired = desired.clone();
            let body = json!({"model": desired.as_deref().unwrap_or("default")});
            self.pending_model_switch = Some(desired);
            self.request("set_model", body, out);
            return;
        }
        let (text, _) = self.pending_prompt.take().unwrap();
        self.busy = true;
        self.turn_seq += 1;
        self.stream_msg_id = None;
        self.emitted_message = false;
        out.push(json!({"type":"user","message":{"role":"user","content":text}}));
    }

    fn control(&mut self, c: Control, out: &mut Vec<Value>, events: &Sender<Event>) {
        match c {
            Control::Send(text, model) => {
                self.stopping = false;
                self.pending_prompt = Some((text, model));
                self.initialize(out);
                self.begin(out);
            }
            Control::ListModels => {
                if self.ready {
                    let _ = events.send(Event::Models(self.models.clone()));
                } else {
                    self.models_requested = true;
                    self.initialize(out);
                }
            }
            Control::Stop => {
                self.stopping = true;
                self.pending_prompt = None;
                if self.busy {
                    self.request("interrupt", json!({}), out);
                } else if self.ready && self.pending_model_switch.is_none() {
                    self.stopping = false;
                    let _ = events.send(Event::Done);
                }
            }
            Control::Decide(id, accept) => {
                let saved = id.as_str().and_then(|k| self.approvals.remove(k));
                let response = if accept {
                    json!({"behavior":"allow","updatedInput":saved.unwrap_or_else(|| json!({}))})
                } else {
                    json!({"behavior":"deny","message":"User declined"})
                };
                out.push(json!({"type":"control_response","response":{"subtype":"success","request_id":id,"response":response}}));
            }
            Control::Shutdown | Control::Line(_) | Control::Eof => {}
        }
    }

    fn receive(&mut self, v: Value, out: &mut Vec<Value>, events: &Sender<Event>) {
        match v["type"].as_str().unwrap_or_default() {
            "control_response" => self.receive_control_response(&v["response"], out, events),
            "control_request" => self.receive_control_request(&v, out, events),
            "system" => {
                if v["subtype"] == "status" && v["status"] == "requesting" {
                    let _ = events.send(Event::Status("working".into()));
                }
            }
            "stream_event" if v["parent_tool_use_id"].is_null() => {
                let ev = &v["event"];
                match ev["type"].as_str().unwrap_or_default() {
                    "message_start" => {
                        if let Some(id) = ev["message"]["id"].as_str().filter(|s| !s.is_empty()) {
                            self.stream_msg_id = Some(id.into());
                        }
                    }
                    "content_block_start" if ev["content_block"]["type"] == "tool_use" => {
                        let name = ev["content_block"]["name"].as_str().unwrap_or_default();
                        let _ = events.send(Event::Status(tool_status(name).into()));
                    }
                    "content_block_delta" if ev["delta"]["type"] == "text_delta" => {
                        let text = ev["delta"]["text"].as_str().unwrap_or_default();
                        if !text.is_empty() {
                            let id = self.stream_msg_id.clone()
                                .or_else(|| v["api_message_id"].as_str().filter(|s| !s.is_empty()).map(str::to_owned))
                                .unwrap_or_else(|| format!("claude-{}", self.turn_seq));
                            self.emitted_message = true;
                            let _ = events.send(Event::Delta(id, text.into()));
                        }
                    }
                    _ => {}
                }
            }
            "assistant" if v["parent_tool_use_id"].is_null() => {
                let msg = &v["message"];
                let mut text = String::new();
                if let Some(blocks) = msg["content"].as_array() {
                    for block in blocks {
                        match block["type"].as_str().unwrap_or_default() {
                            "text" => {
                                if let Some(t) = block["text"].as_str() { text.push_str(t); }
                            }
                            "tool_use" => {
                                let name = block["name"].as_str().unwrap_or_default();
                                let _ = events.send(Event::Status(tool_status(name).into()));
                            }
                            _ => {}
                        }
                    }
                }
                if !text.is_empty() {
                    let id = msg["id"].as_str().filter(|s| !s.is_empty()).map(str::to_owned)
                        .or_else(|| self.stream_msg_id.clone())
                        .unwrap_or_else(|| format!("claude-{}", self.turn_seq));
                    self.emitted_message = true;
                    let _ = events.send(Event::Message(id, text));
                }
                if let Some(err) = v["error"].as_str().filter(|s| !s.is_empty()) && !self.stopping {
                    let _ = events.send(Event::Error(err.into()));
                }
            }
            "result" => {
                let was_stopping = self.stopping || self.requests.values().any(|s| s == "interrupt");
                self.busy = false;
                self.stopping = false;
                self.approvals.clear();
                self.stream_msg_id = None;
                let is_err = v["is_error"] == true || v["subtype"].as_str().is_some_and(|s| s.starts_with("error"));
                if !was_stopping && is_err {
                    let msg = v["errors"].as_array()
                        .map(|arr| arr.iter().filter_map(|e| e.as_str()).collect::<Vec<_>>().join("\n"))
                        .filter(|s| !s.is_empty())
                        .or_else(|| v["result"].as_str().filter(|s| !s.is_empty()).map(str::to_owned))
                        .or_else(|| v["subtype"].as_str().filter(|s| !s.is_empty()).map(str::to_owned))
                        .unwrap_or_else(|| "Claude Code error".into());
                    let _ = events.send(Event::Error(msg));
                } else if !was_stopping && !self.emitted_message
                    && let Some(res) = v["result"].as_str().filter(|s| !s.is_empty()) {
                    let _ = events.send(Event::Message(format!("claude-{}", self.turn_seq), res.into()));
                }
                let _ = events.send(Event::Done);
                self.begin(out);
            }
            _ => {}
        }
    }

    fn receive_control_response(&mut self, resp: &Value, out: &mut Vec<Value>, events: &Sender<Event>) {
        let Some(req_id) = resp["request_id"].as_str() else { return };
        let Some(kind) = self.requests.remove(req_id) else { return };
        if resp["subtype"] == "error" {
            let err = response_error(resp, "Claude Code request failed");
            match kind.as_str() {
                "initialize" => {
                    if self.models_requested {
                        self.models_requested = false;
                        let _ = events.send(Event::ModelError(err.clone()));
                    }
                    self.pending_prompt = None;
                    self.stopping = false;
                    let _ = events.send(Event::Error(err));
                    let _ = events.send(Event::Done);
                }
                "set_model" => {
                    self.pending_model_switch = None;
                    self.pending_prompt = None;
                    self.stopping = false;
                    let _ = events.send(Event::Error(err));
                    let _ = events.send(Event::Done);
                }
                _ => {}
            }
            return;
        }
        match kind.as_str() {
            "initialize" => {
                self.ready = true;
                self.models.clear();
                if let Some(items) = resp["response"]["models"].as_array() {
                    for item in items {
                        let Some(id) = item["value"].as_str().filter(|s| !s.is_empty() && *s != "default") else { continue };
                        if self.models.iter().any(|m| m.id == id) { continue }
                        let name = item["displayName"].as_str().filter(|s| !s.is_empty()).unwrap_or(id);
                        self.models.push(Model { id: id.into(), name: name.into() });
                    }
                }
                if self.models_requested {
                    self.models_requested = false;
                    let _ = events.send(Event::Models(self.models.clone()));
                }
                if self.stopping {
                    self.stopping = false;
                    self.pending_prompt = None;
                    let _ = events.send(Event::Done);
                } else {
                    self.begin(out);
                }
            }
            "set_model" => {
                let desired = self.pending_model_switch.take().flatten();
                self.active_model = desired;
                if self.stopping {
                    self.stopping = false;
                    self.pending_prompt = None;
                    let _ = events.send(Event::Done);
                } else {
                    self.begin(out);
                }
            }
            _ => {}
        }
    }

    fn receive_control_request(&mut self, v: &Value, out: &mut Vec<Value>, events: &Sender<Event>) {
        let req_id = v["request_id"].clone();
        let req = &v["request"];
        let subtype = req["subtype"].as_str().unwrap_or_default();
        if subtype == "can_use_tool" {
            if let Some(k) = req_id.as_str() {
                self.approvals.insert(k.into(), req["input"].clone());
            }
            let _ = events.send(Event::Approval(req_id, format_approval(req)));
        } else {
            out.push(json!({"type":"control_response","response":{"subtype":"error","request_id":req_id,"error":"This interaction is not supported by Quiet.md"}}));
            let _ = events.send(Event::Error(format!("Unsupported Claude Code interaction: {subtype}")));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn initialize_parses_models_skips_default_and_duplicates() {
        let (tx, rx) = mpsc::channel();
        let mut p = Protocol::new();
        let mut out = vec![];
        p.control(Control::ListModels, &mut out, &tx);
        p.control(Control::ListModels, &mut out, &tx);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0]["request"]["subtype"], "initialize");
        let req_id = out[0]["request_id"].as_str().unwrap().to_owned();
        p.receive(json!({
            "type":"control_response",
            "response":{"subtype":"success","request_id":req_id,"response":{"models":[
                {"value":"default","displayName":"Default (recommended)"},
                {"value":"sonnet","displayName":"Sonnet"},
                {"value":"sonnet","displayName":"Duplicate Sonnet"},
                {"value":"opus","displayName":""}
            ]}}
        }), &mut out, &tx);
        assert!(matches!(rx.recv().unwrap(), Event::Models(models) if models == vec![
            Model { id:"sonnet".into(), name:"Sonnet".into() },
            Model { id:"opus".into(), name:"opus".into() }
        ]));
        p.control(Control::ListModels, &mut out, &tx);
        assert_eq!(out.len(), 1);
        assert!(matches!(rx.recv().unwrap(), Event::Models(models) if models.len() == 2));
    }

    #[test]
    fn handshake_stream_ignores_thinking_and_continues_session() {
        let (tx, rx) = mpsc::channel();
        let mut p = Protocol::new();
        let mut out = vec![];
        p.initialize(&mut out);
        p.control(Control::Send("hello".into(), None), &mut out, &tx);
        assert_eq!(out.len(), 1);
        let init_id = out[0]["request_id"].as_str().unwrap().to_owned();
        p.receive(json!({"type":"control_response","response":{"subtype":"success","request_id":init_id,"response":{"models":[]}}}), &mut out, &tx);
        assert_eq!(out.last().unwrap()["type"], "user");
        assert_eq!(out.last().unwrap()["message"]["content"], "hello");
        p.receive(json!({"type":"stream_event","parent_tool_use_id":null,"event":{"type":"message_start","message":{"id":"msg_1"}}}), &mut out, &tx);
        p.receive(json!({"type":"stream_event","parent_tool_use_id":null,"event":{"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":"secret"}}}), &mut out, &tx);
        assert!(rx.try_recv().is_err());
        p.receive(json!({"type":"stream_event","parent_tool_use_id":null,"event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"你好"}}}), &mut out, &tx);
        assert!(matches!(rx.recv().unwrap(), Event::Delta(id, s) if id == "msg_1" && s == "你好"));
        p.receive(json!({"type":"assistant","parent_tool_use_id":null,"message":{"id":"msg_1","content":[{"type":"thinking","thinking":"secret"},{"type":"text","text":"你好世界"}]}}), &mut out, &tx);
        assert!(matches!(rx.recv().unwrap(), Event::Message(id, s) if id == "msg_1" && s == "你好世界"));
        p.receive(json!({"type":"result","subtype":"success","is_error":false,"result":"你好世界"}), &mut out, &tx);
        assert!(matches!(rx.recv().unwrap(), Event::Done));
        assert!(rx.try_recv().is_err());
        p.control(Control::Send("again".into(), None), &mut out, &tx);
        assert_eq!(out.last().unwrap()["type"], "user");
        assert_eq!(out.last().unwrap()["message"]["content"], "again");
    }

    #[test]
    fn model_switch_and_restore_default_via_set_model() {
        let (tx, rx) = mpsc::channel();
        let mut p = Protocol::new();
        p.ready = true;
        let mut out = vec![];
        p.control(Control::Send("first".into(), Some("sonnet".into())), &mut out, &tx);
        assert_eq!(out.last().unwrap()["request"]["subtype"], "set_model");
        assert_eq!(out.last().unwrap()["request"]["model"], "sonnet");
        let req1 = out.last().unwrap()["request_id"].as_str().unwrap().to_owned();
        p.receive(json!({"type":"control_response","response":{"subtype":"success","request_id":req1,"response":{"model":"sonnet"}}}), &mut out, &tx);
        assert_eq!(out.last().unwrap()["type"], "user");
        assert_eq!(out.last().unwrap()["message"]["content"], "first");
        p.receive(json!({"type":"result","subtype":"success","is_error":false,"result":"ok"}), &mut out, &tx);
        while rx.try_recv().is_ok() {}
        p.control(Control::Send("second".into(), None), &mut out, &tx);
        assert_eq!(out.last().unwrap()["request"]["subtype"], "set_model");
        assert_eq!(out.last().unwrap()["request"]["model"], "default");
        let req2 = out.last().unwrap()["request_id"].as_str().unwrap().to_owned();
        p.receive(json!({"type":"control_response","response":{"subtype":"success","request_id":req2,"response":{"model":"default"}}}), &mut out, &tx);
        assert_eq!(out.last().unwrap()["type"], "user");
        assert_eq!(out.last().unwrap()["message"]["content"], "second");
    }

    #[test]
    fn can_use_tool_approval_allow_and_deny() {
        let (tx, rx) = mpsc::channel();
        let mut p = Protocol::new();
        let mut out = vec![];
        p.receive(json!({
            "type":"control_request","request_id":"perm_1",
            "request":{"subtype":"can_use_tool","tool_name":"Write","display_name":"Write","description":"test.txt","input":{"file_path":"/tmp/test.txt","content":"hi"}}
        }), &mut out, &tx);
        assert!(matches!(rx.recv().unwrap(), Event::Approval(id, text) if id == "perm_1" && text.contains("File changes") && text.contains("test.txt")));
        p.control(Control::Decide(json!("perm_1"), true), &mut out, &tx);
        assert_eq!(out.last().unwrap(), &json!({
            "type":"control_response",
            "response":{"subtype":"success","request_id":"perm_1","response":{"behavior":"allow","updatedInput":{"file_path":"/tmp/test.txt","content":"hi"}}}
        }));
        p.receive(json!({
            "type":"control_request","request_id":"perm_2",
            "request":{"subtype":"can_use_tool","tool_name":"Bash","input":{"command":"echo hi"}}
        }), &mut out, &tx);
        assert!(matches!(rx.recv().unwrap(), Event::Approval(id, text) if id == "perm_2" && text.contains("Run command") && text.contains("echo hi")));
        p.control(Control::Decide(json!("perm_2"), false), &mut out, &tx);
        assert_eq!(out.last().unwrap(), &json!({
            "type":"control_response",
            "response":{"subtype":"success","request_id":"perm_2","response":{"behavior":"deny","message":"User declined"}}
        }));
    }

    #[test]
    fn stop_during_handshake_and_during_turn_suppresses_interrupt_error() {
        let (tx, rx) = mpsc::channel();
        let mut p = Protocol::new();
        let mut out = vec![];
        p.control(Control::Send("cancel me".into(), None), &mut out, &tx);
        p.control(Control::Stop, &mut out, &tx);
        let init_id = out[0]["request_id"].as_str().unwrap().to_owned();
        p.receive(json!({"type":"control_response","response":{"subtype":"success","request_id":init_id,"response":{"models":[]}}}), &mut out, &tx);
        assert!(matches!(rx.recv().unwrap(), Event::Done));
        assert!(!out.iter().any(|m| m["type"] == "user"));

        p.control(Control::Send("run".into(), None), &mut out, &tx);
        assert_eq!(out.last().unwrap()["type"], "user");
        p.control(Control::Stop, &mut out, &tx);
        assert_eq!(out.last().unwrap()["request"]["subtype"], "interrupt");
        p.receive(json!({"type":"result","subtype":"error_during_execution","is_error":true,"errors":["interrupted"]}), &mut out, &tx);
        assert!(matches!(rx.recv().unwrap(), Event::Done));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn unknown_control_request_rejected_and_tool_only_assistant_skips_empty_message() {
        let (tx, rx) = mpsc::channel();
        let mut p = Protocol::new();
        let mut out = vec![];
        p.receive(json!({"type":"assistant","parent_tool_use_id":null,"message":{"id":"msg_tool","content":[{"type":"tool_use","name":"Bash","input":{}}]}}), &mut out, &tx);
        assert!(matches!(rx.recv().unwrap(), Event::Status(s) if s == "commandExecution"));
        assert!(rx.try_recv().is_err());
        p.receive(json!({"type":"control_request","request_id":"unk_1","request":{"subtype":"elicitation"}}), &mut out, &tx);
        assert_eq!(out.last().unwrap()["response"]["subtype"], "error");
        assert!(matches!(rx.recv().unwrap(), Event::Error(s) if s.contains("elicitation")));
    }

    #[test]
    #[ignore = "requires a locally installed, signed-in Claude Code CLI and network access"]
    fn live_claude_round_trip() {
        let bin = executable().expect("Claude Code installed");
        let cwd = std::env::temp_dir().join(format!("quiet-claude-live-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&cwd).unwrap();
        let client = start(&bin, &cwd, async_channel::bounded(1).0).unwrap();
        client.tx.send(Control::ListModels).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(45);
        loop {
            match client.rx.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now())).expect("Model list within 45 seconds") {
                Event::Models(models) => {
                    assert!(models.iter().all(|m| !m.id.is_empty()));
                    eprintln!("Claude Code model catalog: {} entries", models.len());
                    break;
                }
                Event::ModelError(e) | Event::Error(e) => panic!("Claude Code model list: {e}"),
                Event::Exited => panic!("Claude Code exited"),
                _ => {}
            }
        }
        let context = crate::agent::DocumentContext { id: "synthetic".into(), title: "Synthetic reference".into(), markdown: "# Synthetic reference\n\nQUIET_AGENT_OK".into(), path: None, library: None };
        let first = crate::agent::compose_prompt("Read the referenced document and reply with its exact token only. Do not use any tools.", &[context], &Default::default(), None).unwrap().prompt;
        for prompt in [first, "What exact token did you just reply? Reply with it only. Do not use any tools.".into()] {
            client.tx.send(Control::Send(prompt, None)).unwrap();
            let deadline = std::time::Instant::now() + Duration::from_secs(90);
            let mut answer = String::new();
            loop {
                match client.rx.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now())).expect("Claude Code response within 90 seconds") {
                    Event::Message(_, s) => answer.push_str(&s),
                    Event::Error(e) => panic!("Claude Code: {e}"),
                    Event::Approval(_, _) => panic!("Unexpected tool approval for a text-only prompt"),
                    Event::Exited => panic!("Claude Code exited"),
                    Event::Done => break,
                    _ => {}
                }
            }
            assert!(answer.contains("QUIET_AGENT_OK"), "Unexpected answer: {answer}");
        }
        let _ = std::fs::remove_dir_all(&cwd);
    }
}
