//! Desktop Settings › Sync: manual Memos download, with work off the UI thread.
use gpui::*;
use anyhow::Context as _;
use crate::design::{Button, Card, Field, Item, color, geo};
use crate::input::TextField;
use crate::l10n::tr;
use fdl_core::memos::{self, Client, Config, Scope};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub(crate) fn target_folders(name: &str, root: &Path, rows: &[fdl_core::store::Entry]) -> Vec<(String, PathBuf, PathBuf)> {
    let mut list = vec![(name.to_string(), root.to_path_buf(), root.to_path_buf())];
    let mut children: Vec<_> = rows.iter()
        .filter(|e| e.meta.folder.is_some() && e.meta.parent.is_none() && !e.meta.rel.is_empty() && !e.meta.rel.contains('/'))
        .map(|e| (format!("{name} / {}", e.meta.rel), root.join(&e.meta.rel), root.to_path_buf())).collect();
    children.sort_by(|a, b| a.0.cmp(&b.0));
    list.extend(children);
    list
}

pub struct Panel {
    base: Entity<TextField>,
    config: Config,
    pub folders: Vec<(String, PathBuf, PathBuf)>,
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
        Self { base, config: Config { base: String::new(), target: target.clone(), scope: Scope::Mine }, folders: vec![("Memos".into(), target.clone(), target.clone()), ("Memos / Inbox".into(), target.join("Inbox"), target)], blocked: HashSet::new(), busy: false, message: String::new(), sample: true }
    }

    fn select_target(&mut self, target: &std::path::Path, cx: &mut Context<Self>) {
        if self.busy || !self.folders.iter().any(|f| f.1 == target) { return }
        let config = Config { base: self.base.read(cx).text.clone(), target: target.to_path_buf(), scope: self.config.scope };
        match if self.sample { Ok(()) } else { memos::save_config(&config) } {
            Ok(()) => { self.config = config; self.message.clear(); }
            Err(e) => self.message = format!("{}：{e}", tr("保存目标文件夹失败", "Could not save destination folder")),
        }
        cx.notify();
    }

    fn select_scope(&mut self, scope: Scope, cx: &mut Context<Self>) {
        if self.busy || self.config.scope == scope { return }
        let config = Config { base: self.base.read(cx).text.clone(), target: self.config.target.clone(), scope };
        match if self.sample { Ok(()) } else { memos::save_config(&config) } {
            Ok(()) => { self.config = config; self.message.clear(); }
            Err(e) => self.message = format!("{}：{e}", tr("保存同步范围失败", "Could not save sync scope")),
        }
        cx.notify();
    }

    fn blocked_pages(&self, window: &Window, cx: &App) -> HashSet<String> {
        let mut blocked = self.blocked.clone();
        // The current window is on GPUI's stack during a button callback.
        let current = window.root::<crate::app::Workspace>().flatten();
        let others = cx.windows().into_iter().filter(|h| h.window_id() != window.window_handle().window_id())
            .filter_map(|h| h.downcast::<crate::app::Workspace>()?.entity(cx).ok());
        for entity in current.into_iter().chain(others) {
            let w = entity.read(cx);
            blocked.extend(w.current.iter().cloned());
            blocked.extend(w.tabs.parked_pages());
        }
        blocked
    }

    fn run(&mut self, check: bool, pasted: Option<String>, window: &Window, cx: &mut Context<Self>) {
        if self.busy { return }
        if self.sample { self.message = tr("组件预览：不会连接或写入文件", "Component preview: no connection or files written").into(); cx.notify(); return }
        let base = match memos::base_url(&self.base.read(cx).text) { Ok(b) => b, Err(e) => { self.message = e.to_string(); cx.notify(); return } };
        if !check && !self.folders.iter().any(|f| f.1 == self.config.target) {
            self.message = tr("请先选择目标文件夹", "Choose a destination folder first").into(); cx.notify(); return
        }
        self.config.base = base.clone();
        let config = self.config.clone();
        let library = self.folders.iter().find(|f| f.1 == config.target).map(|f| f.2.clone());
        let blocked = self.blocked_pages(window, cx);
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
            let report = memos::sync(&client, &library.context("请选择目标文件夹 / Choose a destination folder")?, &config.target, config.scope, &blocked)?;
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
        for (i, (name, path, _)) in self.folders.iter().enumerate() {
            let path = path.clone();
            targets = targets.child(Button::outline(("memos-target", i)).label(name.clone()).selected(self.config.target == path).disabled(self.busy)
                .on_click(cx.listener(move |p, _, _, cx| p.select_target(&path, cx))));
        }
        Card::new("memos-sync").child(Item::new("Memos").description(Some(tr("手动下载远端新增和更新的笔记；保留本地修改，不同步删除。同步时请关闭目标笔记。", "Manually download new and updated memos. Local edits and deletions are preserved. Close destination notes before syncing."))))
            .child(div().px(px(g.item_px)).pb(px(g.item_py)).flex().flex_col().gap(px(12.))
                .child(Field::new("memos-address").child(self.base.clone()))
                .child(div().flex().flex_wrap().gap(px(8.))
                    .child(Button::outline("memos-token").label(tr("从剪贴板设置令牌并连接", "Set token from clipboard and connect")).disabled(self.busy).on_click(cx.listener(|p, _, window, cx| {
                        let t = cx.read_from_clipboard().and_then(|c| c.text()).filter(|s| !s.trim().is_empty());
                        if let Some(t) = t { p.run(true, Some(t), window, cx); } else { p.message = tr("剪贴板中没有访问令牌", "No access token in the clipboard").into(); cx.notify(); }
                    })))
                    .child(Button::outline("memos-check").label(tr("测试连接", "Test connection")).disabled(self.busy).on_click(cx.listener(|p, _, window, cx| p.run(true, None, window, cx)))))
                .child(div().text_color(color::muted_foreground()).child(tr("同步范围", "Sync scope")))
                .child(div().flex().flex_wrap().gap(px(8.))
                    .child(Button::outline("memos-scope-mine").label(tr("仅我的笔记", "My memos only")).selected(self.config.scope == Scope::Mine).disabled(self.busy)
                        .on_click(cx.listener(|p, _, _, cx| p.select_scope(Scope::Mine, cx))))
                    .child(Button::outline("memos-scope-visible").label(tr("可见的全部笔记", "All visible memos")).selected(self.config.scope == Scope::Visible).disabled(self.busy)
                        .on_click(cx.listener(|p, _, _, cx| p.select_scope(Scope::Visible, cx)))))
                .child(div().text_color(color::muted_foreground()).child(tr("目标文件夹", "Destination folder")))
                .child(targets)
                .child(Button::primary("memos-download").label(if self.busy { tr("同步中…", "Syncing…") } else { tr("立即同步 Memos", "Sync Memos now") }).disabled(self.busy).on_click(cx.listener(|p, _, window, cx| p.run(false, None, window, cx))))
                .child(div().text_color(color::muted_foreground()).child(self.message.clone())))
    }
}

#[cfg(feature = "devtools")]
pub(crate) async fn check_windows(cx: &mut AsyncApp) {
    let mut windows = vec![];
    for _ in 0..2 {
        windows.push(cx.open_window(WindowOptions { focus: false, ..Default::default() }, |window, cx| {
            cx.new(|cx| crate::app::Workspace::new_document_window(None, None, window, cx))
        }).await.unwrap());
    }
    cx.update(|cx| check_open_windows(windows, cx));
}

#[cfg(feature = "devtools")]
fn check_open_windows(windows: Vec<WindowHandle<crate::app::Workspace>>, cx: &mut App) {
    for (i, handle) in windows.iter().enumerate() {
        handle.update(cx, |ws, _, _| ws.current = Some(format!("memos-window-{i}"))).unwrap();
    }
    cx.update_window(windows[0].into(), |root, window, cx| {
        let panel = root.downcast::<crate::app::Workspace>().unwrap().read(cx).memos.clone();
        panel.update(cx, |p, cx| {
            p.blocked.insert("parked-page".into());
            let blocked = p.blocked_pages(window, cx);
            for id in ["memos-window-0", "memos-window-1", "parked-page"] { assert!(blocked.contains(id), "missing {id}"); }
        });
    }).unwrap();
    let panel = cx.new(Panel::new);
    let target = fdl_core::app_dirs::local_data_dir().join("selection-test");
    panel.update(cx, |p, cx| {
        p.folders = vec![("Inbox / Memos".into(), target.clone(), target.clone())];
        p.select_target(&target, cx);
        assert_eq!(memos::load_config().unwrap().target, target);
        assert!(p.message.is_empty());
    });
    let restored = cx.new(Panel::new);
    assert_eq!(restored.read(cx).config.target, target);
    let config = fdl_core::app_dirs::local_data_dir().join("memos/config.json");
    std::fs::rename(&config, config.with_extension("saved")).unwrap();
    std::fs::create_dir(&config).unwrap();
    restored.update(cx, |p, cx| {
        let next = target.join("other");
        p.folders.push(("Other".into(), next.clone(), target.clone()));
        p.select_target(&next, cx);
        assert_eq!(p.config.target, target);
        assert!(!p.message.is_empty());
    });
    for handle in windows { handle.update(cx, |ws, window, _| { ws.current = None; window.remove_window(); }).unwrap(); }
    eprintln!("memos-windows: PASS; borrowed windows, protected pages, immediate save, reload and save failure");
}

#[cfg(test)]
mod tests {
    use super::target_folders;
    use fdl_core::store::{Entry, Meta, Store};

    #[test]
    fn target_folders_lists_only_root_and_first_level_subfolders() {
        let root = std::env::temp_dir().join(format!("quiet-memos-targets-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let mut store = Store::open_for_tools(root.clone()).unwrap();
        let _beta = store.create_folder("Beta", None).unwrap();
        let alpha = store.create_folder("Alpha", None).unwrap();
        let nested = store.create_folder("Nested", Some(&alpha)).unwrap();
        let _deep = store.create_folder("Deep", Some(&nested)).unwrap();
        let doc = fdl_core::markdown::parse_file("body", "Note", None);
        store.create_markdown_in(&doc, "", None).unwrap();
        store.create_markdown_in(&doc, "", Some(&alpha)).unwrap();
        let rows = store.list();
        let got = target_folders("Notes", &root, &rows);
        assert_eq!(got, vec![
            ("Notes".into(), root.clone(), root.clone()),
            ("Notes / Alpha".into(), root.join("Alpha"), root.clone()),
            ("Notes / Beta".into(), root.join("Beta"), root.clone()),
        ]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn target_folders_filters_edge_cases() {
        let root = std::path::Path::new("/tmp/notes");
        assert_eq!(target_folders("Notes", root, &[]), vec![("Notes".into(), root.to_path_buf(), root.to_path_buf())]);
        let row = |id: &str, folder: Option<&str>, parent: Option<&str>, rel: &str| Entry {
            id: id.into(),
            meta: Meta { folder: folder.map(str::to_string), parent: parent.map(str::to_string), rel: rel.into(), ..Default::default() },
            title: id.into(), icon: None, body: "".into(), props: None, reminders: vec![], links: vec![], aliases: vec![], tags: vec![], note: None, top: String::new(),
        };
        let rows = vec![
            row("empty", Some(""), None, ""),
            row("slash", Some("Sub"), None, "Alpha/Sub"),
            row("child", Some("Sub"), Some("alpha"), "Sub"),
            row("note", None, None, "Note.md"),
            row("ok", Some("Inbox"), None, "Inbox"),
        ];
        assert_eq!(target_folders("Notes", root, &rows), vec![
            ("Notes".into(), root.to_path_buf(), root.to_path_buf()),
            ("Notes / Inbox".into(), root.join("Inbox"), root.to_path_buf()),
        ]);
    }
}
