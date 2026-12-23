//! 纯函数单元测试：这些函数在架构里位于叶子层，不依赖网络与全局状态。
use crate::api::{self, ApiState, Request, Task, TaskState};
use crate::template::fill;
use crate::util::{
    ascii_slug, digest_dir, is_valid_date, json_str, parse_utc_offset, rfc822_date, sha256_hex,
    today_at,
};
use crate::verify;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

fn sandbox(tag: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("mb-unit-{}-{}", std::process::id(), tag));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

#[test]
fn sha256_matches_known_vectors() {
    assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    // 跨块边界（55/56/64 字节）是 padding 最容易写错的地方
    for n in [55usize, 56, 57, 63, 64, 65, 128] {
        let data = vec![b'a'; n];
        let mut h = crate::util::Sha256::new();
        h.update(&data);
        assert_eq!(h.finalize_hex(), sha256_hex(&data), "len {}", n);
    }
}

#[test]
fn date_validation_is_strict() {
    assert!(is_valid_date("2026-12-22"));
    assert!(is_valid_date("2024-02-29"));
    assert!(!is_valid_date("2025-02-29"));
    assert!(!is_valid_date("2026-02-30"));
    assert!(!is_valid_date("2026-13-01"));
    assert!(!is_valid_date("2026-00-10"));
    assert!(!is_valid_date("2026-12-2"));
    assert!(!is_valid_date("2026-1x-01"));
    assert!(!is_valid_date(""));
}

#[test]
fn rfc822_date_uses_real_weekday() {
    assert_eq!(rfc822_date("2026-12-22").unwrap(), "Tue, 22 Dec 2026 00:00:00 GMT");
    assert_eq!(rfc822_date("1970-01-01").unwrap(), "Thu, 01 Jan 1970 00:00:00 GMT");
    assert_eq!(rfc822_date("2024-02-29").unwrap(), "Thu, 29 Feb 2024 00:00:00 GMT");
    assert!(rfc822_date("2026-02-30").is_none());
}

#[test]
fn slug_is_ascii_reversible_and_deterministic() {
    assert_eq!(ascii_slug("架构"), "u67b6-u6784");
    assert_eq!(ascii_slug("Hello World"), "hello-world");
    assert_eq!(ascii_slug(" a-b_c "), "a-b-c");
    assert_eq!(ascii_slug("a!b"), "a-x21-b");
    assert_eq!(ascii_slug(""), "item");
    assert_eq!(ascii_slug("架构"), ascii_slug("架构"));
    assert!(ascii_slug("中文 中文").is_ascii());
}

#[test]
fn json_str_escapes_control_characters() {
    assert_eq!(json_str("a\"b\\c"), "\"a\\\"b\\\\c\"");
    assert_eq!(json_str("line\nnext"), "\"line\\nnext\"");
    assert_eq!(json_str("\u{1}"), "\"\\u0001\"");
}

#[test]
fn fill_is_strict() {
    let v = HashMap::from([("name", "world")]);
    assert_eq!(fill("hello {{name}}", &v).unwrap(), "hello world");
    assert_eq!(fill("{{ name }}!", &v).unwrap(), "world!");
    assert!(fill("{{missing}}", &v).unwrap_err().contains("missing"));
    assert!(fill("{{oops", &v).is_err());
}

#[test]
fn digest_ignores_manifest_and_tracks_content() {
    let p = sandbox("digest");
    fs::write(p.join("a.txt"), b"hello").unwrap();
    let d1 = digest_dir(&p).unwrap();
    fs::write(p.join("manifest.json"), b"{\"digest\":\"whatever\"}").unwrap();
    assert_eq!(digest_dir(&p).unwrap(), d1, "manifest 自身不应改变指纹");
    fs::write(p.join("a.txt"), b"hellp").unwrap();
    assert_ne!(digest_dir(&p).unwrap(), d1, "内容变了指纹必须变");
    fs::remove_dir_all(&p).unwrap();
}

#[test]
fn verify_detects_manifest_mismatch() {
    let p = sandbox("verify");
    // 构造最小但完整的必需产物集合
    for f in ["index.html", "404.html", "robots.txt", "rss.xml", "sitemap.xml",
              "search-index.json", "tags/index.html", "archive/index.html",
              "static/style.css", "static/search.js"] {
        let q = p.join(f);
        fs::create_dir_all(q.parent().unwrap()).unwrap();
        fs::write(&q, b"").unwrap();
    }
    let d = digest_dir(&p).unwrap();
    fs::write(p.join("manifest.json"), format!("{{\"digest\":\"{}\"}}\n", d)).unwrap();
    let r = verify::check(&p, "https://example.com", false).unwrap();
    assert!(r.ok(), "首次校验应通过: {:?}", r.issues);

    fs::write(p.join("rss.xml"), b"<rss>tampered</rss>").unwrap();
    let r2 = verify::check(&p, "https://example.com", false).unwrap();
    assert!(!r2.ok());
    assert!(r2.issues.iter().any(|s| s.contains("已被改动")), "{:?}", r2.issues);
    fs::remove_dir_all(&p).unwrap();
}

#[test]
fn verify_strict_rejects_local_addresses() {
    let p = sandbox("strict");
    for f in ["index.html", "404.html", "robots.txt", "rss.xml", "sitemap.xml",
              "search-index.json", "tags/index.html", "archive/index.html",
              "static/style.css", "static/search.js"] {
        let q = p.join(f);
        fs::create_dir_all(q.parent().unwrap()).unwrap();
        fs::write(&q, b"").unwrap();
    }
    let local = "http://localhost:8080";
    fs::write(p.join("robots.txt"), format!("Sitemap: {}/sitemap.xml\n", local)).unwrap();
    fs::write(p.join("rss.xml"), format!("<link>{}</link>\n", local)).unwrap();
    fs::write(p.join("sitemap.xml"), format!("<loc>{}/</loc>\n", local)).unwrap();
    let d = digest_dir(&p).unwrap();
    fs::write(p.join("manifest.json"), format!("{{\"digest\":\"{}\"}}\n", d)).unwrap();
    let soft = verify::check(&p, "http://localhost:8080", false).unwrap();
    assert!(soft.ok(), "预览态只警告: {:?}", soft.issues);
    let strict = verify::check(&p, "http://localhost:8080", true).unwrap();
    assert!(!strict.ok(), "发布态必须拦住本地地址");
    fs::remove_dir_all(&p).unwrap();
}

#[test]
fn resolve_blocks_path_traversal() {
    let p = sandbox("resolve");
    fs::create_dir_all(p.join("sub")).unwrap();
    fs::write(p.join("index.html"), b"home").unwrap();
    fs::write(p.join("sub/x.html"), b"x").unwrap();
    fs::write(std::env::temp_dir().join("mb-outside-secret.txt"), b"secret").unwrap();
    assert!(crate::serve::resolve(&p, "/").is_some());
    assert!(crate::serve::resolve(&p, "/sub/x.html").is_some());
    assert!(crate::serve::resolve(&p, "/../blog.toml").is_none());
    assert!(crate::serve::resolve(&p, "/..%2foutside").is_none());
    assert!(crate::serve::resolve(&p, "/nope.html").is_none());
    fs::remove_dir_all(&p).unwrap();
}

#[test]
fn utc_offset_parses_and_shifts_date() {
    assert_eq!(parse_utc_offset("+08:00").unwrap(), 480);
    assert_eq!(parse_utc_offset("-05:30").unwrap(), -330);
    assert_eq!(parse_utc_offset("Z").unwrap(), 0);
    assert!(parse_utc_offset("8").is_err());
    assert!(parse_utc_offset("+25:00").is_err());

    // 2026-12-22 16:51:20 UTC：东八区已是 12-23 00:51，UTC 仍是 12-22
    let secs = 1_797_958_280; // 2026-12-22T16:51:20Z
    assert_eq!(today_at(secs, 480), "2026-12-23");
    assert_eq!(today_at(secs, 0), "2026-12-22");
    assert_eq!(today_at(secs, -330), "2026-12-22");
}

// ---- §8.1 API 契约测试：统一响应 / 错误码 / schema / 轮询 / 鉴权 ----

fn api_state(tag: &str) -> Arc<ApiState> {
    Arc::new(ApiState::new(&sandbox(&format!("api-{}", tag)), "127.0.0.1"))
}

fn api_req(method: &str, path: &str) -> Request {
    Request { method: method.into(), path: path.into(), ..Default::default() }
}

fn seed(state: &Arc<ApiState>, id: &str, s: TaskState, log: &str) {
    let p = state.tasks.lock().unwrap().dir.join(format!("{}.log", id));
    fs::write(&p, log).unwrap();
    let mut params = BTreeMap::new();
    params.insert("trigger".into(), "ui".into());
    state.tasks.lock().unwrap().list.push(Task {
        id: id.into(), state: s, trigger: "ui".into(), digest: None,
        error: None, log: p, params,
    });
}

#[test]
fn api_responses_share_one_envelope() {
    let st = api_state("envelope");
    for path in ["/api/status", "/api/config", "/api/extensions", "/api/themes",
                 "/api/i18n", "/api/builds", "/api/content"] {
        let r = api::dispatch(&st, &api_req("GET", path));
        assert_eq!(r.status, 200, "{} -> {}", path, r.body);
        assert!(r.body.starts_with("{\"ok\":"), "{} 缺少 ok: {}", path, r.body);
        for k in ["\"data\":", "\"issues\":[", "\"warnings\":["] {
            assert!(r.body.contains(k), "{} 缺少 {}: {}", path, k, r.body);
        }
    }
    fs::remove_dir_all(&st.root).unwrap();
}

#[test]
fn api_errors_are_non_2xx_with_actionable_issues() {
    let st = api_state("errors");
    let cases = [
        (api_req("GET", "/api/nope"), 404),
        (api_req("POST", "/api/status"), 405),
        (api_req("PUT", "/api/config"), 400), // 空请求体 = 校验失败，不是"待落地"
        (api_req("POST", "/api/publish"), 409), // 发布门禁已落地：默认目标给真实判定，不再待落地
        (api_body("POST", "/api/publish", "{\"target\":\"github-pages\"}"), 501), // 仅未注册适配器仍待落地
        (api_req("GET", "/api/content/bad%2fid"), 400),
    ];
    for (q, code) in cases {
        let r = api::dispatch(&st, &q);
        assert_eq!(r.status, code, "{} {} -> {}", q.method, q.path, r.body);
        assert!(r.body.starts_with("{\"ok\":false"), "错误必须 ok:false: {}", r.body);
        assert!(!r.body.contains("\"issues\":[]"), "错误信息要可行动: {}", r.body);
        assert!(r.body.contains("\"data\":null"), "错误 data 应为 null: {}", r.body);
        assert!(api::status_line(code).starts_with(&code.to_string()));
    }
    fs::remove_dir_all(&st.root).unwrap();
}

#[test]
fn api_config_schema_drives_form_and_cache_key() {
    let st = api_state("schema");
    let r = api::dispatch(&st, &api_req("GET", "/api/config"));
    assert_eq!(r.status, 200);
    for k in ["\"fields\":[", "\"key\":\"page_size\"", "\"affects_cache\":true",
              "\"schema_version\":\"1\"", "\"contract_version\":\"1\"", "\"layers\":[",
              "\"effective\":{", "\"winner\":\"default\"", "\"sensitive\":false"] {
        assert!(r.body.contains(k), "schema 缺 {}: {}", k, r.body);
    }
    // 敏感项只走环境变量，不进 schema，也不落 UI 表单（§5.6 / N7）
    assert!(!r.body.contains("\"key\":\"token\""), "token 不应出现在配置 schema 中");

    let cfg = crate::config::Config::default();
    let keys: Vec<&str> = cfg.cache_affecting().iter().map(|(k, _)| *k).collect();
    assert!(keys.contains(&"page_size") && keys.contains(&"base_url"));
    assert_eq!(keys.len(), crate::config::CONFIG_SCHEMA.len(), "影响范围应覆盖全部公开配置");
    fs::remove_dir_all(&st.root).unwrap();
}

#[test]
fn api_polling_reads_log_by_offset() {
    let st = api_state("poll");
    seed(&st, "t0001", TaskState::Running, "queued -> running\n增量缓存命中\n");
    let mut q = api_req("GET", "/api/builds/t0001");
    q.query.insert("since".into(), "0".into());
    let r = api::dispatch(&st, &q);
    assert_eq!(r.status, 200);
    assert!(r.body.contains("\"lines\":[\"queued -> running\",\"增量缓存命中\"]"), "{}", r.body);
    assert!(r.body.contains("\"poll\":true"), "运行中应继续轮询: {}", r.body);
    let off: u64 = r.body.split("\"log_offset\":").nth(1).unwrap()
        .split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap();
    assert!(off > 0);

    // 追加一行后，第二次轮询只拿到新增部分
    let p = st.tasks.lock().unwrap().dir.join("t0001.log");
    let mut f = fs::OpenOptions::new().append(true).open(&p).unwrap();
    use std::io::Write;
    writeln!(f, "verify ok:true").unwrap();
    let mut q2 = q.clone();
    q2.query.insert("since".into(), off.to_string());
    let r2 = api::dispatch(&st, &q2);
    assert!(r2.body.contains("\"lines\":[\"verify ok:true\"]"), "增量轮询失败: {}", r2.body);
    assert!(!r2.body.contains("增量缓存命中"), "不应重复返回旧行");
    fs::remove_dir_all(&st.root).unwrap();
}

#[test]
fn api_cancel_is_rejected_after_commit_phase() {
    let st = api_state("cancel");
    seed(&st, "t0001", TaskState::Queued, "");
    seed(&st, "t0002", TaskState::Running, "queued -> running\n");
    let a = api::dispatch(&st, &api_req("DELETE", "/api/builds/t0001"));
    assert_eq!(a.status, 200);
    assert!(a.body.contains("\"state\":\"cancelled\""));
    let b = api::dispatch(&st, &api_req("DELETE", "/api/builds/t0002"));
    assert_eq!(b.status, 409, "运行/原子提交阶段不可取消: {}", b.body);
    assert!(b.body.contains("原子提交"), "错误要说明原因: {}", b.body);
    fs::remove_dir_all(&st.root).unwrap();
}

#[test]
fn api_non_loopback_writes_require_token() {
    let root = sandbox("api-token");
    let st = Arc::new(ApiState::new(&root, "0.0.0.0"));
    let mut q = api_req("POST", "/api/builds");
    q.body = "{\"trigger\":\"ui\"}".into();
    let r = api::dispatch(&st, &q);
    assert_eq!(r.status, 401, "非 loopback 且无凭据必须拒绝: {}", r.body);
    assert!(r.body.contains("\"ok\":false"));
    // 读操作不受 token 影响
    assert_eq!(api::dispatch(&st, &api_req("GET", "/api/config")).status, 200);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn api_request_parser_splits_query_and_headers() {
    let r = api::parse_request(
        "GET /api/builds/t0001?since=12 HTTP/1.1\r\nHost: localhost\r\nX-Markblog-Token: abc\r\n\r\n{}",
    );
    assert_eq!(r.method, "GET");
    assert_eq!(r.path, "/api/builds/t0001");
    assert_eq!(r.query.get("since").unwrap(), "12");
    assert_eq!(r.headers.get("x-markblog-token").unwrap(), "abc");
    assert_eq!(r.body, "{}");
}

// ---- §4.5 / §4.6 控制面前端资产：白名单、服务端注入、防穿越 ----

#[test]
fn control_assets_are_whitelisted_and_server_rendered() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let (html, ct) = api::control_asset(&root, "/", "127.0.0.1").expect("根路径应返回 HTML 骨架");
    assert_eq!(ct, "text/html; charset=utf-8");
    let s = String::from_utf8(html).unwrap();
    assert!(s.starts_with("<!DOCTYPE html>"));
    assert!(!s.contains("{{version}}") && !s.contains("{{mode}}"), "占位符必须由 Rust 后端注入");
    // 版本由 Cargo.toml 编译期注入，契约版本与包版本不可能漂移（R7）
    assert!(s.contains(env!("CARGO_PKG_VERSION")) && s.contains("本机档"));
    assert!(s.contains("type=\"module\""), "前端必须是原生 ES modules（A3）");
    for (p, mime) in [
        ("/style.css", "text/css; charset=utf-8"),
        ("/app.js", "text/javascript; charset=utf-8"),
        ("/api.js", "text/javascript; charset=utf-8"),
        ("/views.js", "text/javascript; charset=utf-8"),
    ] {
        let (b, m) = api::control_asset(&root, p, "127.0.0.1").unwrap_or_else(|| panic!("{} 应在白名单内", p));
        assert_eq!(m, mime);
        assert!(!b.is_empty());
    }
    for p in ["/../Cargo.toml", "/%2e%2e/Cargo.toml", "/Cargo.toml", "/control", "/secret.txt", "/nested/app.js"] {
        assert!(api::control_asset(&root, p, "127.0.0.1").is_none(), "{} 必须被白名单/穿越检查拒绝", p);
    }
    let (hosted, _) = api::control_asset(&root, "/", "0.0.0.0").unwrap();
    assert!(String::from_utf8(hosted).unwrap().contains("自托管档"));
}

// ---- 预览产物只读出口：/preview/ 的 MIME 白名单与防穿越 ----

#[test]
fn preview_assets_are_whitelisted_and_traversal_safe() {
    let root = sandbox("preview-asset");
    let dir = root.join("preview");
    fs::create_dir_all(dir.join("posts")).unwrap();
    fs::create_dir_all(dir.join("static")).unwrap();
    fs::write(dir.join("index.html"), "<h1>preview home</h1>").unwrap();
    fs::write(dir.join("posts").join("a.html"), "<p>post a</p>").unwrap();
    fs::write(dir.join("static").join("site.css"), "body{}").unwrap();
    fs::write(dir.join("blog.toml"), "secret = 1").unwrap();
    fs::write(root.join("blog.toml"), "root secret = 1").unwrap();

    for (p, mime, needle) in [
        ("/preview/", "text/html; charset=utf-8", "preview home"),
        ("/preview", "text/html; charset=utf-8", "preview home"),
        ("/preview/posts/a.html", "text/html; charset=utf-8", "post a"),
        ("/preview/static/site.css", "text/css; charset=utf-8", "body{}"),
    ] {
        let (b, m) = api::preview_asset(&root, p).unwrap_or_else(|| panic!("{} 应可只读直出", p));
        assert_eq!(m, mime);
        assert!(String::from_utf8_lossy(&b).contains(needle), "{} 内容不对", p);
    }
    // 穿越、相似前缀、未知扩展名、越界文件一律不直出
    for p in ["/preview/../blog.toml", "/preview/%2e%2e/blog.toml", "/preview/blog.toml",
              "/previewx/index.html", "/preview/nope.html", "/index.html", "/preview/\\blog.toml"] {
        assert!(api::preview_asset(&root, p).is_none(), "{} 必须被拒绝", p);
    }
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn preview_url_is_reported_only_for_succeeded_preview_tasks() {
    let st = api_state("preview-url");
    let dir = st.tasks.lock().unwrap().dir.clone();
    let mk = |id: &str, state: TaskState, out: &str| {
        let p = dir.join(format!("{}.log", id));
        fs::write(&p, "").unwrap();
        let mut params = BTreeMap::new();
        params.insert("trigger".into(), "ui".into());
        params.insert("out_dir".into(), out.into());
        st.tasks.lock().unwrap().list.push(Task {
            id: id.into(), state, trigger: "ui".into(), digest: None,
            error: None, log: p, params,
        });
    };
    mk("t0001", TaskState::Succeeded, "preview");
    mk("t0002", TaskState::Running, "preview");
    mk("t0003", TaskState::Succeeded, "dist");
    for (id, expect) in [("t0001", "\"/preview/\""), ("t0002", "null"), ("t0003", "null")] {
        let r = api::dispatch(&st, &api_req("GET", &format!("/api/builds/{}", id)));
        assert_eq!(r.status, 200);
        assert!(r.body.contains(&format!("\"preview_url\":{}", expect)),
            "{} 的 preview_url 应为 {}: {}", id, expect, r.body);
    }
    fs::remove_dir_all(&st.root).unwrap();
}

#[test]
fn api_status_exposes_runtime_identity() {
    let st = api_state("identity");
    let r = api::dispatch(&st, &api_req("GET", "/api/status"));
    assert_eq!(r.status, 200);
    for k in ["\"files\":", "\"links\":", "\"digest\":", "\"winner\":", "\"config_layers\":", "\"recent_build\":"] {
        assert!(r.body.contains(k), "status 缺 {}: {}", k, r.body);
    }
    fs::remove_dir_all(&st.root).unwrap();
}

#[test]
fn api_writes_enforce_same_origin() {
    let st = api_state("origin");
    let mut cross = api_req("PUT", "/api/config");
    cross.headers.insert("host".into(), "127.0.0.1:8090".into());
    cross.headers.insert("origin".into(), "https://evil.example".into());
    let r = api::dispatch(&st, &cross);
    assert_eq!(r.status, 403, "跨站写请求必须被同源校验挡下: {}", r.body);
    assert!(r.body.contains("同源"));
    let mut same = cross.clone();
    same.headers.insert("origin".into(), "http://127.0.0.1:8090".into());
    same.body = "{\"title\":\"同源写入\"}".into();
    let r2 = api::dispatch(&st, &same);
    assert_eq!(r2.status, 200, "同源写请求应进入业务路由并落盘: {}", r2.body);
    assert!(st.root.join(crate::config::OVERRIDES_FILE).is_file(), "同源写应生成覆盖文件");
    fs::remove_dir_all(&st.root).unwrap();
}

#[test]
fn api_schema_field_keys_match_config_schema_exactly() {
    let st = api_state("keys");
    let r = api::dispatch(&st, &api_req("GET", "/api/config"));
    let seg = r.body.split("\"fields\":[").nth(1).unwrap().split("],\"layers\"").next().unwrap();
    let mut got: Vec<&str> = seg.split("\"key\":").skip(1)
        .map(|s| s.split('"').nth(1).unwrap()).collect();
    got.sort_unstable();
    let mut want: Vec<&str> = crate::config::CONFIG_SCHEMA.iter().map(|f| f.key).collect();
    want.sort_unstable();
    assert_eq!(got, want, "UI 表单字段必须与 CONFIG_SCHEMA 完全同源（防漂移）");
    fs::remove_dir_all(&st.root).unwrap();
}

/// A16 / G-META 薄层：元门禁自身的接线不能被悄悄拆掉。
/// 用 include_str! 把 CI 资产编译期嵌入——CI 资产被删会直接编译失败；
/// 与 scripts/check_gates.py 共同构成"检查检查者"，信任根到此终止、不再递归。
#[test]
fn gate_registry_is_wired_and_unique() {
    let sh = include_str!("../scripts/ci.sh");
    let yml = include_str!("../.github/workflows/ci.yml");
    let reg = include_str!("../scripts/gates.json");
    let ids: Vec<&str> = reg.split("\"id\":").skip(1)
        .map(|s| s.split('"').nth(1).unwrap()).collect();
    assert!(ids.len() >= 7, "门禁注册表不得为空");
    let mut uniq = ids.clone();
    uniq.sort_unstable();
    uniq.dedup();
    assert_eq!(uniq.len(), ids.len(), "门禁 id 必须唯一");
    for (name, text) in [("scripts/ci.sh", sh), (".github/workflows/ci.yml", yml)] {
        assert!(text.contains("check_gates.py"), "{} 未接上元门禁", name);
        for id in &ids {
            assert!(text.contains(&format!("# GATE: {}", id)),
                "{} 缺少门禁标记 {}", name, id);
        }
    }
}

/// §11.3 缺口 1/2：配置接口必须给出实际生效值与真实覆盖链，
/// 而不是把 Config::default() 当表单初值、把设计稿的 6 层当事实展示。
#[test]
fn config_api_exposes_effective_values_and_real_layers() {
    let st = api_state("effective");
    fs::write(st.root.join("blog.toml"),
        "title = \"顶层视野\"\nauthor = \"binglinli\"\n").unwrap();

    let r = api::dispatch(&st, &api_req("GET", "/api/config"));
    assert_eq!(r.status, 200, "{}", r.body);
    assert!(r.body.contains("\"effective\":{") , "缺少 effective: {}", r.body);
    let eff = r.body.split("\"effective\":{").nth(1).unwrap().split("},").next().unwrap();
    assert!(eff.contains("\"title\":\"顶层视野\""), "生效值应来自 blog.toml: {}", eff);
    assert!(eff.contains("\"author\":\"binglinli\""), "生效值应来自 blog.toml: {}", eff);
    let def = r.body.split("\"defaults\":{").nth(1).unwrap().split("},").next().unwrap();
    assert!(def.contains("\"title\":\"My Blog\""), "defaults 应回归真默认值语义: {}", def);
    assert!(r.body.contains("\"layers\":[\"default\",\"blog.toml\"]"), "{}", r.body);
    assert!(r.body.contains("\"winner\":\"blog.toml\""), "{}", r.body);
    assert!(!r.body.contains("ui-overrides.json"), "未实现的层不得当成事实展示: {}", r.body);

    let s = api::dispatch(&st, &api_req("GET", "/api/status"));
    assert!(s.body.contains("\"config_layers\":2"), "{}", s.body);
    assert!(s.body.contains("\"winner\":\"blog.toml\""), "{}", s.body);

    // 静态骨架的胜出层也必须由后端注入真实值（A2 同源注入）；用真实项目根取 control/ 资产
    let real = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let (html, _) = api::control_asset(&real, "/", "127.0.0.1").unwrap();
    let html = String::from_utf8(html).unwrap();
    assert!(html.contains("胜出层&nbsp; blog.toml"), "{}", html);
    assert!(!html.contains("{{winner}}") && !html.contains("ui-overrides.json"), "{}", html);
    fs::remove_dir_all(&st.root).unwrap();
}

/// A17 / v0.3.0：白名单先于写盘；合法键写入覆盖层，且覆盖文件只含相对基线的差异。
#[test]
fn override_keys_are_whitelisted_and_write_diff() {
    let st = api_state("whitelist");
    assert!(crate::config::validate_override_keys(&["title".into(), "page_size".into()]).is_ok());
    assert!(crate::config::validate_override_keys(&["probe_unknown".into()]).unwrap_err()
        .contains("CONFIG_SCHEMA 白名单"));

    let mut bad = api_req("PUT", "/api/config");
    bad.body = "{\"probe_unknown\":\"x\"}".into();
    let r = api::dispatch(&st, &bad);
    assert_eq!(r.status, 400, "白名单外的键必须被挡下: {}", r.body);
    assert!(r.body.contains("白名单"), "{}", r.body);

    let mut good = api_req("PUT", "/api/config");
    good.body = "{\"title\":\"新标题\",\"page_size\":\"7\"}".into();
    let r2 = api::dispatch(&st, &good);
    assert_eq!(r2.status, 200, "合法键应落盘: {}", r2.body);
    assert!(r2.body.contains("\"changed\":[\"title\",\"page_size\"]"), "{}", r2.body);
    let ov = fs::read_to_string(st.root.join(crate::config::OVERRIDES_FILE)).unwrap();
    assert!(ov.contains("\"title\":\"新标题\"") && ov.contains("\"page_size\":\"7\""), "{}", ov);
    assert!(!ov.contains("author"), "相同值不得固化成覆盖: {}", ov);

    // 改回基线值即删除覆盖键；diff 语义让来源解释永远与事实一致（A14）
    let mut back = api_req("PUT", "/api/config");
    back.body = "{\"title\":\"My Blog\",\"page_size\":\"10\"}".into();
    let r3 = api::dispatch(&st, &back);
    assert_eq!(r3.status, 200, "{}", r3.body);
    assert!(r3.body.contains("\"changed\":[]"), "{}", r3.body);
    let ov2 = fs::read_to_string(st.root.join(crate::config::OVERRIDES_FILE)).unwrap();
    assert_eq!(ov2.trim(), "{}", "改回基线应清空覆盖: {}", ov2);
    fs::remove_dir_all(&st.root).unwrap();
}

/// v0.3.0：覆盖层必须被 Config::load 真实加载，层数/胜出层/trace 全部跟着变（A14）。
#[test]
fn override_layer_is_really_loaded() {
    let p = sandbox("ov-load");
    fs::write(p.join("blog.toml"), "title = \"基线标题\"\nauthor = \"binglinli\"\n").unwrap();
    let before = crate::config::Config::load(&p).unwrap();
    assert_eq!(before.title, "基线标题");
    assert_eq!(crate::config::effective_layers(&p), vec!["default", "blog.toml"]);

    crate::config::write_overrides(&p, &[
        ("title".into(), "UI 标题".into()),
        ("page_size".into(), "7".into()),
    ]).unwrap();
    let after = crate::config::Config::load(&p).unwrap();
    assert_eq!(after.title, "UI 标题");
    assert_eq!(after.page_size, 7);
    assert_eq!(after.author, "binglinli", "未覆盖字段应保留 blog.toml 值");
    assert_eq!(crate::config::effective_layers(&p),
        vec!["default", "blog.toml", crate::config::OVERRIDES_FILE]);
    assert_eq!(crate::config::winner(&p), crate::config::OVERRIDES_FILE);

    let lv = crate::config::layer_values(&p).unwrap();
    assert_eq!(lv.len(), 3);
    assert_eq!(lv[1].0, "blog.toml");
    assert!(lv[1].1.iter().any(|(k, v)| k == "title" && v == "基线标题"));
    assert_eq!(lv[2].0, crate::config::OVERRIDES_FILE);
    assert!(lv[2].1.iter().any(|(k, v)| k == "title" && v == "UI 标题"));
    fs::remove_dir_all(&p).unwrap();
}

/// A17：值校验、格式白名单与 fail fast——坏覆盖文件绝不能静默回退。
#[test]
fn override_values_are_validated_and_fail_fast() {
    let p = sandbox("ov-bad");
    assert!(crate::config::validate_override_value("probe_unknown", "x").unwrap_err().contains("白名单"));
    assert!(crate::config::validate_override_value("page_size", "0").is_err());
    assert!(crate::config::validate_override_value("page_size", "abc").is_err());
    assert!(crate::config::validate_override_value("utc_offset", "+99:00").is_err());
    assert!(crate::config::validate_override_value("theme", "../evil").is_err());
    assert!(crate::config::validate_override_value("base_url", "not-a-url").is_err());
    assert!(crate::config::validate_override_value("language", "../zh").is_err());
    assert!(crate::config::parse_override_json("{\"title\":{\"nested\":1}}").is_err());
    assert!(crate::config::parse_override_json("{\"page_size\":7}").is_err());
    assert!(crate::config::parse_override_json("{\"title\":\"a\",\"title\":\"b\"}").is_err());
    fs::write(p.join(crate::config::OVERRIDES_FILE), "{\"probe_unknown\":\"x\"}").unwrap();
    assert!(crate::config::Config::load(&p).is_err(), "坏覆盖文件必须 fail fast");

    let st = api_state("ov-bad-api");
    fs::write(st.root.join(crate::config::OVERRIDES_FILE), "{\"probe_unknown\":\"x\"}").unwrap();
    let r = api::dispatch(&st, &api_req("GET", "/api/config"));
    assert_eq!(r.status, 500, "坏覆盖文件不得静默回退: {}", r.body);
    assert!(r.body.contains("白名单"), "{}", r.body);
    let s = api::dispatch(&st, &api_req("GET", "/api/status"));
    assert_eq!(s.status, 500, "status 也不得绕过坏配置: {}", s.body);
    fs::remove_dir_all(&p).unwrap();
    fs::remove_dir_all(&st.root).unwrap();
}

/// 覆盖文件的写格式与读格式同源：特殊字符 roundtrip，键序稳定、字节可重放。
#[test]
fn override_json_roundtrip_is_stable() {
    let p = sandbox("ov-round");
    let pairs = vec![
        ("title".to_string(), "含\"引号\"与\\反斜杠\n换行".to_string()),
        ("description".to_string(), "控制\u{0001}字符".to_string()),
        ("page_size".to_string(), "7".to_string()),
    ];
    crate::config::write_overrides(&p, &pairs).unwrap();
    let raw = fs::read_to_string(p.join(crate::config::OVERRIDES_FILE)).unwrap();
    let back = crate::config::parse_override_json(&raw).unwrap();
    assert_eq!(back.len(), 3);
    assert!(back.iter().any(|(k, v)| k == "title" && v == "含\"引号\"与\\反斜杠\n换行"));
    assert!(back.iter().any(|(k, v)| k == "description" && v == "控制\u{0001}字符"));
    crate::config::write_overrides(&p, &pairs).unwrap();
    assert_eq!(raw, fs::read_to_string(p.join(crate::config::OVERRIDES_FILE)).unwrap(),
        "相同语义必须产生相同字节");
    fs::remove_dir_all(&p).unwrap();
}

/// 覆盖链报告可读：trace 的层与来源由后端派生，写后立刻反映新事实。
#[test]
fn api_config_trace_is_machine_readable() {
    let st = api_state("trace");
    fs::write(st.root.join("blog.toml"), "title = \"基线\"\n").unwrap();
    let r = api::dispatch(&st, &api_req("GET", "/api/config"));
    assert_eq!(r.status, 200);
    assert!(r.body.contains("\"trace\":{\"layers\":["), "{}", r.body);
    assert!(r.body.contains("\"title\":\"blog.toml\""), "来源应指向 blog.toml: {}", r.body);

    let mut put = api_req("PUT", "/api/config");
    put.body = "{\"title\":\"覆盖后\"}".into();
    let r2 = api::dispatch(&st, &put);
    assert_eq!(r2.status, 200, "{}", r2.body);
    assert!(r2.body.contains("\"trace\":{\"layers\":["), "写后应给出新 trace: {}", r2.body);
    assert!(r2.body.contains("\"title\":\"ui-overrides.json\""), "来源应切到覆盖层: {}", r2.body);

    let r3 = api::dispatch(&st, &api_req("GET", "/api/config"));
    assert!(r3.body.contains("\"title\":\"ui-overrides.json\""), "GET 与 PUT 报告必须一致: {}", r3.body);
    let s = api::dispatch(&st, &api_req("GET", "/api/status"));
    assert!(s.body.contains("\"config_layers\":3") && s.body.contains("\"winner\":\"ui-overrides.json\""),
        "状态面也要反映真实覆盖链: {}", s.body);
    fs::remove_dir_all(&st.root).unwrap();
}

// ---- 内容写路径与发布门禁：501 收口后的契约 ----

fn api_body(method: &str, path: &str, body: &str) -> Request {
    let mut r = api_req(method, path);
    r.body = body.into();
    r
}

/// 写路径端到端：POST → GET → PUT → GET → DELETE，且每一步都以文件为事实来源（A14）。
#[test]
fn api_content_crud_roundtrip() {
    let st = api_state("content-crud");
    let create = api::dispatch(&st, &api_body("POST", "/api/content",
        "{\"title\":\"顶层视野\",\"slug\":\"Vision 2026\",\"date\":\"2026-12-23\",\"tags\":\"rust,博客\",\"body_md\":\"# 含\\\"引号\\\"\\n正文\"}"));
    assert_eq!(create.status, 200, "{}", create.body);
    assert!(create.body.contains("\"id\":\"vision-2026\""), "id 由文件名派生: {}", create.body);
    assert!(create.body.contains("\"draft\":true"), "新建默认草稿: {}", create.body);
    let file = st.root.join("posts/2026-12-23-vision-2026.md");
    assert!(file.is_file(), "必须真实落盘: {}", file.display());
    let raw = fs::read_to_string(&file).unwrap();
    assert!(raw.starts_with("+++\n") && raw.contains("\"博客\"") && raw.contains("draft = true"),
        "frontmatter 应可读且 roundtrip: {}", raw);

    let one = api::dispatch(&st, &api_req("GET", "/api/content/vision-2026"));
    assert_eq!(one.status, 200, "{}", one.body);
    assert!(one.body.contains("顶层视野") && one.body.contains("引号") && one.body.contains("博客"));

    let put = api::dispatch(&st, &api_body("PUT", "/api/content/vision-2026",
        "{\"title\":\"改后的标题\",\"draft\":\"false\",\"body_md\":\"## 新正文\\n含换行\"}"));
    assert_eq!(put.status, 200, "{}", put.body);
    assert!(put.body.contains("改后的标题") && put.body.contains("\"draft\":false"));
    assert!(put.body.contains("2026-12-23") && put.body.contains("rust"),
        "未给出的字段保留原值（A20 字段级覆盖）: {}", put.body);
    let raw2 = fs::read_to_string(&file).unwrap();
    assert!(raw2.contains("## 新正文") && !raw2.contains("顶层视野"), "正文与标题已替换: {}", raw2);
    assert!(file.is_file(), "id 稳定，文件名不随 date 变化");

    let list = api::dispatch(&st, &api_req("GET", "/api/content"));
    assert!(list.body.contains("\"id\":\"vision-2026\"") && list.body.contains("改后的标题"));

    let del = api::dispatch(&st, &api_req("DELETE", "/api/content/vision-2026"));
    assert_eq!(del.status, 200, "{}", del.body);
    assert!(del.body.contains("\"deleted\":true"));
    assert!(!file.exists(), "删除后文件必须消失");
    let gone = api::dispatch(&st, &api_req("GET", "/api/content/vision-2026"));
    assert_eq!(gone.status, 404);
    fs::remove_dir_all(&st.root).unwrap();
}

/// A18：输入错误给 400 且文案可行动；冲突 409、不存在 404；坏输入绝不落盘。
#[test]
fn api_content_bad_inputs_are_actionable() {
    let st = api_state("content-bad");
    let r = api::dispatch(&st, &api_body("POST", "/api/content", "{\"unknown\":\"x\"}"));
    assert_eq!(r.status, 400);
    assert!(r.body.contains("白名单"), "{}", r.body);
    assert_eq!(api::dispatch(&st, &api_body("POST", "/api/content", "{\"title\":\"\"}")).status, 400);
    let bad_date = api::dispatch(&st, &api_body("POST", "/api/content",
        "{\"title\":\"x\",\"date\":\"2026-13-40\"}"));
    assert_eq!(bad_date.status, 400);
    assert!(bad_date.body.contains("date"), "{}", bad_date.body);
    assert_eq!(api::dispatch(&st, &api_body("POST", "/api/content",
        "{\"title\":\"x\",\"draft\":\"yes\"}")).status, 400);
    assert_eq!(api::dispatch(&st, &api_body("POST", "/api/content", "{\"title\":7}")).status, 400,
        "扁平格式的值一律字符串");
    let leaked = fs::read_dir(st.root.join("posts")).ok()
        .map(|rd| rd.flatten()
            .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("md")).count())
        .unwrap_or(0);
    assert_eq!(leaked, 0, "坏输入不应产生文章文件");

    let ok = api::dispatch(&st, &api_body("POST", "/api/content", "{\"title\":\"x\",\"slug\":\"dup\"}"));
    assert_eq!(ok.status, 200, "{}", ok.body);
    let dup = api::dispatch(&st, &api_body("POST", "/api/content", "{\"title\":\"y\",\"slug\":\"dup\"}"));
    assert_eq!(dup.status, 409, "{}", dup.body);
    let ren = api::dispatch(&st, &api_body("PUT", "/api/content/dup", "{\"slug\":\"rename\"}"));
    assert_eq!(ren.status, 400);
    assert!(ren.body.contains("id 由文件名派生"), "{}", ren.body);
    assert_eq!(api::dispatch(&st, &api_req("DELETE", "/api/content/nope")).status, 404);
    fs::remove_dir_all(&st.root).unwrap();
}

/// 501 只在"适配器未注册"时出现（A18）；四个已声明写路径全部收口，不再返回待落地。
#[test]
fn api_publish_501_is_only_for_unregistered_adapters() {
    let st = api_state("publish-501");
    let r = api::dispatch(&st, &api_body("POST", "/api/publish", "{\"target\":\"github-pages\"}"));
    assert_eq!(r.status, 501, "{}", r.body);
    assert!(r.body.contains("待落地"), "{}", r.body);
    assert_eq!(api::dispatch(&st, &api_body("POST", "/api/publish", "{\"bogus\":\"x\"}")).status, 400);

    let c = api::dispatch(&st, &api_body("POST", "/api/content", "{\"title\":\"收口\"}"));
    assert_ne!(c.status, 501, "{}", c.body);
    assert_eq!(api::dispatch(&st, &api_body("PUT", "/api/content/nope", "{\"title\":\"改\"}")).status, 404);
    assert_eq!(api::dispatch(&st, &api_req("DELETE", "/api/content/nope")).status, 404);
    let p = api::dispatch(&st, &api_body("POST", "/api/publish", "{\"target\":\"dist\"}"));
    assert_ne!(p.status, 501, "发布门禁应给出真实判定而非待落地: {}", p.body);
    fs::remove_dir_all(&st.root).unwrap();
}

/// A21 / E7 契约先行：远程目标由注册表注册；已注册目标不再是 501，未注册仍是 501（A18）。
/// 这条测试在实现之前先红，把「谁算系统欠账」钉死，再让实现与文档复述事实。
#[test]
fn api_publish_remote_target_contract() {
    let st = api_state("e7-contract");
    let root = st.root.clone();
    let reg = root.join("publish-targets.toml");

    // 1) 注册表缺省：远程目标 = 未注册适配器 = 系统欠账，结构化 501「待落地」
    let far = api::dispatch(&st, &api_body("POST", "/api/publish", "{\"target\":\"remote-x\"}"));
    assert_eq!(far.status, 501, "{}", far.body);
    assert!(far.body.contains("待落地"), "{}", far.body);

    // 2) 注册 command 适配器后，目标已注册：无论后续门禁结果如何，都绝不能再是 501
    fs::write(&reg, "contract_version = \"1\"\n\
        [targets.remote-x]\nadapter = \"command\"\ncommand = \"python\"\nargs = [\"-c\", \"pass\"]\n").unwrap();
    let r = api::dispatch(&st, &api_body("POST", "/api/publish",
        "{\"target\":\"remote-x\",\"base_url\":\"https://example.com\"}"));
    assert_ne!(r.status, 501, "已注册远程目标不得再显示待落地: {}", r.body);
    assert!(!r.body.contains("待落地"), "{}", r.body);

    // 3) 契约版本不兼容属于发现阶段的配置错误（409 可行动），不是"还没做"
    fs::write(&reg, "contract_version = \"2\"\n\
        [targets.remote-x]\nadapter = \"command\"\ncommand = \"python\"\n").unwrap();
    let v = api::dispatch(&st, &api_body("POST", "/api/publish", "{\"target\":\"remote-x\"}"));
    assert_eq!(v.status, 409, "{}", v.body);
    assert!(v.body.contains("契约版本"), "{}", v.body);

    // 4) 未注册目标与坏字段的信任含义不被这次落地合并
    fs::remove_file(&reg).unwrap();
    assert_eq!(api::dispatch(&st, &api_body("POST", "/api/publish", "{\"target\":\"remote-x\"}")).status, 501);
    assert_eq!(api::dispatch(&st, &api_body("POST", "/api/publish", "{\"bogus\":\"x\"}")).status, 400);
    fs::remove_dir_all(&root).unwrap();
}
