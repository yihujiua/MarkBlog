//! 控制面后端骨架（§5）：进程内调用构建内核（D1），`std::net` 线程池（A8 / D3）。
//!
//! 边界：产物目录不含本模块任何代码（A9）；UI 触发的构建最终落到与
//! `cargo run -- build` 完全相同的 `build()` / `BuildOptions`（A6 / §5.7），
//! 不存在私有构建捷径。
//!
//! 日志流采用**轮询**：`GET /api/builds/:id?since=<字节偏移>` 一次返回状态与新增日志行。
//! SSE 是长连接，会长期占用 `std::net` 线程池的线程，正好制造 §5.3 的"请求饥饿"
//! 判据并反噬 D3/G6。改选 SSE 的触发条件（写进注释而非排期）：单次构建持续 > 30s
//! 且需秒级日志，或并发客户端持续逼近线程池容量，且已按 D3 完成并发基准评估。

use crate::build::{build, dist_dir, BuildOptions};
use crate::config::{self, Config, CONFIG_SCHEMA};
use crate::ext::{Extensions, CONTRACT_VERSION};
use crate::serve::{percent_decode, respond};
use crate::util::json_str;
use crate::verify;
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

/// 契约版本与包版本共用唯一事实来源：编译期从 `Cargo.toml` 注入，
/// 避免 `Cargo.toml` / tag / `/api/status` 三处版本手工同步漂移（R7）。
pub const API_VERSION: &str = env!("CARGO_PKG_VERSION");
const TASK_DIR: &str = ".markblog-tasks";

/// 控制面前端资产目录（L3）。只由 `markblog api` 服务，**永不复制进产物目录**（A9）。
/// 原生 ES modules + CSS 变量，无 node/npm 构建步骤（A2 / A3 / G6）。
pub const CONTROL_DIR: &str = "control";
const ASSET_WHITELIST: &[(&str, &str)] = &[
    ("index.html", "text/html; charset=utf-8"),
    ("style.css", "text/css; charset=utf-8"),
    ("app.js", "text/javascript; charset=utf-8"),
    ("api.js", "text/javascript; charset=utf-8"),
    ("views.js", "text/javascript; charset=utf-8"),
];

/// 预览产物目录（L3 控制面的只读出口，不是 L4 上线产物）。
/// 由「预览 → preview/」构建，含草稿、base_url 指向 `/preview`；**永不写进 dist/**（R3/A9）。
pub const PREVIEW_DIR: &str = "preview";
pub const PREVIEW_PATH: &str = "/preview";
/// 预览产物的 MIME 由扩展名白名单决定；未知类型一律不直出，避免把源文件当静态资源暴露。
const PREVIEW_TYPES: &[(&str, &str)] = &[
    ("html", "text/html; charset=utf-8"),
    ("css", "text/css; charset=utf-8"),
    ("js", "text/javascript; charset=utf-8"),
    ("json", "application/json; charset=utf-8"),
    ("xml", "application/xml; charset=utf-8"),
    ("txt", "text/plain; charset=utf-8"),
    ("svg", "image/svg+xml"),
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("ico", "image/x-icon"),
    ("woff2", "font/woff2"),
    ("woff", "font/woff"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TaskState {
    Queued,
    Running,
    Succeeded,
    Failed,
    Cancelled,
}

impl TaskState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }
    pub fn terminal(self) -> bool {
        matches!(self, Self::Succeeded | Self::Failed | Self::Cancelled)
    }
}

#[derive(Clone)]
pub struct Task {
    pub id: String,
    pub state: TaskState,
    pub trigger: String,
    pub digest: Option<String>,
    pub error: Option<String>,
    pub log: PathBuf,
    pub params: BTreeMap<String, String>,
}

fn opt(v: &Option<String>) -> String {
    match v { Some(s) => json_str(s), None => "null".into() }
}

fn arr(v: &[String]) -> String {
    format!("[{}]", v.iter().map(|s| json_str(s)).collect::<Vec<_>>().join(","))
}

impl Task {
    /// 任务记录落文件系统 + JSON（A7 / §5.5），不写入产物。
    pub fn to_json(&self) -> String {
        format!(
            "{{\"id\":{},\"state\":{},\"trigger\":{},\"digest\":{},\"error\":{}}}",
            json_str(&self.id), json_str(self.state.as_str()), json_str(&self.trigger),
            opt(&self.digest), opt(&self.error)
        )
    }

    fn persist(&self) {
        let _ = fs::write(
            self.log.with_extension("json"),
            format!("{}\n", self.to_json()),
        );
    }
}

pub struct Tasks {
    pub dir: PathBuf,
    pub seq: u64,
    pub list: Vec<Task>,
}

pub struct ApiState {
    pub root: PathBuf,
    pub bind: String,
    pub tasks: Mutex<Tasks>,
    /// 构建串行化：锁只包住"构建 + 读输入"，避免两个任务互写 dist/（§5.4 / N6）
    pub build_lock: Mutex<()>,
}

impl ApiState {
    pub fn new(root: &Path, bind: &str) -> Self {
        let dir = root.join(TASK_DIR);
        let _ = fs::create_dir_all(&dir);
        Self {
            root: root.to_path_buf(),
            bind: bind.to_string(),
            tasks: Mutex::new(Tasks { dir, seq: 0, list: Vec::new() }),
            build_lock: Mutex::new(()),
        }
    }
}

#[derive(Clone, Default)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub query: BTreeMap<String, String>,
    pub headers: BTreeMap<String, String>,
    pub body: String,
}

pub struct Response {
    pub status: u16,
    pub body: String,
}

fn envelope(ok: bool, data: &str, issues: &[String], warnings: &[String]) -> String {
    format!("{{\"ok\":{},\"data\":{},\"issues\":{},\"warnings\":{}}}",
        ok, data, arr(issues), arr(warnings))
}

fn ok(data: &str) -> Response {
    Response { status: 200, body: envelope(true, data, &[], &[]) }
}

fn err(status: u16, msg: &str) -> Response {
    Response { status, body: envelope(false, "null", &[msg.to_string()], &[]) }
}

pub fn status_line(code: u16) -> &'static str {
    match code {
        200 => "200 OK",
        202 => "202 Accepted",
        400 => "400 Bad Request",
        401 => "401 Unauthorized",
        403 => "403 Forbidden",
        404 => "404 Not Found",
        405 => "405 Method Not Allowed",
        409 => "409 Conflict",
        500 => "500 Internal Server Error",
        501 => "501 Not Implemented",
        502 => "502 Bad Gateway",
        _ => "400 Bad Request",
    }
}

fn is_loopback(bind: &str) -> bool {
    matches!(bind, "127.0.0.1" | "localhost" | "::1" | "[::1]")
}

/// 写操作的同源校验（§4.6）：浏览器 fetch 会带 Origin，跨站伪造请求在此被挡下。
/// 无 Origin 的 curl/CLI 请求不受影响——它们本来也不受浏览器 CSRF 模型约束。
/// CSRF token 属"随表单下发"的表单层；控制面前端没有 HTML 表单（全是 fetch），
/// 故用 Origin 同源校验兜底，且不与授权用的单 token 混为一个概念。
fn same_origin(req: &Request) -> bool {
    let Some(origin) = req.headers.get("origin") else { return true };
    if origin == "null" { return false }
    let bare = origin.strip_prefix("http://").or_else(|| origin.strip_prefix("https://")).unwrap_or(origin);
    let host = req.headers.get("host").map(|s| s.as_str()).unwrap_or("");
    bare == host
}

/// 自托管档的写操作鉴权：单 token，来自环境变量，不落仓库与 UI 表单（§5.6 / N7）。
/// 单机档绑定 loopback，无需 token，但同源校验对两档都生效。
fn authorize(state: &ApiState, req: &Request) -> Option<Response> {
    if !same_origin(req) {
        return Some(err(403, "跨站写请求被拒绝：Origin 与 Host 不一致（§4.6 同源校验）"));
    }
    if is_loopback(&state.bind) {
        return None;
    }
    let expected = std::env::var("MARKBLOG_TOKEN").unwrap_or_default();
    if expected.is_empty() {
        return Some(err(401, "自托管档未配置 MARKBLOG_TOKEN，拒绝启动写操作"));
    }
    match req.headers.get("x-markblog-token") {
        Some(v) if v == &expected => None,
        _ => Some(err(401, "写操作缺少或提供了无效的 X-Markblog-Token")),
    }
}

/// POST 请求体里取一个字符串/布尔/数字参数；不引 serde_json，与全仓风格一致。
fn param(text: &str, key: &str) -> Option<String> {
    let pat = format!("\"{}\":", key);
    let i = text.find(&pat)? + pat.len();
    let rest = text[i..].trim_start();
    if let Some(r) = rest.strip_prefix('"') {
        return Some(r[..r.find('"')?].to_string());
    }
    let end = rest.find(|c: char| c == ',' || c == '}' || c.is_whitespace()).unwrap_or(rest.len());
    Some(rest[..end].to_string())
}

/// 提取扁平 JSON 对象的键，供配置回写的 schema 白名单**前置校验**使用（A17）。
/// 只用于"键是否 ∈ CONFIG_SCHEMA"的判定，不承担值解析；值解析仍由 `param` 负责。
fn json_keys(text: &str) -> Vec<String> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'"' {
            if let Some(j) = text[i + 1..].find('"') {
                let end = i + 1 + j;
                if text[end + 1..].trim_start().starts_with(':') {
                    out.push(text[i + 1..end].to_string());
                }
                i = end + 1;
                continue;
            }
        }
        i += 1;
    }
    out
}

fn truthy(v: Option<String>) -> bool {
    matches!(v.as_deref(), Some("true") | Some("1"))
}

pub fn log_since(log: &Path, since: u64) -> (Vec<String>, u64) {
    let Ok(mut f) = fs::File::open(log) else { return (Vec::new(), 0) };
    if f.seek(SeekFrom::Start(since)).is_err() { return (Vec::new(), 0) }
    let mut buf = Vec::new();
    if f.read_to_end(&mut buf).is_err() { return (Vec::new(), since) }
    let text = String::from_utf8_lossy(&buf);
    let lines: Vec<String> = text.split('\n').filter(|l| !l.is_empty()).map(|l| l.to_string()).collect();
    (lines, since + buf.len() as u64)
}

fn append_log(state: &Arc<ApiState>, id: &str, line: &str) {
    let path = {
        let g = state.tasks.lock().unwrap_or_else(|e| e.into_inner());
        g.list.iter().find(|t| t.id == id).map(|t| t.log.clone())
    };
    let Some(p) = path else { return };
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&p) {
        let _ = writeln!(f, "{}", line);
    }
}

fn set_state(state: &Arc<ApiState>, id: &str, s: TaskState, digest: Option<String>, error: Option<String>) {
    let mut g = state.tasks.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(t) = g.list.iter_mut().find(|t| t.id == id) {
        t.state = s;
        t.digest = digest;
        t.error = error;
        t.persist();
    }
}

fn task_clone(state: &Arc<ApiState>, id: &str) -> Option<Task> {
    let g = state.tasks.lock().unwrap_or_else(|e| e.into_inner());
    g.list.iter().find(|t| t.id == id).cloned()
}

/// 构建任务执行体：唯一入口是 build()，与 CLI/CI 共用 BuildOptions 语义。
/// 取消只作用于排队阶段；已进入运行（可能进入原子提交）后不可取消（§5.4 / N6）。
fn run_build(state: &Arc<ApiState>, id: &str) {
    let _guard = state.build_lock.lock().unwrap_or_else(|e| e.into_inner());
    let Some(t) = task_clone(state, id) else { return };
    if t.state == TaskState::Cancelled { return }
    set_state(state, id, TaskState::Running, None, None);
    append_log(state, id, "queued -> running");

    let name = t.params.get("out_dir").cloned().unwrap_or_else(|| "dist".into());
    let out = state.root.join(&name);
    let base = t.params.get("base_url").cloned();
    let r = build(&state.root, BuildOptions {
        include_drafts: truthy(t.params.get("drafts").cloned()),
        base_url: base.as_deref(),
        out_dir: &out,
        incremental: !truthy(t.params.get("no_incremental").cloned()),
    });
    match r {
        Ok(rep) => {
            append_log(state, id, &format!("verify ok:true  issues=0  warnings={}", rep.warnings.len()));
            append_log(state, id, &format!("digest: {}", rep.digest));
            append_log(state, id, "原子提交 staging -> 产物目录完成");
            if name == PREVIEW_DIR {
                append_log(state, id, &format!("预览就绪: {}/ 已只读直出（含草稿，不写 dist/）", PREVIEW_PATH));
            }
            set_state(state, id, TaskState::Succeeded, Some(rep.digest), None);
        }
        Err(e) => {
            append_log(state, id, &format!("失败: {}", e));
            set_state(state, id, TaskState::Failed, None, Some(e));
        }
    }
}

fn task_list_json(state: &ApiState) -> String {
    let g = state.tasks.lock().unwrap_or_else(|e| e.into_inner());
    let items: Vec<String> = g.list.iter().map(|t| t.to_json()).collect();
    format!("{{\"tasks\":[{}]}}", items.join(","))
}

fn status_data(state: &ApiState, digest: &str, issues: &[String], warnings: &[String],
               files: usize, links: usize) -> String {
    let recent = {
        let g = state.tasks.lock().unwrap_or_else(|e| e.into_inner());
        g.list.last().map(|t| t.to_json()).unwrap_or_else(|| "null".into())
    };
    // 层数与胜出层取实际生效的覆盖链，不再硬编码设计稿的 6 层 / ui-overrides.json（§11.3 / A17）
    format!(
        "{{\"version\":{},\"digest\":{},\"files\":{},\"links\":{},\"config_layers\":{},\"winner\":{},\"recent_build\":{},\"issues\":{},\"warnings\":{}}}",
        json_str(API_VERSION), json_str(digest), files, links,
        config::effective_layers(&state.root).len(), json_str(config::winner(&state.root)), recent,
        arr(issues), arr(warnings)
    )
}

/// `defaults` 回归"真默认值"语义；`effective` 为覆盖链应用后的**实际生效值**，
/// 供配置页表单初值与 diff 基线使用（§11.3 缺口 1）。新增可选字段属兼容扩展，
/// 客户端回退到 `defaults` 仍可工作，故 `contract_version` 不递增。
fn schema_data(root: &Path) -> Result<String, String> {
    let fields: Vec<String> = CONFIG_SCHEMA.iter().map(|f| format!(
        "{{\"key\":{},\"type\":{},\"group\":{},\"i18n_key\":{},\"affects_cache\":{},\"sensitive\":{}}}",
        json_str(f.key), json_str(f.ty), json_str(f.group), json_str(f.i18n_key),
        f.affects_cache, f.sensitive
    )).collect();
    let values = |cfg: &Config| -> Vec<String> {
        CONFIG_SCHEMA.iter()
            .filter_map(|f| cfg.value(f.key).map(|v| format!("{}:{}", json_str(f.key), json_str(&v))))
            .collect()
    };
    let default_values = values(&Config::default());
    // 坏配置不静默回退：与 Config::load 的 fail fast 一致，返回 500 并带路径信息
    let effective_values = values(&Config::load(root)?);
    let layers = format!("[{}]", config::effective_layers(root).iter()
        .map(|s| json_str(s)).collect::<Vec<_>>().join(","));
    let trace = trace_data(root)?;
    Ok(format!(
        "{{\"schema_version\":{},\"contract_version\":{},\"fields\":[{}],\"layers\":{},\"defaults\":{{{}}},\"effective\":{{{}}},\"winner\":{},\"trace\":{}}}",
        json_str("1"), json_str(CONTRACT_VERSION), fields.join(","), layers,
        default_values.join(","), effective_values.join(","), json_str(config::winner(root)), trace
    ))
}

/// 覆盖链报告（G3 / M2 退出条件）：每层显式设置的字段值 + 每个字段的最终来源层。
/// 完全由 `config::layer_values` 派生，前端不自行推导来源（A2 同源思路）。
fn trace_data(root: &Path) -> Result<String, String> {
    let lv = config::layer_values(root)?;
    let layers: Vec<String> = lv.iter().map(|(name, vals)| {
        let obj = vals.iter().map(|(k, v)| format!("{}:{}", json_str(k), json_str(v)))
            .collect::<Vec<_>>().join(",");
        format!("{{\"layer\":{},\"values\":{{{}}}}}", json_str(name), obj)
    }).collect();
    let sources: Vec<String> = CONFIG_SCHEMA.iter().map(|f| {
        let src = lv.iter().rev()
            .find(|(_, vals)| vals.iter().any(|(k, _)| k == f.key))
            .map(|(n, _)| *n).unwrap_or("default");
        format!("{}:{}", json_str(f.key), json_str(src))
    }).collect();
    Ok(format!("{{\"layers\":[{}],\"sources\":{{{}}}}}", layers.join(","), sources.join(",")))
}

/// 回写后的响应：给出实际写入的覆盖键、新的生效值与真实覆盖链。
fn config_write_data(root: &Path, changed: &[String]) -> Result<String, String> {
    let cfg = Config::load(root)?;
    let values: Vec<String> = CONFIG_SCHEMA.iter()
        .filter_map(|f| cfg.value(f.key).map(|v| format!("{}:{}", json_str(f.key), json_str(&v))))
        .collect();
    let layers = format!("[{}]", config::effective_layers(root).iter()
        .map(|s| json_str(s)).collect::<Vec<_>>().join(","));
    let trace = trace_data(root)?;
    Ok(format!("{{\"changed\":{},\"effective\":{{{}}},\"layers\":{},\"winner\":{},\"trace\":{}}}",
        json_arr(changed), values.join(","), layers, json_str(config::winner(root)), trace))
}

/// `PUT /api/config`：整份期望值（replace 语义）。
/// 覆盖文件只写"期望值相对 blog.toml 层的差异"——相同的键不固化成覆盖，
/// 改回基线值即删除该覆盖键，来源解释因此永远与事实一致（A14 / A17）。
/// 值校验与读写格式全部复用 `config.rs`，避免 API 侧长出第二套规则。
fn put_config(state: &ApiState, req: &Request) -> Response {
    // A17 白名单先于任何解析与写盘
    if let Err(e) = config::validate_override_keys(&json_keys(&req.body)) {
        return err(400, &e);
    }
    let pairs = match config::parse_override_json(&req.body) {
        Ok(p) => p, Err(e) => return err(400, &e),
    };
    let base = match Config::load_base(&state.root) {
        Ok(c) => c, Err(e) => return err(500, &e),
    };
    let mut desired = base.clone();
    if let Err(e) = config::apply_overrides(&mut desired, &pairs) {
        return err(400, &e);
    }
    // diff：只保留与 blog.toml 层不同的键，键按 CONFIG_SCHEMA 顺序稳定
    let mut overlay: Vec<(String, String)> = Vec::new();
    for f in CONFIG_SCHEMA {
        let b = base.value(f.key);
        let d = desired.value(f.key);
        if b != d {
            if let Some(v) = d { overlay.push((f.key.to_string(), v)); }
        }
    }
    if let Err(e) = config::write_overrides(&state.root, &overlay) {
        return err(500, &e);
    }
    let changed: Vec<String> = overlay.iter().map(|(k, _)| k.clone()).collect();
    match config_write_data(&state.root, &changed) {
        Ok(d) => ok(&d),
        Err(e) => err(500, &e),
    }
}

fn content_list_data(root: &Path) -> Result<String, String> {
    let posts = crate::post::load_posts(root, true)?;
    let items: Vec<String> = posts.iter().map(|p| format!(
        "{{\"id\":{},\"title\":{},\"date\":{},\"draft\":{}}}",
        json_str(&p.slug), json_str(&p.meta.title), json_str(&p.meta.date), p.meta.draft
    )).collect();
    Ok(format!("{{\"posts\":[{}]}}", items.join(",")))
}

fn content_item_data(root: &Path, id: &str) -> Result<String, String> {
    let posts = crate::post::load_posts(root, true)?;
    let Some(p) = posts.iter().find(|p| p.slug == id) else { return Err(format!("文章不存在: {}", id)) };
    let tags: Vec<String> = p.meta.tags.iter().map(|t| json_str(t)).collect();
    Ok(format!(
        "{{\"id\":{},\"title\":{},\"date\":{},\"description\":{},\"tags\":[{}],\"draft\":{},\"body_md\":{}}}",
        json_str(&p.slug), json_str(&p.meta.title), json_str(&p.meta.date),
        json_str(&p.meta.description), tags.join(","), p.meta.draft, json_str(&p.body_md)
    ))
}

fn dir_names(root: &Path, sub: &str) -> Vec<String> {
    let mut v = Vec::new();
    if let Ok(rd) = fs::read_dir(root.join(sub)) {
        for e in rd.flatten() {
            if e.path().is_dir() { v.push(e.file_name().to_string_lossy().to_string()); }
        }
    }
    v.sort();
    v
}

fn file_stems(root: &Path, sub: &str, ext: &str) -> Vec<String> {
    let mut v = Vec::new();
    if let Ok(rd) = fs::read_dir(root.join(sub)) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|s| s.to_str()) == Some(ext) {
                if let Some(s) = p.file_stem().and_then(|s| s.to_str()) { v.push(s.to_string()); }
            }
        }
    }
    v.sort();
    v
}

fn json_arr(v: &[String]) -> String {
    format!("[{}]", v.iter().map(|s| json_str(s)).collect::<Vec<_>>().join(","))
}

fn extensions_data(root: &Path) -> String {
    let mut items: Vec<String> = Extensions::builtin().registry().iter().map(|(point, id, ver)| format!(
        "{{\"point\":{},\"id\":{},\"contract_version\":{},\"healthy\":true}}",
        json_str(point), json_str(id), json_str(ver)
    )).collect();
    // E7：注册表是唯一注册入口；发现阶段不通过只把这一行标 unhealthy，不让 GET 失败。
    let (targets, healthy) = match crate::target::load(root) {
        Ok(reg) => (reg.public_json(), true),
        Err(_) => ("[]".into(), false),
    };
    items.push(format!("{{\"point\":{},\"id\":{},\"contract_version\":{},\"healthy\":{}}}",
        json_str("E7"), json_str("publish-targets.toml → Publisher"),
        json_str(CONTRACT_VERSION), healthy));
    format!("{{\"contract_version\":{},\"registered\":[{}],\"targets\":{}}}",
        json_str(CONTRACT_VERSION), items.join(","), targets)
}

/// 控制面前端资产：白名单 + `Component::Normal` + canonicalize 双保险（§4.6 防穿越）。
/// `index.html` 由 Rust 后端注入版本与部署档位占位符（§4.5 "Rust 后端渲染 HTML 骨架"），
/// 其余按字节直出。这些资产属于 L3，既不经过 `template::fill`，也不参与 digest。
pub fn control_asset(root: &Path, url_path: &str, bind: &str) -> Option<(Vec<u8>, &'static str)> {
    let decoded = percent_decode(url_path);
    if decoded.contains('\0') || decoded.contains('\\') { return None }
    let mut rel = decoded.trim_start_matches('/').to_string();
    if rel.is_empty() || rel.ends_with('/') { rel.push_str("index.html"); }
    for c in Path::new(&rel).components() {
        if !matches!(c, Component::Normal(_)) { return None }
    }
    let (_, ctype) = ASSET_WHITELIST.iter().find(|(n, _)| *n == rel.as_str())?;
    let base = fs::canonicalize(root.join(CONTROL_DIR)).ok()?;
    let file = fs::canonicalize(base.join(&rel)).ok()?;
    if !file.starts_with(&base) || !file.is_file() { return None }
    let mut bytes = fs::read(&file).ok()?;
    if rel == "index.html" {
        let html = String::from_utf8_lossy(&bytes)
            .replace("{{version}}", API_VERSION)
            .replace("{{mode}}", if is_loopback(bind) { "本机档" } else { "自托管档" })
            .replace("{{winner}}", config::winner(root));
        bytes = html.into_bytes();
    }
    Some((bytes, *ctype))
}

/// 预览产物只读直出：`/preview/...` → `preview/...`。
/// 与控制面资产同构的防穿越三保险：`Component::Normal` 白名单 + canonicalize 前缀校验 +
/// 扩展名 MIME 白名单。仅 GET/HEAD 分流（见 `handle_conn`），写操作仍由 `dispatch` 统一处理。
/// 预览构建把 `base_url` 设为 `<origin>/preview`，因此产物内站内链接自带 `/preview` 前缀，
/// 直出后不会指向控制面根路径（复用 `Config::base_path()` 的子路径部署语义）。
pub fn preview_asset(root: &Path, url_path: &str) -> Option<(Vec<u8>, &'static str)> {
    let p = url_path.trim_start_matches('/');
    let rest = p.strip_prefix(PREVIEW_DIR)?;
    if !rest.is_empty() && !rest.starts_with('/') { return None }
    let mut rel = rest.trim_start_matches('/').to_string();
    if rel.is_empty() || rel.ends_with('/') { rel.push_str("index.html"); }
    if rel.contains('\0') || rel.contains('\\') { return None }
    for c in Path::new(&rel).components() {
        if !matches!(c, Component::Normal(_)) { return None }
    }
    let ext = Path::new(&rel).extension().and_then(|s| s.to_str())?.to_ascii_lowercase();
    let (_, ctype) = PREVIEW_TYPES.iter().find(|(e, _)| *e == ext)?;
    let base = fs::canonicalize(root.join(PREVIEW_DIR)).ok()?;
    let file = fs::canonicalize(base.join(&rel)).ok()?;
    if !file.starts_with(&base) || !file.is_file() { return None }
    Some((fs::read(&file).ok()?, *ctype))
}

/// 纯函数式的路由分发：不碰网络，便于 §8.1 的 API 契约测试直接断言 JSON 结构。
pub fn dispatch(state: &Arc<ApiState>, req: &Request) -> Response {
    if matches!(req.method.as_str(), "POST" | "PUT" | "DELETE") {
        if let Some(r) = authorize(state, req) { return r }
    }
    let p = req.path.trim_end_matches('/');
    let m = req.method.as_str();

    // ---- 状态与配置 ----
    if p == "/api/status" {
        return if m != "GET" { err(405, "/api/status 只接受 GET") } else {
            let cfg = match Config::load(&state.root) { Ok(c) => c, Err(e) => return err(500, &e) };
            match verify::check(&dist_dir(&state.root), cfg.base(), false) {
                Ok(vr) => Response {
                    status: 200,
                    body: envelope(vr.ok(), &status_data(state, &vr.digest, &vr.issues, &vr.warnings,
                        vr.files, vr.links), &vr.issues, &vr.warnings),
                },
                Err(e) => Response {
                    status: 200,
                    body: envelope(false, &status_data(state, "", &[e.clone()], &[], 0, 0), &[e], &[]),
                },
            }
        };
    }
    if p == "/api/config" {
        return match m {
            "GET" => match schema_data(&state.root) { Ok(d) => ok(&d), Err(e) => err(500, &e) },
            "PUT" => put_config(state, req),
            _ => err(405, "/api/config 只接受 GET|PUT"),
        };
    }

    // ---- 内容 ----
    if p == "/api/content" {
        return match m {
            "GET" => match content_list_data(&state.root) { Ok(d) => ok(&d), Err(e) => err(500, &e) },
            // 写后响应直接走读接口，保证"返回的内容 = 文件里真实的内容"（A14）
            "POST" => match crate::content::create(&state.root, &req.body) {
                Ok(id) => match content_item_data(&state.root, &id) {
                    Ok(d) => ok(&d), Err(e) => err(500, &e),
                },
                Err((s, e)) => err(s, &e),
            },
            _ => err(405, "/api/content 只接受 GET|POST"),
        };
    }
    if let Some(id) = p.strip_prefix("/api/content/") {
        let id = percent_decode(id);
        if id.contains('/') || id.contains('\\') || id.contains("..") {
            return err(400, "文章 id 非法（只允许单层文件名片段）");
        }
        return match m {
            "GET" => match content_item_data(&state.root, &id) {
                Ok(d) => ok(&d), Err(e) => err(404, &e),
            },
            "PUT" => match crate::content::update(&state.root, &id, &req.body) {
                Ok(()) => match content_item_data(&state.root, &id) {
                    Ok(d) => ok(&d), Err(e) => err(500, &e),
                },
                Err((s, e)) => err(s, &e),
            },
            "DELETE" => match crate::content::remove(&state.root, &id) {
                Ok(()) => ok(&format!("{{\"id\":{},\"deleted\":true}}", json_str(&id))),
                Err((s, e)) => err(s, &e),
            },
            _ => err(405, "/api/content/:id 只接受 GET|PUT|DELETE"),
        };
    }

    // ---- 构建任务（轮询日志） ----
    if p == "/api/builds" {
        return match m {
            "GET" => ok(&task_list_json(state)),
            "POST" => {
                let name = param(&req.body, "out_dir").unwrap_or_else(|| "dist".into());
                if name.is_empty() || name.contains('/') || name.contains('\\') || name.starts_with('.') {
                    return err(400, "out_dir 非法：只允许单层目录名");
                }
                let trigger = param(&req.body, "trigger").unwrap_or_else(|| "ui".into());
                if !matches!(trigger.as_str(), "ui" | "cli" | "ci") {
                    return err(400, "trigger 只允许 ui|cli|ci");
                }
                let mut params = BTreeMap::new();
                for k in ["drafts", "base_url", "out_dir", "no_incremental", "trigger"] {
                    if let Some(v) = param(&req.body, k) { params.insert(k.to_string(), v); }
                }
                params.insert("out_dir".into(), name);
                params.insert("trigger".into(), trigger.clone());
                let (id, task) = {
                    let mut g = state.tasks.lock().unwrap_or_else(|e| e.into_inner());
                    g.seq += 1;
                    let id = format!("t{:04}", g.seq);
                    let t = Task {
                        id: id.clone(), state: TaskState::Queued, trigger,
                        digest: None, error: None,
                        log: g.dir.join(format!("{}.log", id)), params,
                    };
                    let _ = fs::write(&t.log, "");
                    t.persist();
                    g.list.push(t.clone());
                    (id, t)
                };
                let st = Arc::clone(state);
                thread::spawn(move || run_build(&st, &id));
                Response { status: 202, body: envelope(true, &task.to_json(), &[], &[]) }
            }
            _ => err(405, "/api/builds 只接受 GET|POST"),
        };
    }
    if let Some(id) = p.strip_prefix("/api/builds/") {
        let id = percent_decode(id);
        return match m {
            "GET" | "DELETE" => {
                let Some(t) = task_clone(state, &id) else { return err(404, &format!("任务不存在: {}", id)) };
                if m == "DELETE" {
                    if t.state != TaskState::Queued {
                        return err(409, "任务已进入运行/原子提交阶段，不可取消（§5.4 / N6）");
                    }
                    set_state(state, &id, TaskState::Cancelled, None, None);
                    return ok(&task_clone(state, &id).unwrap().to_json());
                }
                let since = req.query.get("since").and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
                let (lines, offset) = log_since(&t.log, since);
                // 预览入口由后端给出，前端不重复硬编码路径（A2 同源思路）。
                let preview_url = if t.params.get("out_dir").map(|s| s.as_str()) == Some(PREVIEW_DIR)
                    && t.state == TaskState::Succeeded { Some(format!("{}/", PREVIEW_PATH)) } else { None };
                let data = format!(
                    "{{\"id\":{},\"state\":{},\"trigger\":{},\"digest\":{},\"error\":{},\"log_offset\":{},\"poll\":{},\"preview_url\":{},\"lines\":{}}}",
                    json_str(&t.id), json_str(t.state.as_str()), json_str(&t.trigger),
                    opt(&t.digest), opt(&t.error), offset, !t.state.terminal(), opt(&preview_url), arr(&lines)
                );
                ok(&data)
            }
            _ => err(405, "/api/builds/:id 只接受 GET|DELETE"),
        };
    }

    // ---- 报告 / 注册信息 ----
    if let Some(id) = p.strip_prefix("/api/reports/") {
        if m != "GET" { return err(405, "/api/reports/:id 只接受 GET") }
        return match task_clone(state, &percent_decode(id)) {
            Some(t) => ok(&t.to_json()),
            None => err(404, "报告不存在"),
        };
    }
    if p == "/api/themes" {
        return if m != "GET" { err(405, "/api/themes 只接受 GET") }
            else { ok(&format!("{{\"themes\":{},\"active\":{}}}",
                json_arr(&dir_names(&state.root, "themes")), json_str("default"))) };
    }
    if p == "/api/i18n" {
        return if m != "GET" { err(405, "/api/i18n 只接受 GET") }
            else { ok(&format!("{{\"languages\":{}}}", json_arr(&file_stems(&state.root, "i18n", "toml")))) };
    }
    if p == "/api/extensions" {
        return if m != "GET" { err(405, "/api/extensions 只接受 GET") }
            else { ok(&extensions_data(&state.root)) };
    }
    if p == "/api/publish" {
        return if m != "POST" { err(405, "/api/publish 只接受 POST") }
            else { match crate::publish::publish(&state.root, &req.body) {
                Ok(d) => ok(&d), Err((s, e)) => err(s, &e),
            } };
    }
    err(404, &format!("未知端点: {} {}", m, p))
}

pub fn parse_request(raw: &str) -> Request {
    let (head, body) = match raw.find("\r\n\r\n") {
        Some(i) => (&raw[..i], &raw[i + 4..]),
        None => match raw.find("\n\n") {
            Some(i) => (&raw[..i], &raw[i + 2..]),
            None => (raw, ""),
        },
    };
    let mut lines = head.lines();
    let first = lines.next().unwrap_or("");
    let mut it = first.split_whitespace();
    let method = it.next().unwrap_or("").to_string();
    let target = it.next().unwrap_or("/").to_string();
    let (raw_path, raw_query) = match target.split_once('?') {
        Some((a, b)) => (a, b),
        None => (target.as_str(), ""),
    };
    let mut query = BTreeMap::new();
    for pair in raw_query.split('&').filter(|s| !s.is_empty()) {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        query.insert(percent_decode(k), percent_decode(v));
    }
    let mut headers = BTreeMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_lowercase(), v.trim().to_string());
        }
    }
    Request { method, path: percent_decode(raw_path), query, headers, body: body.to_string() }
}

/// 单次 `read` 不保证拿到完整请求：header 与 body 可能分两个 TCP 包到达。
/// 必须按 `Content-Length` 读够再解析，否则 POST 参数会静默丢失、退化成默认构建。
const MAX_REQUEST: usize = 1 << 20;

fn request_complete(buf: &[u8]) -> bool {
    let head_end = match buf.windows(4).position(|w| w == b"\r\n\r\n") {
        Some(i) => i + 4,
        None => match buf.windows(2).position(|w| w == b"\n\n") {
            Some(i) => i + 2,
            None => return false,
        },
    };
    let head = String::from_utf8_lossy(&buf[..head_end]);
    let len = head.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        if !k.trim().eq_ignore_ascii_case("content-length") { return None }
        v.trim().parse::<usize>().ok()
    }).unwrap_or(0);
    buf.len() >= head_end.saturating_add(len)
}

fn handle_conn(mut stream: TcpStream, state: &Arc<ApiState>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut buf: Vec<u8> = Vec::with_capacity(16384);
    let mut tmp = [0u8; 16384];
    loop {
        if request_complete(&buf) || buf.len() > MAX_REQUEST { break }
        let n = match stream.read(&mut tmp) { Ok(n) if n > 0 => n, _ => break };
        buf.extend_from_slice(&tmp[..n]);
    }
    let req = parse_request(&String::from_utf8_lossy(&buf));
    let head_only = req.method == "HEAD";
    let is_api = req.path == "/api" || req.path.starts_with("/api/");
    // 静态资产只在 GET/HEAD 分流；/api/* 一律走纯函数 dispatch，契约测试不受影响。
    let (status, ctype, body): (&str, &str, Vec<u8>) =
        if !is_api && matches!(req.method.as_str(), "GET" | "HEAD") {
            // 先控制面资产，再预览产物；两者都是只读 GET/HEAD 出口，互不覆盖。
            let asset = control_asset(&state.root, &req.path, &state.bind)
                .or_else(|| preview_asset(&state.root, &req.path));
            match asset {
                Some((bytes, ct)) => (status_line(200), ct, bytes),
                None => (
                    status_line(404),
                    "application/json; charset=utf-8",
                    envelope(false, "null", &[format!("控制面/预览资产不存在: {}", req.path)], &[]).into_bytes(),
                ),
            }
        } else {
            let resp = dispatch(state, &req);
            (status_line(resp.status), "application/json; charset=utf-8", resp.body.into_bytes())
        };
    respond(&mut stream, status, ctype, &body, head_only);
}

pub fn serve_api(root: &Path, port: u16, bind: &str) -> Result<(), String> {
    // N7：非 loopback 绑定却没有单 token，等于把写接口裸露出去，直接拒绝启动。
    if !is_loopback(bind) && std::env::var("MARKBLOG_TOKEN").unwrap_or_default().is_empty() {
        return Err("非 loopback 绑定必须配置 MARKBLOG_TOKEN（§5.6 / N7）".into());
    }
    let state = Arc::new(ApiState::new(root, bind));
    let listener = TcpListener::bind((bind, port))
        .map_err(|e| format!("无法监听 {}:{}: {}", bind, port, e))?;
    let actual = listener.local_addr().map(|a| a.port()).unwrap_or(port);
    // 横幅一次性写出并忽略 stdout 错误：日志管道被关闭（如测试只读取首行、
    // 或 stdout 被重定向后提前断开）不应让服务进程 panic、更不应 reset 正在处理的连接。
    let banner = format!(
        "  -> 控制面 API http://{b}:{p}/api/status\n\
          -> 控制面 UI  http://{b}:{p}/（{mode} · 五页 · 零 node 工具链）\n\
          -> 预览站点 http://{b}:{p}/preview/（只读直出 preview/，不进 dist）\n\
          -> 日志流：轮询 GET /api/builds/:id?since=<offset>（终态后停止）\n\
          -> 状态仅在控制面；产物目录不含后端代码（A9）\n\
          -> Ctrl+C 停止\n\n",
        b = bind, p = actual,
        mode = if is_loopback(bind) { "本机档" } else { "自托管档" },
    );
    let _ = std::io::stdout().write_all(banner.as_bytes());
    let _ = std::io::stdout().flush();
    for stream in listener.incoming() {
        match stream {
            Ok(s) => {
                let st = Arc::clone(&state);
                thread::spawn(move || handle_conn(s, &st));
            }
            Err(e) => eprintln!("[accept] {}", e),
        }
    }
    Ok(())
}
