//! Desktop Settings › Sync: manual Memos download, with work off the UI thread.
use gpui::*;
use crate::design::{Button, Card, Field, Item, color, geo};
use crate::input::TextField;
use crate::settings::tr;
use fdl_core::memos::{self, Client, Config};
use std::collections::HashSet;
use std::path::PathBuf;

pub struct Panel {
    base: Entity<TextField>,
    config: Config,
    pub folders: Vec<(String, PathBuf)>,
    pub blocked: HashSet<String>,
    busy: bool,
    message: String,
    sample: bool,
}

impl Panel {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let loaded = memos::load_config();
        let message = loaded.as_ref().err().map(ToString::to_string).unwrap_or_default();
        let config = loaded.unwrap_or_default();
        let base = cx.new(|cx| { let mut f = TextField::new("https://memos.example.com", cx); f.set_text(&config.base, cx); f });
        Self { base, config, folders: vec![], blocked: HashSet::new(), busy: false, message, sample: false }
    }

    pub fn sample(cx: &mut Context<Self>) -> Self {
        let base = cx.new(|cx| TextField::new("https://memos.example.com", cx));
        let target = PathBuf::from("Memos");
        Self { base, config: Config { base: String::new(), target: target.clone() }, folders: vec![("Memos".into(), target)], blocked: HashSet::new(), busy: false, message: String::new(), sample: true }
    }

    fn run(&mut self, check: bool, pasted: Option<String>, cx: &mut Context<Self>) {
        if self.busy { return }
        if self.sample { self.message = tr("组件预览：不会连接或写入文件", "Component preview: no connection or files written").into(); cx.notify(); return }
        let base = match memos::base_url(&self.base.read(cx).text) { Ok(b) => b, Err(e) => { self.message = e.to_string(); cx.notify(); return } };
        if !check && !self.folders.iter().any(|f| f.1 == self.config.target) {
            self.message = tr("请先选择目标文件夹", "Choose a destination folder first").into(); cx.notify(); return
        }
        self.config.base = base.clone();
        let config = self.config.clone();
        let mut blocked = self.blocked.clone();
        for h in cx.windows().into_iter().filter_map(|h| h.downcast::<crate::app::Workspace>()) {
            if let Ok(entity) = h.entity(cx) {
                let w = entity.read(cx);
                blocked.extend(w.current.iter().cloned());
                blocked.extend(w.tabs.parked_pages());
            }
        }
        self.busy = true;
        self.message = tr("正在连接 Memos…", "Connecting to Memos…").into();
        cx.notify();
        let work = cx.background_executor().spawn(async move { (|| -> anyhow::Result<String> {
            if let Some(t) = pasted { memos::set_token(&base, &t)?; }
            let token = memos::token(&base)?;
            let http = fdl_core::remote::UreqHttp::new(None);
            let client = Client { http: &http, base, token };
            let user = client.check()?;
            memos::save_config(&config)?;
            if check { return Ok(format!("{}：{user}", tr("连接成功", "Connected"))) }
            let report = memos::sync(&client, &config.target, &blocked)?;
            let mut message = format!("{} {} · {} {} · {} {} · {} {}", tr("新增", "Added"), report.added, tr("更新", "Updated"), report.updated, tr("跳过", "Skipped"), report.skipped, tr("失败", "Failed"), report.errors.len());
            if report.skipped > 0 { message.push_str(tr("。已打开、修改或删除的本地笔记已跳过。", ". Open, edited or deleted local notes were skipped.")); }
            if let Some(e) = report.errors.first() { message.push_str(&format!("\n{e}")); }
            Ok(message)
        })() });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |p, cx| { p.busy = false; p.message = result.unwrap_or_else(|e| e.to_string()); crate::disk_watch::look_again(); cx.notify(); });
        }).detach();
    }
}

impl Render for Panel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let g = geo();
        let mut targets = div().flex().flex_wrap().gap(px(8.));
        for (i, (name, path)) in self.folders.iter().enumerate() {
            let path = path.clone();
            targets = targets.child(Button::outline(("memos-target", i)).label(name.clone()).selected(self.config.target == path).disabled(self.busy)
                .on_click(cx.listener(move |p, _, _, cx| { p.config.target = path.clone(); cx.notify(); })));
        }
        Card::new("memos-sync").child(Item::new("Memos").description(Some(tr("手动下载远端新增和更新的笔记；保留本地修改，不同步删除。同步时请关闭目标笔记。", "Manually download new and updated memos. Local edits and deletions are preserved. Close destination notes before syncing."))))
            .child(div().px(px(g.item_px)).pb(px(g.item_py)).flex().flex_col().gap(px(12.))
                .child(Field::new("memos-address").child(self.base.clone()))
                .child(div().flex().flex_wrap().gap(px(8.))
                    .child(Button::outline("memos-token").label(tr("从剪贴板设置令牌并连接", "Set token from clipboard and connect")).disabled(self.busy).on_click(cx.listener(|p, _, _, cx| {
                        let t = cx.read_from_clipboard().and_then(|c| c.text()).filter(|s| !s.trim().is_empty());
                        if let Some(t) = t { p.run(true, Some(t), cx); } else { p.message = tr("剪贴板中没有访问令牌", "No access token in the clipboard").into(); cx.notify(); }
                    })))
                    .child(Button::outline("memos-check").label(tr("测试连接", "Test connection")).disabled(self.busy).on_click(cx.listener(|p, _, _, cx| p.run(true, None, cx)))))
                .child(div().text_color(color::muted_foreground()).child(tr("目标文件夹", "Destination folder")))
                .child(targets)
                .child(Button::primary("memos-download").label(if self.busy { tr("同步中…", "Syncing…") } else { tr("立即同步 Memos", "Sync Memos now") }).disabled(self.busy).on_click(cx.listener(|p, _, _, cx| p.run(false, None, cx))))
                .child(div().text_color(color::muted_foreground()).child(self.message.clone())))
    }
}
