//! Shared local agent transport types and backend dispatch.

use crate::settings::tr;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::mpsc::{Receiver, Sender};

/// `Line` and `Eof` are the worker's own input: its stdout reader shares the control channel, so the worker blocks on one receiver.
pub enum Control { Send(String, Option<String>), ListModels, Stop, Decide(Value, bool), Shutdown, Line(std::io::Result<String>), Eof }

/// A worker pings it after queuing events, so the panel polls on demand instead of on a timer.
pub type Wake = async_channel::Sender<()>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model { pub id: String, pub name: String }

pub enum Event {
    Models(Vec<Model>),
    ModelError(String),
    Delta(String, String),
    Message(String, String),
    Status(String),
    Approval(Value, String),
    Resolved(Value),
    Error(String),
    Done,
    Exited,
}

pub struct Client { pub tx: Sender<Control>, pub rx: Receiver<Event>, worker: Option<std::thread::JoinHandle<()>> }
impl Client {
    pub(super) fn new(tx: Sender<Control>, rx: Receiver<Event>, worker: std::thread::JoinHandle<()>) -> Self {
        Self { tx, rx, worker: Some(worker) }
    }
}
impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.tx.send(Control::Shutdown);
        if let Some(worker) = self.worker.take() { let _ = worker.join(); }
    }
}

pub(super) struct OwnedChild(pub Child);
impl Drop for OwnedChild {
    fn drop(&mut self) { let _ = self.0.kill(); let _ = self.0.wait(); }
}

pub(super) fn find_executable(name: &str, extra_home_dirs: &[&str]) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    if let Some(home) = dirs::home_dir() {
        dirs.extend(extra_home_dirs.iter().map(|sub| home.join(sub)));
        dirs.extend([home.join(".local/bin"), home.join(".cargo/bin")]);
    }
    dirs.extend([PathBuf::from("/opt/homebrew/bin"), PathBuf::from("/usr/local/bin")]);
    let candidates: Vec<String> = if cfg!(windows) {
        vec![format!("{name}.exe"), format!("{name}.cmd"), name.to_owned()]
    } else {
        vec![name.to_owned()]
    };
    dirs.into_iter().flat_map(|d| candidates.iter().map(move |c| d.join(c))).find(|p| p.is_file())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Backend { #[default] Codex, Claude }

impl Backend {
    pub const ALL: [Backend; 2] = [Backend::Codex, Backend::Claude];

    pub fn id(self) -> &'static str {
        match self { Self::Codex => "codex", Self::Claude => "claude" }
    }

    pub fn from_id(s: &str) -> Self {
        match s { "claude" => Self::Claude, _ => Self::Codex }
    }

    pub fn index(self) -> usize {
        match self { Self::Codex => 0, Self::Claude => 1 }
    }

    pub fn label(self) -> &'static str {
        match self { Self::Codex => "Codex", Self::Claude => "Claude Code" }
    }

    pub fn executable(self) -> Option<PathBuf> {
        match self { Self::Codex => super::codex::executable(), Self::Claude => super::claude::executable() }
    }

    pub fn start(self, bin: &Path, cwd: &Path, wake: Wake) -> std::io::Result<Client> {
        match self { Self::Codex => super::codex::start(bin, cwd, wake), Self::Claude => super::claude::start(bin, cwd, wake) }
    }

    pub fn not_found_error(self) -> &'static str {
        match self {
            Self::Codex => tr("未找到 Codex，请先在终端安装并登录", "Codex not found. Install it and sign in from your terminal first."),
            Self::Claude => tr("未找到 Claude Code，请先在终端安装并登录", "Claude Code not found. Install it and sign in from your terminal first."),
        }
    }

    pub fn exited_send_error(self) -> &'static str {
        match self {
            Self::Codex => tr("Codex 已退出，请重新发送", "Codex exited. Send again to reconnect."),
            Self::Claude => tr("Claude Code 已退出，请重新发送", "Claude Code exited. Send again to reconnect."),
        }
    }

    pub fn exited_poll_error(self) -> &'static str {
        match self {
            Self::Codex => tr("Codex 已退出，重新发送将开始新会话", "Codex exited. Sending again starts a new session."),
            Self::Claude => tr("Claude Code 已退出，重新发送将开始新会话", "Claude Code exited. Sending again starts a new session."),
        }
    }

    pub fn follow_config_label(self) -> &'static str {
        match self {
            Self::Codex => tr("跟随本机 Codex 配置", "Follow Codex configuration"),
            Self::Claude => tr("跟随本机 Claude Code 配置", "Follow Claude Code configuration"),
        }
    }

    pub fn empty_hint(self) -> &'static str {
        match self {
            Self::Codex => tr("选择工作目录后，与本机 Codex 对话。目录变更将开始新会话。", "Choose a directory to chat with local Codex. Changing directories starts a new session."),
            Self::Claude => tr("选择工作目录后，与本机 Claude Code 对话。目录变更将开始新会话。", "Choose a directory to chat with local Claude Code. Changing directories starts a new session."),
        }
    }
}
