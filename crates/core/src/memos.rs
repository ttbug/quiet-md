//! Manual, read-only Memos import. Remote records are mapped to Store ids, not filenames.
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use crate::remote::{Http, Request, blob_sha};
use crate::store::Store;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope { #[default] Mine, Visible }

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Config { pub base: String, pub target: PathBuf, #[serde(default)] pub scope: Scope }

pub fn load_config() -> Result<Config> {
    read_or_default(&crate::app_dirs::local_data_dir().join("memos/config.json"))
}

pub fn save_config(c: &Config) -> Result<()> {
    save_json(&crate::app_dirs::local_data_dir().join("memos/config.json"), c)
}

pub fn base_url(s: &str) -> Result<String> {
    let s = s.trim().trim_end_matches('/');
    let host = s.strip_prefix("https://").context("Memos 地址须使用 https://")?;
    ensure!(!host.is_empty() && !host.contains(['?', '#', '@', '\\']) && !host.chars().any(char::is_whitespace), "Memos 地址无效");
    Ok(s.to_string())
}

fn credential(base: &str) -> Result<keyring::Entry> {
    Ok(keyring::Entry::new("md.quiet.memos", &blob_sha(base_url(base)?.as_bytes()))?)
}

pub fn set_token(base: &str, token: &str) -> Result<()> {
    ensure!(!token.trim().is_empty() && !token.trim().chars().any(char::is_whitespace), "访问令牌无效");
    credential(base)?.set_password(token.trim()).map_err(|_| anyhow::anyhow!("无法将 Memos 令牌存入系统凭据库"))
}

pub fn token(base: &str) -> Result<String> {
    credential(base)?.get_password().map_err(|_| anyhow::anyhow!("请先设置 Memos 访问令牌"))
}

pub struct Client<'a> { pub http: &'a dyn Http, pub base: String, pub token: String }

fn error_detail(body: &[u8]) -> Option<String> {
    let raw = serde_json::from_slice::<serde_json::Value>(body).ok()
        .and_then(|v| v["message"].as_str().map(str::to_string))
        .or_else(|| std::str::from_utf8(body).ok().filter(|s| !s.trim_start().starts_with('<')).map(str::to_string))?;
    let line = raw.lines().map(str::trim).find(|s| !s.is_empty())?;
    Some(line.chars().take(200).collect())
}

fn is_undeclared_parent(body: &[u8]) -> bool {
    error_detail(body).is_some_and(|d| d.contains("undeclared reference to 'parent'"))
}

fn check_response(r: crate::remote::Response) -> Result<Vec<u8>> {
    match r.status {
        200 => Ok(r.body),
        401 | 403 => bail!("Memos 令牌无效或权限不足"),
        404 => bail!("Memos 接口或附件不存在，请确认实例支持当前 /api 协议"),
        s => match error_detail(&r.body) {
            Some(d) => bail!("Memos 请求失败（HTTP {s}）：{d}"),
            None => bail!("Memos 请求失败（HTTP {s}）"),
        },
    }
}

impl Client<'_> {
    fn request(&self, url: String, authenticated: bool) -> Result<crate::remote::Response> {
        let headers = if authenticated { vec![("Authorization".into(), format!("Bearer {}", self.token))] } else { vec![] };
        self.http.send(Request { method: "GET".into(), url, headers, body: None }).map_err(|_| anyhow::anyhow!("无法连接 Memos 或附件服务器"))
    }

    fn get(&self, url: String, authenticated: bool) -> Result<Vec<u8>> {
        check_response(self.request(url, authenticated)?)
    }

    pub fn check(&self) -> Result<String> {
        let v: serde_json::Value = serde_json::from_slice(&self.get(format!("{}/api/auth/me", self.base), true)?).context("Memos 认证响应不是 JSON")?;
        let user = v["user"]["name"].as_str().context("Memos 未返回当前账号")?;
        ensure!(user.starts_with("users/") && user.len() > 6 && user[6..].chars().all(|c| c.is_ascii_alphanumeric() || c == '-'), "Memos 账号标识无效");
        Ok(user.to_string())
    }

    fn list_url(&self, user: &str, scope: Scope, since: u64, state: &str, page: &str, filter_parent: bool) -> String {
        let mut terms = Vec::new();
        if scope == Scope::Mine { terms.push(format!("creator == {user:?}")); }
        if filter_parent { terms.push("parent == null".into()); }
        if since > 0 { terms.push(format!("updated_ts >= timestamp({})", since.saturating_sub(1))); }
        let mut url = format!("{}/api/memos?pageSize=100&orderBy=update_time%20asc&state={state}", self.base);
        if !terms.is_empty() { url.push_str(&format!("&filter={}", encode(&terms.join(" && ")))); }
        if !page.is_empty() { url.push_str(&format!("&pageToken={}", encode(page))); }
        url
    }

    fn list(&self, user: &str, scope: Scope, since: u64, state: &str, page: &str, filter_parent: &mut bool) -> Result<Page> {
        let mut r = self.request(self.list_url(user, scope, since, state, page, *filter_parent), true)?;
        if r.status == 400 && *filter_parent && is_undeclared_parent(&r.body) {
            *filter_parent = false;
            r = self.request(self.list_url(user, scope, since, state, page, false), true)?;
        }
        serde_json::from_slice(&check_response(r)?).context("Memos 列表响应格式不兼容")
    }
}

fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page { #[serde(default)] memos: Vec<Memo>, #[serde(default)] next_page_token: String }

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Memo {
    name: String, creator: String,
    #[serde(default)] content: String,
    create_time: String, update_time: String,
    #[serde(default)] attachments: Vec<Attachment>,
    #[serde(default)] parent: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Attachment {
    name: String, filename: String,
    #[serde(default)] r#type: String,
    #[serde(default)] external_link: String,
}

#[derive(Default, Serialize, Deserialize)]
struct State { #[serde(default)] since: u64, #[serde(default)] records: BTreeMap<String, Record> }
#[derive(Serialize, Deserialize)]
struct Record { id: String, remote: String, local: String }

#[derive(Default, Debug)]
pub struct Report { pub added: usize, pub updated: usize, pub skipped: usize, pub unchanged: usize, pub errors: Vec<String> }

fn read_or_default<T: serde::de::DeserializeOwned + Default>(p: &Path) -> Result<T> {
    match std::fs::read(p) {
        Ok(b) => serde_json::from_slice(&b).context("Memos 本地状态损坏，已停止同步"),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(e.into()),
    }
}

fn save_json(p: &Path, v: &impl Serialize) -> Result<()> {
    std::fs::create_dir_all(p.parent().context("没有状态目录")?)?;
    crate::disk::write_atomic(p, &serde_json::to_vec_pretty(v)?)
}

/// `blocked` contains documents with open, unsaved editor buffers.
pub fn sync(client: &Client<'_>, library: &Path, target: &Path, scope: Scope, blocked: &HashSet<String>) -> Result<Report> {
    let started = crate::time::now();
    let user = client.check()?;
    let target = target.canonicalize().context("目标文件夹不存在")?;
    let library = library.canonicalize().context("笔记库不存在")?;
    ensure!(target.starts_with(&library), "目标文件夹不在笔记库内");
    let raw_key = match scope {
        Scope::Mine => format!("{}\n{user}\n{}", client.base, target.display()),
        Scope::Visible => format!("{}\n{user}\n{}\nvisible", client.base, target.display()),
    };
    let key = blob_sha(raw_key.as_bytes());
    let dir = crate::app_dirs::local_data_dir().join("memos").join(key);
    std::fs::create_dir_all(&dir)?;
    let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join("lock"))?;
    lock.try_lock().context("这个 Memos 目标正在同步，请稍后重试")?;
    let path = dir.join("state.json");
    let mut state: State = read_or_default(&path)?;
    let mut store = Store::open_for_tools(library.clone())?;
    let rows = store.list();
    let parent = if target == library { None } else {
        Some(rows.iter().find(|e| e.meta.folder.is_some() && store.folder_dir(Some(&e.id)).and_then(|p| p.canonicalize().ok()).is_some_and(|p| p == target))
            .context("目标子文件夹不在笔记库索引中")?.id.clone())
    };
    let mut report = Report::default();
    let mut newest = state.since;
    let mut filter_parent = true;
    for status in ["NORMAL", "ARCHIVED"] {
        let mut page = String::new();
        let mut seen = HashSet::new();
        loop {
            let result = client.list(&user, scope, state.since, status, &page, &mut filter_parent)?;
            for memo in result.memos {
                ensure!(memo.parent.is_empty(), "Memos 返回了评论而非顶层笔记，已停止同步");
                if scope == Scope::Mine { ensure!(memo.creator == user, "Memos 返回了不属于当前账号的笔记，已停止同步"); }
                let stamp = crate::time::parse_date(&memo.update_time).context("Memos 更新时间无效")?;
                newest = newest.max(stamp.min(started));
                match apply(client, &mut store, &memo, &mut state, blocked, parent.as_deref()) {
                    Ok(Change::Added) => report.added += 1,
                    Ok(Change::Updated) => report.updated += 1,
                    Ok(Change::Skipped) => report.skipped += 1,
                    Ok(Change::Unchanged) => report.unchanged += 1,
                    Err(e) => report.errors.push(format!("{}：{e}", memo.name)),
                }
                save_json(&path, &state)?;
            }
            page = result.next_page_token;
            if page.is_empty() { break }
            ensure!(seen.insert(page.clone()), "Memos 返回重复分页标记，已停止同步");
        }
    }
    if report.errors.is_empty() && report.skipped == 0 { state.since = newest; save_json(&path, &state)? }
    Ok(report)
}

enum Change { Added, Updated, Skipped, Unchanged }

fn apply(client: &Client<'_>, store: &mut Store, memo: &Memo, state: &mut State, blocked: &HashSet<String>, parent: Option<&str>) -> Result<Change> {
    ensure!(memo.name.starts_with("memos/") && memo.name.len() > 6, "Memo 标识无效");
    let fingerprint = blob_sha(&serde_json::to_vec(memo)?);
    if let Some(r) = state.records.get(&memo.name) {
        if r.remote == fingerprint { return Ok(Change::Unchanged) }
        if blocked.contains(&r.id) { return Ok(Change::Skipped) }
        if store.file_path(&r.id).and_then(|p| std::fs::read(p).ok()).is_none_or(|b| blob_sha(&b) != r.local) { return Ok(Change::Skipped) }
    }
    let source = format!("{}/{}", client.base, memo.name);
    if !state.records.contains_key(&memo.name) {
        // A crash between the note write and state write must not create a second note.
        let marker = format!("memos_source: {}", serde_json::to_string(&source)?);
        let dir = store.folder_dir(parent).context("目标文件夹不存在")?;
        if store.paths().keys().any(|id| store.file_path(id).filter(|p| p.parent() == Some(dir.as_path())).and_then(|p| std::fs::read_to_string(p).ok()).is_some_and(|s| crate::markdown::front_matter(&s).0.lines().any(|l| l == marker))) {
            return Ok(Change::Skipped)
        }
    }
    let mut body = memo.content.clone();
    for a in &memo.attachments {
        ensure!(a.name.starts_with("attachments/") && !a.name.contains(".."), "附件标识无效");
        let remote = if a.external_link.is_empty() { format!("{}/file/{}/{}", client.base, a.name, encode(&a.filename)) } else { a.external_link.clone() };
        ensure!(remote.starts_with("https://"), "附件地址须使用 HTTPS");
        let bytes = client.get(remote.clone(), remote.starts_with(&format!("{}/", client.base)))?;
        let ext = Path::new(&a.filename).extension().and_then(|s| s.to_str()).filter(|s| s.len() <= 16 && s.chars().all(|c| c.is_ascii_alphanumeric())).unwrap_or("bin");
        let name = format!("memos-{}.{ext}", blob_sha(&bytes));
        let assets = crate::library_paths::assets_in(store.top_dir());
        std::fs::create_dir_all(&assets)?;
        let file = assets.join(name);
        if !file.exists() { crate::disk::write_atomic(&file, &bytes)? }
        let local = file.to_string_lossy().to_string();
        let href = local.replace('%', "%25").replace(' ', "%20").replace('(', "%28").replace(')', "%29").replace('#', "%23");
        let relative = format!("/file/{}/{}", a.name, encode(&a.filename));
        if body.contains(&remote) || body.contains(&relative) { body = body.replace(&remote, &href).replace(&relative, &href); }
        else { body.push_str(&format!("\n\n{}[{}](<{}>)", if a.r#type.starts_with("image/") { "!" } else { "" }, a.filename.replace(['[', ']'], ""), local)); }
    }
    let title: String = memo.content.lines().find(|s| !s.trim().is_empty()).unwrap_or(&memo.name).trim_start_matches('#').trim().chars().take(80).collect();
    let front = format!("---\ncreated: {}\nupdated: {}\nmemos_source: {}\n---\n", serde_json::to_string(&memo.create_time)?, serde_json::to_string(&memo.update_time)?, serde_json::to_string(&format!("{}/{}", client.base, memo.name))?);
    let mut doc = crate::markdown::parse_file(&format!("{front}{body}"), &title, None);
    let mut downloads = BTreeMap::new();
    for src in doc.asset_sources() {
        let remote = if src.starts_with("/file/") { format!("{}{src}", client.base) } else if src.starts_with("https://") { src.clone() } else { continue };
        let bytes = client.get(remote.clone(), remote.starts_with(&format!("{}/", client.base)))?;
        let ext = Path::new(src.split('?').next().unwrap_or(&src)).extension().and_then(|s| s.to_str()).filter(|s| s.len() <= 16 && s.chars().all(|c| c.is_ascii_alphanumeric())).unwrap_or("bin");
        let assets = crate::library_paths::assets_in(store.top_dir());
        std::fs::create_dir_all(&assets)?;
        let file = assets.join(format!("memos-{}.{ext}", blob_sha(&bytes)));
        if !file.exists() { crate::disk::write_atomic(&file, &bytes)? }
        downloads.insert(src, file.to_string_lossy().to_string());
    }
    doc.map_sources(|s| downloads.get(s).cloned());
    crate::markdown::resolve_images(&mut doc.blocks, store.top_dir());
    let result = store.batch(|store| -> Result<_> {
        // Check under the same library lock as the write; a concurrent CLI save cannot race this.
        store.list();
        let (id, change) = if let Some(r) = state.records.get(&memo.name) {
            let Some(file) = store.file_path(&r.id) else { return Ok(None) };
            if std::fs::read(&file).ok().is_none_or(|b| blob_sha(&b) != r.local) { return Ok(None) }
            // Keep local title and location when updating a mapped note.
            doc.title = store.load(&r.id)?.title;
            store.save(&r.id, &doc)?;
            (r.id.clone(), Change::Updated)
        } else {
            (store.create_markdown_in(&doc, &front, parent)?, Change::Added)
        };
        let file = store.file_path(&id).context("找不到已写入的 Memo")?;
        let local = blob_sha(&std::fs::read(file)?);
        Ok(Some((Record { id, remote: fingerprint, local }, change)))
    })??;
    if let Some((record, change)) = result { state.records.insert(memo.name.clone(), record); Ok(change) } else { Ok(Change::Skipped) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote::{Response, Result as HttpResult};
    use std::cell::RefCell;
    use serde_json::json;

    struct Fake { replies: RefCell<Vec<Response>>, requests: RefCell<Vec<Request>> }
    impl Fake {
        fn new(values: Vec<serde_json::Value>) -> Self { Self { replies: RefCell::new(values.into_iter().rev().map(|v| Response { status: 200, body: serde_json::to_vec(&v).unwrap(), ..Default::default() }).collect()), requests: RefCell::default() } }
    }
    impl Http for Fake {
        fn send(&self, r: Request) -> HttpResult<Response> { self.requests.borrow_mut().push(r); Ok(self.replies.borrow_mut().pop().expect("unexpected request")) }
    }
    fn lib() -> PathBuf {
        let p = std::env::temp_dir().join(format!("quiet-memos-{}", uuid::Uuid::new_v4())).join("notes with spaces");
        std::fs::create_dir_all(&p).unwrap(); p
    }
    fn memo(content: &str) -> serde_json::Value {
        json!({"name":"memos/one", "creator":"users/1", "content":content, "createTime":"2026-01-01T00:00:00Z", "updateTime":"2026-01-02T00:00:00Z"})
    }
    fn run(p: &Path, content: &str) -> Report {
        let http = Fake::new(vec![json!({"user":{"name":"users/1"}}), json!({"memos":[memo(content)]}), json!({})]);
        sync(&Client { http: &http, base:"https://memos.test".into(), token:"test-only".into() }, p, &HashSet::new()).unwrap()
    }
    fn sync(client: &Client<'_>, target: &Path, blocked: &HashSet<String>) -> Result<Report> {
        super::sync(client, target, target, Scope::Mine, blocked)
    }
    #[test]
    fn subfolder_uses_library_index_and_independent_destination_state() {
        let root = lib();
        let mut store = Store::open_for_tools(root.clone()).unwrap();
        let parent = store.create_folder("Inbox", None).unwrap();
        let child = store.create_folder("Memos", Some(&parent)).unwrap();
        let target = store.folder_dir(Some(&child)).unwrap();
        assert_eq!(run(&root, "first").added, 1);
        for (text, expected) in [("first", (1, 0, 0)), ("first", (0, 0, 1)), ("updated", (0, 1, 0))] {
            let http = Fake::new(vec![json!({"user":{"name":"users/1"}}), json!({"memos":[memo(text)]}), json!({})]);
            let r = super::sync(&Client { http:&http, base:"https://memos.test".into(), token:"test".into() }, &root, &target, Scope::Mine, &HashSet::new()).unwrap();
            assert_eq!((r.added, r.updated, r.unchanged), expected);
        }
        let rows = store.list();
        let notes: Vec<_> = rows.iter().filter(|e| e.meta.folder.is_none()).collect();
        assert_eq!(notes.len(), 2);
        let note = notes.iter().find(|e| store.file_path(&e.id).unwrap().parent() == Some(target.as_path())).unwrap();
        assert!(std::fs::read_to_string(store.file_path(&note.id).unwrap()).unwrap().contains("updated"));
        assert!(!target.join(".quiet").exists(), "a subfolder must not become a library");
        let http = Fake::new(vec![json!({"user":{"name":"users/1"}})]);
        assert!(super::sync(&Client { http:&http, base:"https://memos.test".into(), token:"test".into() }, &root, &lib(), Scope::Mine, &HashSet::new()).is_err());
    }
    #[test]
    fn incremental_update_deduplicates_and_preserves_local_edits() {
        let p = lib();
        assert_eq!(run(&p, "first #tag").added, 1);
        assert_eq!(run(&p, "first #tag").unchanged, 1);
        assert_eq!(run(&p, "second #tag").updated, 1);
        let mut s = Store::open_for_tools(p.clone()).unwrap();
        let rows = s.list();
        assert_eq!(rows.len(), 1);
        let file = s.file_path(&rows[0].id).unwrap();
        let mut text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("second #tag") && text.contains("2026-01-01"));
        text.push_str("\nlocal edit\n");
        std::fs::write(&file, &text).unwrap();
        assert_eq!(run(&p, "remote third").skipped, 1);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
        assert_eq!(run(&p, "remote third").skipped, 1, "skipped records must be retried");
    }
    #[test]
    fn pagination_filters_account_and_overlaps_watermark() {
        let p = lib(); run(&p, "first");
        let http = Fake::new(vec![json!({"user":{"name":"users/1"}}), json!({"memos":[], "nextPageToken":"a+b/="}), json!({"memos":[memo("second")]}), json!({})]);
        let r = sync(&Client { http:&http, base:"https://memos.test".into(), token:"test-only".into() }, &p, &HashSet::new()).unwrap();
        assert_eq!(r.updated, 1);
        let requests = http.requests.borrow();
        assert!(requests[1].url.contains("creator%20%3D%3D%20%22users%2F1%22"));
        assert!(requests[1].url.contains(&encode("updated_ts >= timestamp(1767311999)")));
        assert!(requests[2].url.ends_with(&format!("pageToken={}", encode("a+b/="))));
        assert!(requests.iter().all(|r| r.method == "GET"));
    }
    #[test]
    fn failed_attachment_retries_without_creating_partial_note() {
        let p = lib();
        let mut m = memo("picture");
        m["attachments"] = json!([{"name":"attachments/a", "filename":"photo.png", "type":"image/png"}]);
        let http = Fake::new(vec![json!({"user":{"name":"users/1"}}), json!({"memos":[m]}), json!(null), json!({})]);
        http.replies.borrow_mut()[1].status = 503;
        let r = sync(&Client { http:&http, base:"https://memos.test".into(), token:"test-only".into() }, &p, &HashSet::new()).unwrap();
        assert_eq!(r.errors.len(), 1);
        assert!(Store::open_for_tools(p.clone()).unwrap().list().is_empty());
        assert_eq!(run(&p, "retry").added, 1);
    }
    #[test]
    fn attachment_is_local_and_external_host_never_gets_token() {
        let p = lib();
        let mut m = memo("![image](https://cdn.test/photo.png)");
        m["attachments"] = json!([{"name":"attachments/a", "filename":"photo.png", "type":"image/png", "externalLink":"https://cdn.test/photo.png"}]);
        let http = Fake::new(vec![json!({"user":{"name":"users/1"}}), json!({"memos":[m]}), json!("image bytes"), json!({})]);
        assert_eq!(sync(&Client { http:&http, base:"https://memos.test".into(), token:"test-only".into() }, &p, &HashSet::new()).unwrap().added, 1);
        let requests = http.requests.borrow();
        assert!(requests[2].headers.is_empty());
        let mut s = Store::open_for_tools(p).unwrap();
        let rows = s.list();
        let text = std::fs::read_to_string(s.file_path(&rows[0].id).unwrap()).unwrap();
        assert!(!text.contains("https://cdn.test"));
        assert!(text.contains("memos-"));
        let doc = s.load(&rows[0].id).unwrap();
        assert!(!doc.asset_sources().is_empty());
        assert!(doc.asset_sources().iter().all(|src| Path::new(src).is_file()), "image paths with spaces must resolve");
    }
    #[test]
    fn open_note_is_not_updated_and_lost_state_does_not_duplicate() {
        let p = lib(); run(&p, "first");
        let mut s = Store::open_for_tools(p.clone()).unwrap();
        let rows = s.list();
        let http = Fake::new(vec![json!({"user":{"name":"users/1"}}), json!({"memos":[memo("second")]}), json!({})]);
        assert_eq!(sync(&Client { http:&http, base:"https://memos.test".into(), token:"test-only".into() }, &p, &HashSet::from([rows[0].id.clone()])).unwrap().skipped, 1);
        let client = Client { http:&http, base:"https://memos.test".into(), token:"test-only".into() };
        assert!(matches!(apply(&client, &mut s, &serde_json::from_value(memo("second")).unwrap(), &mut State::default(), &HashSet::new(), None).unwrap(), Change::Skipped));
        assert_eq!(s.list().len(), 1);
    }
    #[test]
    fn invalid_auth_and_pagination_fail_closed() {
        assert!(base_url("https://user@memos.test").is_err());
        assert!(base_url("http://memos.test").is_err());
        let http = Fake::new(vec![json!({"user":{"name":"users/"}})]);
        assert!(Client { http:&http, base:"https://memos.test".into(), token:"test-only".into() }.check().is_err());
        let http = Fake::new(vec![json!({"user":{"name":"users/1"}}), json!({"nextPageToken":"same"}), json!({"nextPageToken":"same"})]);
        assert!(sync(&Client { http:&http, base:"https://memos.test".into(), token:"test-only".into() }, &lib(), &HashSet::new()).is_err());
    }
    #[test]
    fn inline_image_download_and_missing_remote_note_preserve_local_file() {
        let p = lib();
        let http = Fake::new(vec![json!({"user":{"name":"users/1"}}), json!({"memos":[memo("![photo](/file/attachments/a/photo.png)")]}), json!("image bytes"), json!({})]);
        assert_eq!(sync(&Client { http:&http, base:"https://memos.test".into(), token:"test-only".into() }, &p, &HashSet::new()).unwrap().added, 1);
        let http = Fake::new(vec![json!({"user":{"name":"users/1"}}), json!({}), json!({})]);
        let r = sync(&Client { http:&http, base:"https://memos.test".into(), token:"test-only".into() }, &p, &HashSet::new()).unwrap();
        assert_eq!(r.added + r.updated, 0);
        let mut s = Store::open_for_tools(p).unwrap();
        let rows = s.list();
        assert_eq!(rows.len(), 1);
        assert!(std::fs::read_to_string(s.file_path(&rows[0].id).unwrap()).unwrap().contains("memos-"));
    }
    #[test]
    fn accounts_are_isolated_and_foreign_records_are_rejected() {
        let p = lib(); run(&p, "first");
        let http = Fake::new(vec![json!({"user":{"name":"users/2"}}), json!({"memos":[memo("foreign")]} )]);
        assert!(sync(&Client { http:&http, base:"https://memos.test".into(), token:"test-only".into() }, &p, &HashSet::new()).is_err());
        let mut m = memo("other account"); m["creator"] = json!("users/2");
        let http = Fake::new(vec![json!({"user":{"name":"users/2"}}), json!({"memos":[m]}), json!({})]);
        // Memos ids are instance-global; an inconsistent server reusing one is not imported over an existing source.
        assert_eq!(sync(&Client { http:&http, base:"https://memos.test".into(), token:"test-only".into() }, &p, &HashSet::new()).unwrap().skipped, 1);
    }
    #[test]
    fn falls_back_when_server_does_not_support_parent_filter() {
        let p = lib();
        let err = json!({"code":3, "message":"invalid filter: failed to compile filter: ERROR: <input>:1:24: undeclared reference to 'parent'\n | creator == \"users/1\" && parent == null\n | ^"});
        let http = Fake::new(vec![json!({"user":{"name":"users/1"}}), err, json!({"memos":[memo("from 26.11.1")]}), json!({})]);
        http.replies.borrow_mut()[2].status = 400;
        let r = sync(&Client { http:&http, base:"https://memos.test".into(), token:"test-only".into() }, &p, &HashSet::new()).unwrap();
        assert_eq!(r.added, 1);
        let requests = http.requests.borrow();
        assert_eq!(requests.len(), 4);
        assert!(requests[1].url.contains("parent"));
        assert!(!requests[2].url.contains("parent"));
        assert!(!requests[3].url.contains("parent"));
    }
    #[test]
    fn http_error_includes_server_message_and_skips_html() {
        let http = Fake::new(vec![json!({"user":{"name":"users/1"}}), json!({"code":3, "message":"invalid order_by: bad field"})]);
        http.replies.borrow_mut()[0].status = 400;
        let err = sync(&Client { http:&http, base:"https://memos.test".into(), token:"test-only".into() }, &lib(), &HashSet::new()).unwrap_err().to_string();
        assert!(err.contains("HTTP 400") && err.contains("invalid order_by: bad field"), "{err}");
        assert_eq!(http.requests.borrow().len(), 2);
        let html_err = check_response(Response { status: 502, body: b"<html><body>Bad Gateway</body></html>".to_vec(), ..Default::default() }).unwrap_err().to_string();
        assert_eq!(html_err, "Memos 请求失败（HTTP 502）");
    }
    #[test]
    fn visible_scope_syncs_other_creators_and_isolates_state() {
        let p = lib();
        assert_eq!(run(&p, "mine").added, 1);
        let mut other = memo("from other user");
        other["name"] = json!("memos/two");
        other["creator"] = json!("users/other");
        let err = json!({"code":3, "message":"invalid filter: failed to compile filter: ERROR: <input>:1:1: undeclared reference to 'parent'\n | parent == null\n | ^"});
        let http = Fake::new(vec![json!({"user":{"name":"users/2"}}), err, json!({"memos":[other]}), json!({})]);
        http.replies.borrow_mut()[2].status = 400;
        let r = super::sync(&Client { http:&http, base:"https://memos.test".into(), token:"test-only".into() }, &p, &p, Scope::Visible, &HashSet::new()).unwrap();
        assert_eq!(r.added, 1);
        let requests = http.requests.borrow();
        assert_eq!(requests.len(), 4);
        assert!(requests[1].url.contains("filter=") && requests[1].url.contains("parent") && !requests[1].url.contains("creator"));
        assert!(!requests[2].url.contains("filter="));
        assert!(!requests[3].url.contains("filter="));
        let mut comment = memo("comment");
        comment["parent"] = json!("memos/root");
        let http = Fake::new(vec![json!({"user":{"name":"users/2"}}), json!({"memos":[comment]})]);
        assert!(super::sync(&Client { http:&http, base:"https://memos.test".into(), token:"test-only".into() }, &p, &p, Scope::Visible, &HashSet::new()).is_err());
    }
    #[test]
    fn config_defaults_scope_to_mine_and_round_trips_visible() {
        let legacy: Config = serde_json::from_str(r#"{"base":"https://memos.test","target":"/tmp/a"}"#).unwrap();
        assert_eq!(legacy.scope, Scope::Mine);
        let visible = Config { base: "https://memos.test".into(), target: PathBuf::from("/tmp/a"), scope: Scope::Visible };
        let back: Config = serde_json::from_str(&serde_json::to_string(&visible).unwrap()).unwrap();
        assert_eq!(back.scope, Scope::Visible);
    }
}
