//! CLI 集成测试：在独立临时目录里跑真实二进制，验证"构建是纯函数 + 门禁有约束力"。
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn project_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn sandbox(tag: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("mb-cli-{}-{}", std::process::id(), tag));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

fn copy_dir(src: &Path, dst: &Path) {
    if !src.exists() { return; }
    fs::create_dir_all(dst).unwrap();
    for e in fs::read_dir(src).unwrap().flatten() {
        let p = e.path();
        let q = dst.join(e.file_name());
        if p.is_dir() { copy_dir(&p, &q); } else { fs::copy(&p, &q).unwrap(); }
    }
}

fn setup(tag: &str) -> PathBuf {
    let p = sandbox(tag);
    let r = project_root();
    for d in ["templates", "static", "posts", "i18n", "themes", "control"] {
        copy_dir(&r.join(d), &p.join(d));
    }
    fs::copy(r.join("blog.toml"), p.join("blog.toml")).unwrap();
    fs::copy(r.join("Cargo.toml"), p.join("Cargo.toml")).unwrap();
    p
}

fn run(p: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_markblog"))
        .current_dir(p)
        .args(args)
        .output()
        .unwrap()
}

fn field(text: &str, key: &str) -> Option<String> {
    let pat = format!("\"{}\":\"", key);
    let s = text.find(&pat)? + pat.len();
    let e = text[s..].find('"')? + s;
    Some(text[s..e].to_string())
}

fn snapshot(dir: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(d: &Path, prefix: &str, out: &mut Vec<(String, Vec<u8>)>) {
        for e in fs::read_dir(d).unwrap().flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            let rel = if prefix.is_empty() { name } else { format!("{}/{}", prefix, name) };
            if p.is_dir() { walk(&p, &rel, out); }
            else { out.push((rel, fs::read(&p).unwrap())); }
        }
    }
    let mut v = Vec::new();
    walk(dir, "", &mut v);
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

#[test]
fn build_and_verify_share_one_digest() {
    let p = setup("digest");
    let b = run(&p, &["build", "--base-url", "https://example.com", "--json"]);
    assert!(b.status.success(), "{}", String::from_utf8_lossy(&b.stderr));
    let out = String::from_utf8_lossy(&b.stdout);
    let build_digest = field(&out, "digest").expect("build 报告应含 digest");

    let v = run(&p, &["verify", "--base-url", "https://example.com"]);
    assert!(v.status.success(), "{}", String::from_utf8_lossy(&v.stderr));
    let verify_digest = field(&String::from_utf8_lossy(&v.stdout), "digest").unwrap();
    assert_eq!(build_digest, verify_digest, "构建与部署前校验必须指向同一份内容");

    // 不带 --base-url 的严格校验：产物是上线态，与 blog.toml 的 localhost 不匹配
    let bad = run(&p, &["verify"]);
    assert!(!bad.status.success(), "产物与部署地址不匹配时应被拦住");
    fs::remove_dir_all(&p).unwrap();
}

#[test]
fn incremental_hits_and_invalidates() {
    let p = setup("incr");
    let a = run(&p, &["build", "--base-url", "https://example.com", "--json"]);
    assert!(a.status.success());
    assert!(!String::from_utf8_lossy(&a.stdout).contains("\"incremental_hit\":true"));

    let b = run(&p, &["build", "--base-url", "https://example.com", "--json"]);
    assert!(String::from_utf8_lossy(&b.stdout).contains("\"incremental_hit\":true"),
        "输入与产物都没变，第二次应命中增量");

    // 触碰一个输入文件：mtime 变化必须让缓存失效（即使内容相同）
    let post = p.join("posts/2026-12-22-why-static.md");
    let content = fs::read(&post).unwrap();
    fs::write(&post, &content).unwrap();
    let c = run(&p, &["build", "--base-url", "https://example.com", "--json"]);
    assert!(!String::from_utf8_lossy(&c.stdout).contains("\"incremental_hit\":true"),
        "输入元数据变了不该命中缓存");
    fs::remove_dir_all(&p).unwrap();
}

#[test]
fn bad_input_never_touches_dist() {
    let p = setup("atomic");
    assert!(run(&p, &["build", "--base-url", "https://example.com"]).status.success());
    let before = snapshot(&p.join("dist"));

    fs::write(p.join("posts/2099-01-01-broken.md"), b"# no frontmatter\n").unwrap();
    let bad = run(&p, &["build", "--base-url", "https://example.com"]);
    assert!(!bad.status.success(), "坏 frontmatter 必须 fail fast");
    assert!(String::from_utf8_lossy(&bad.stderr).contains("2099-01-01-broken.md"),
        "报错须带完整路径");
    assert_eq!(snapshot(&p.join("dist")), before, "失败后产物必须逐字节不变");
    fs::remove_dir_all(&p).unwrap();
}

#[test]
fn crash_recovery_restores_the_only_backup() {
    let p = setup("crash");
    assert!(run(&p, &["build", "--base-url", "https://example.com"]).status.success());
    let before = snapshot(&p.join("dist"));
    // 模拟：dist -> dist.old 成功，staging -> dist 之前进程被杀
    fs::rename(p.join("dist"), p.join("dist.old")).unwrap();
    assert!(!p.join("dist").exists());

    let b = run(&p, &["build", "--base-url", "https://example.com", "--no-incremental"]);
    assert!(b.status.success(), "{}", String::from_utf8_lossy(&b.stderr));
    assert!(p.join("dist").exists(), "崩溃恢复后产物目录必须存在");
    assert!(!p.join("dist.old").exists(), "备份目录应被回收");
    assert_eq!(snapshot(&p.join("dist")), before, "恢复后的产物与上次成功构建一致");
    fs::remove_dir_all(&p).unwrap();
}

#[test]
fn theme_and_language_switch_changes_output() {
    let p = setup("theme");
    let cfg = p.join("blog.toml");
    // 先去掉原来的 language 行避免 TOML 重复键，再追加新配置
    let text = fs::read_to_string(&cfg).unwrap();
    let mut text = text.lines().filter(|l| !l.starts_with("language =") && !l.starts_with("theme ="))
        .collect::<Vec<_>>().join("\n");
    text.push_str("\ntheme = \"compact\"\nlanguage = \"en\"\n");
    fs::write(&cfg, text).unwrap();

    let b = run(&p, &["build", "--json"]);
    assert!(b.status.success(), "{}", String::from_utf8_lossy(&b.stderr));
    let index = fs::read_to_string(p.join("dist/index.html")).unwrap();
    assert!(index.contains("Latest posts"), "英文 i18n 应生效");
    assert!(index.contains("body class=\"compact\""), "主题模板应覆盖默认模板");
    assert!(String::from_utf8_lossy(&b.stdout).contains("\"theme\":\"compact\""));
    fs::remove_dir_all(&p).unwrap();
}

#[test]
fn verify_default_is_strict_on_local_artifacts() {
    let p = setup("strict");
    assert!(run(&p, &["build"]).status.success());
    let v = run(&p, &["verify"]);
    assert!(!v.status.success(), "默认严格模式必须拦住本地地址产物");
    let soft = run(&p, &["verify", "--no-strict"]);
    assert!(soft.status.success(), "--no-strict 允许预览态自检");
    fs::remove_dir_all(&p).unwrap();
}

#[test]
fn subpath_base_url_prefixes_every_site_link() {
    let p = setup("subpath");
    let base = "https://example.com/blog";
    assert!(run(&p, &["build", "--base-url", base, "--no-incremental"]).status.success());
    let html = fs::read_to_string(p.join("dist/index.html")).unwrap();
    assert!(html.contains("href=\"/blog/posts/why-static.html\""), "文章链接要带子路径前缀");
    assert!(html.contains("href=\"/blog/static/style.css\""), "静态资源要带子路径前缀");
    assert!(html.contains("data-base=\"/blog\""), "搜索脚本要拿到 base_path");
    assert!(html.contains("href=\"/blog/archive/\""), "导航要带子路径前缀");
    assert!(!html.contains("href=\"/posts/"), "不允许出现不带前缀的站内链接");
    // 指向站根的裸 "/" 也不允许残留（会被解析到域名根）
    assert!(!html.contains("href=\"/\""), "根链接必须是 /blog/ 而非 /");

    let v = run(&p, &["verify", "--base-url", base]);
    let out = String::from_utf8_lossy(&v.stdout);
    assert!(v.status.success(), "子路径产物应通过 verify: {}", out);
    assert!(out.contains("\"ok\":true"));
    fs::remove_dir_all(&p).unwrap();
}

/// §6.2 兼容承诺：接缝抽象后，同一份输入在相同 base-url 下产出的 digest
/// 必须与 v0.1.0 的历史基线完全一致。这是可执行的回归断言，不是口号。
#[test]
fn v010_digest_is_preserved() {
    let p = setup("v010");
    let b = run(&p, &["build", "--base-url", "https://example.com", "--json"]);
    assert!(b.status.success(), "{}", String::from_utf8_lossy(&b.stderr));
    let digest = field(&String::from_utf8_lossy(&b.stdout), "digest").unwrap();
    assert_eq!(
        digest,
        "d06d4ef239722d21bcd99c931e82f8cc8f76a34025e6cd00f129b218397294c2",
        "v0.2.0 接缝抽象不得改变 v0.1.0 的产物字节"
    );
    fs::remove_dir_all(&p).unwrap();
}

fn http_raw(port: u16, method: &str, path: &str, body: &str) -> String {
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::time::Duration;
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let req = format!(
        "{} {} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
        method, path, body.len(), body
    );
    s.write_all(req.as_bytes()).unwrap();
    let mut out = Vec::new();
    s.read_to_end(&mut out).unwrap();
    String::from_utf8_lossy(&out).into_owned()
}

/// §8.1 API 契约 + G5/G7 三入口身份链：真实起后端服务，走 HTTP 验证统一响应，
/// 并断言 UI 触发的构建与 CLI 触发的构建产出同一 digest（A6）。
#[test]
fn api_server_wire_contract_and_shared_digest() {
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;
    use std::thread;
    use std::time::Duration;

    let p = setup("api-wire");
    let cli = run(&p, &["build", "--base-url", "https://example.com", "--json"]);
    assert!(cli.status.success());
    let cli_digest = field(&String::from_utf8_lossy(&cli.stdout), "digest").unwrap();

    let mut child = Command::new(env!("CARGO_BIN_EXE_markblog"))
        .current_dir(&p)
        .args(["api", "--port", "0"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    // 保留 stdout 句柄到进程结束：临时 BufReader 会在语句末 drop 并关闭管道，
    // 服务后续打印横幅时就会撞上"管道正在被关闭"，进而 reset 正在处理的连接。
    let mut banner_out = BufReader::new(child.stdout.take().unwrap());
    banner_out.read_line(&mut line).unwrap();
    let port: u16 = line.split("http://127.0.0.1:").nth(1).unwrap()
        .split('/').next().unwrap().parse().unwrap();

    let status = http_raw(port, "GET", "/api/status", "");
    assert!(status.starts_with("HTTP/1.1 200 OK"), "{}", status);
    assert!(status.contains("\"ok\":true"), "{}", status);
    assert!(status.contains(&cli_digest), "状态端点应报出当前产物身份: {}", status);
    assert!(status.contains("\"issues\":["), "统一响应缺 issues: {}", status);
    assert!(status.contains("\"warnings\":["), "统一响应缺 warnings: {}", status);

    let post = http_raw(port, "POST", "/api/builds",
        "{\"trigger\":\"ui\",\"base_url\":\"https://example.com\"}");
    assert!(post.starts_with("HTTP/1.1 202"), "{}", post);
    let id = field(&post, "id").expect("触发构建应返回任务 id");

    let mut done = String::new();
    for _ in 0..40 {
        done = http_raw(port, "GET", &format!("/api/builds/{}?since=0", id), "");
        if done.contains("\"state\":\"succeeded\"") || done.contains("\"state\":\"failed\"") {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    assert!(done.contains("\"state\":\"succeeded\""), "UI 构建应成功: {}", done);
    assert!(done.contains(&cli_digest), "UI 与 CLI 必须产出同一 digest: {}", done);
    assert!(done.contains("\"poll\":false"), "终态后应停止轮询: {}", done);
    assert!(done.contains("\"lines\":["), "轮询应带回日志增量: {}", done);

    let _ = child.kill();
    let _ = child.wait();
    fs::remove_dir_all(&p).unwrap();
}

/// §4.5 / A3 / A9：控制面前端由 api 服务以原生 ES modules 直出，
/// 且 /api/* 仍走统一 JSON 响应；路径穿越被拒。
#[test]
fn api_server_serves_control_plane_ui() {
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;

    let p = setup("api-ui");
    let mut child = Command::new(env!("CARGO_BIN_EXE_markblog"))
        .current_dir(&p)
        .args(["api", "--port", "0"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    // 保留 stdout 句柄到进程结束：临时 BufReader 会在语句末 drop 并关闭管道，
    // 服务后续打印横幅时就会撞上"管道正在被关闭"，进而 reset 正在处理的连接。
    let mut banner_out = BufReader::new(child.stdout.take().unwrap());
    banner_out.read_line(&mut line).unwrap();
    let port: u16 = line.split("http://127.0.0.1:").nth(1).unwrap()
        .split('/').next().unwrap().parse().unwrap();

    let home = http_raw(port, "GET", "/", "");
    assert!(home.starts_with("HTTP/1.1 200 OK"), "{}", home);
    assert!(home.contains("text/html; charset=utf-8"), "{}", home);
    assert!(home.contains("<!DOCTYPE html>") && home.contains("type=\"module\""), "{}", home);
    assert!(!home.contains("{{version}}") && !home.contains("{{mode}}"), "占位符必须已注入: {}", home);

    let app = http_raw(port, "GET", "/app.js", "");
    assert!(app.starts_with("HTTP/1.1 200 OK") && app.contains("text/javascript"), "{}", app);
    assert!(app.contains("import "), "应为原生 ES modules: {}", app);

    let api = http_raw(port, "GET", "/api/status", "");
    assert!(api.contains("application/json") && api.contains("\"ok\":"), "API 仍为 JSON: {}", api);
    let bad = http_raw(port, "GET", "/../Cargo.toml", "");
    assert!(bad.starts_with("HTTP/1.1 404") && bad.contains("\"ok\":false"), "{}", bad);

    let _ = child.kill();
    let _ = child.wait();
    fs::remove_dir_all(&p).unwrap();
}

/// A9 / R3：控制面资产绝不进入产物目录。这是"状态不扩散到产物面"的可执行断言。
#[test]
fn control_assets_never_enter_dist() {
    fn walk(d: &Path, out: &mut Vec<std::path::PathBuf>) {
        for e in fs::read_dir(d).unwrap().flatten() {
            if e.path().is_dir() { walk(&e.path(), out); } else { out.push(e.path()); }
        }
    }
    let p = setup("ui-dist");
    let b = run(&p, &["build", "--base-url", "https://example.com", "--json"]);
    assert!(b.status.success(), "{}", String::from_utf8_lossy(&b.stderr));
    let mut files = Vec::new();
    walk(&p.join("dist"), &mut files);
    for f in &files {
        let name = f.file_name().unwrap().to_string_lossy().to_string();
        assert!(!matches!(name.as_str(), "app.js" | "api.js" | "views.js" | "control" | "index.js"),
            "产物内出现控制面资产: {:?}", f);
        let text = fs::read_to_string(f).unwrap_or_default();
        assert!(!text.contains("markblog 控制面") && !text.contains("src=\"/app.js\""),
            "产物内混入控制面代码: {:?}", f);
    }
    fs::remove_dir_all(&p).unwrap();
}

/// 「预览 → preview/」弹出链路：预览产物必须有真实 HTTP 出口，
/// 站内链接与 /preview 前缀一致，且出口只读、防穿越（R3/A9）。
#[test]
fn preview_popup_serves_generated_site_over_http() {
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;

    let p = setup("preview-pop");
    let mut child = Command::new(env!("CARGO_BIN_EXE_markblog"))
        .current_dir(&p)
        .args(["api", "--port", "0"])
        .stdout(Stdio::piped())
        .spawn().unwrap();
    let mut line = String::new();
    // 保留 stdout 句柄到进程结束：临时 BufReader 会在语句末 drop 并关闭管道，
    // 服务后续打印横幅时就会撞上"管道正在被关闭"，进而 reset 正在处理的连接。
    let mut banner_out = BufReader::new(child.stdout.take().unwrap());
    banner_out.read_line(&mut line).unwrap();
    let port: u16 = line.split("http://127.0.0.1:").nth(1).unwrap()
        .split('/').next().unwrap().parse().unwrap();
    // 与控制面同源的 base_url，令 base_path=/preview（与前端 location.origin + '/preview' 一致）
    let base = format!("http://127.0.0.1:{}/preview", port);
    let b = run(&p, &["build", "--base-url", &base, "--out-dir", "preview", "--drafts"]);
    assert!(b.status.success(), "{}", String::from_utf8_lossy(&b.stderr));
    let index = fs::read_to_string(p.join("preview/index.html")).unwrap();
    assert!(index.contains("/preview/"), "预览产物站内链接必须带 base_path 前缀");

    let home = http_raw(port, "GET", "/preview/", "");
    assert!(home.starts_with("HTTP/1.1 200 OK") && home.contains("text/html; charset=utf-8"), "{}", home);
    assert!(home.contains("<!DOCTYPE html>"), "应直出真实站点首页: {}", home);
    assert!(home.contains("/preview/"), "首页链接应指向 /preview/: {}", home);

    let css = http_raw(port, "GET", "/preview/static/style.css", "");
    assert!(css.starts_with("HTTP/1.1 200 OK") && css.contains("text/css"), "{}", css);

    for bad in ["/preview/../blog.toml", "/preview/nope.html", "/previewx/index.html"] {
        let r = http_raw(port, "GET", bad, "");
        assert!(r.starts_with("HTTP/1.1 404"), "{} 应被拒绝: {}", bad, r);
    }
    // 预览出口只读：写方法不因静态路由被放行
    let post = http_raw(port, "POST", "/preview/index.html", "");
    assert!(post.starts_with("HTTP/1.1 404") || post.starts_with("HTTP/1.1 405"),
        "预览出口必须只读: {}", post);

    let _ = child.kill();
    let _ = child.wait();
    fs::remove_dir_all(&p).unwrap();
}

/// header 与 body 分两个 TCP 包到达时，POST 参数不得静默丢失。
/// 回归：旧版 handle_conn 只做一次 read，预览请求会退化成"默认参数构建到 dist/"。
#[test]
fn split_post_keeps_preview_params_and_never_touches_dist() {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpStream;
    use std::process::Stdio;
    use std::time::Duration;

    let p = setup("split-post");
    let cli = run(&p, &["build", "--base-url", "https://example.com", "--json"]);
    assert!(cli.status.success());
    let before = field(&String::from_utf8_lossy(&cli.stdout), "digest").unwrap();

    let mut child = Command::new(env!("CARGO_BIN_EXE_markblog"))
        .current_dir(&p)
        .args(["api", "--port", "0"])
        .stdout(Stdio::piped())
        .spawn().unwrap();
    let mut line = String::new();
    let mut banner_out = BufReader::new(child.stdout.take().unwrap());
    banner_out.read_line(&mut line).unwrap();
    let port: u16 = line.split("http://127.0.0.1:").nth(1).unwrap()
        .split('/').next().unwrap().parse().unwrap();

    let body = format!(
        "{{\"trigger\":\"ui\",\"out_dir\":\"preview\",\"drafts\":true,\"base_url\":\"http://127.0.0.1:{}/preview\"}}",
        port);
    let head = format!(
        "POST /api/builds HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
        body.len());
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    s.write_all(head.as_bytes()).unwrap();
    s.flush().unwrap();
    std::thread::sleep(Duration::from_millis(40)); // 强制 header / body 分包
    s.write_all(body.as_bytes()).unwrap();
    let mut raw = Vec::new();
    s.read_to_end(&mut raw).unwrap();
    let out = String::from_utf8_lossy(&raw).into_owned();
    assert!(out.starts_with("HTTP/1.1 202"), "分包 POST 应成功: {}", out);
    let id = field(&out, "id").expect("应返回任务 id");

    let mut done = String::new();
    for _ in 0..40 {
        done = http_raw(port, "GET", &format!("/api/builds/{}?since=0", id), "");
        if done.contains("\"state\":\"succeeded\"") || done.contains("\"state\":\"failed\"") { break }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(done.contains("\"state\":\"succeeded\""), "预览任务应成功: {}", done);
    assert!(done.contains("\"preview_url\":\"/preview/\""), "终态须给出预览入口: {}", done);
    assert!(p.join("preview/index.html").is_file(), "预览产物应落在 preview/");
    let idx = fs::read_to_string(p.join("preview/index.html")).unwrap();
    assert!(idx.contains("/preview/"), "预览产物链接须带 base_path 前缀");

    let manifest = fs::read_to_string(p.join("dist/manifest.json")).unwrap();
    assert!(manifest.contains(&before), "分包 POST 不得污染 dist/: {}", manifest);

    let _ = child.kill();
    let _ = child.wait();
    fs::remove_dir_all(&p).unwrap();
}

/// v0.3.0 写路径出口：UI 覆盖层必须真实改变产物字节，而不只是 API 展示值。
/// 同时验证缓存键取覆盖链应用后的最终生效值：删掉覆盖层重建即回到基线（A17）。
#[test]
fn config_override_changes_built_output() {
    let p = setup("ov-build");
    let base = run(&p, &["build", "--base-url", "https://example.com", "--json"]);
    assert!(base.status.success(), "{}", String::from_utf8_lossy(&base.stderr));
    let d0 = field(&String::from_utf8_lossy(&base.stdout), "digest").unwrap();

    fs::write(p.join("ui-overrides.json"), "{\"title\":\"覆盖标题\"}").unwrap();
    let ov = run(&p, &["build", "--base-url", "https://example.com", "--json"]);
    assert!(ov.status.success(), "{}", String::from_utf8_lossy(&ov.stderr));
    let d1 = field(&String::from_utf8_lossy(&ov.stdout), "digest").unwrap();
    assert_ne!(d0, d1, "覆盖层必须真实改变产物字节");
    let idx = fs::read_to_string(p.join("dist/index.html")).unwrap();
    assert!(idx.contains("覆盖标题"), "产物首页应体现覆盖值");

    let vr = run(&p, &["verify", "--base-url", "https://example.com"]);
    assert!(vr.status.success(), "{}", String::from_utf8_lossy(&vr.stderr));
    assert!(String::from_utf8_lossy(&vr.stdout).contains(&d1), "verify 与 build 必须同一 digest");

    fs::remove_file(p.join("ui-overrides.json")).unwrap();
    let back = run(&p, &["build", "--base-url", "https://example.com", "--json"]);
    assert!(back.status.success(), "{}", String::from_utf8_lossy(&back.stderr));
    let d2 = field(&String::from_utf8_lossy(&back.stdout), "digest").unwrap();
    assert_eq!(d0, d2, "覆盖层消失后产物应回到基线（缓存键取最终生效值）");
    fs::remove_dir_all(&p).unwrap();
}

/// 优先级契约（A19）：覆盖链 default → blog.toml → ui-overrides.json → CLI --base-url。
/// 先用测试把行为锁住，再由文档复述：CLI 是最后叠加的临时覆盖，不落文件、
/// 不改变覆盖链展示，只影响最终生效值、产物身份与缓存键（A17 / A14）。
/// 回归防线：把 set_base_url 挪到 Config::load 之前、或让覆盖层反向压过 CLI，此测试立刻红。
#[test]
fn cli_base_url_wins_over_ui_override_layer() {
    let p = setup("cli-wins");
    fs::write(p.join("ui-overrides.json"), "{\"base_url\":\"https://ui.example.com/blog\"}").unwrap();

    let cli = run(&p, &["build", "--base-url", "https://cli.example.com", "--json"]);
    assert!(cli.status.success(), "{}", String::from_utf8_lossy(&cli.stderr));
    let d_cli = field(&String::from_utf8_lossy(&cli.stdout), "digest").unwrap();
    let manifest = fs::read_to_string(p.join("dist/manifest.json")).unwrap();
    assert!(manifest.contains("https://cli.example.com"), "CLI 覆盖必须胜出: {}", manifest);
    assert!(!manifest.contains("ui.example.com"), "UI 层不得反向压过 CLI: {}", manifest);
    let idx = fs::read_to_string(p.join("dist/index.html")).unwrap();
    assert!(!idx.contains("/blog/"), "UI 层的 base_path 不得渗透进产物");

    // 缓存键取"最终生效值"：相同 CLI 值重复构建必须命中增量，不被静态覆盖层带偏
    let again = run(&p, &["build", "--base-url", "https://cli.example.com", "--json"]);
    assert!(again.status.success(), "{}", String::from_utf8_lossy(&again.stderr));
    assert!(String::from_utf8_lossy(&again.stdout).contains("\"incremental_hit\":true"),
        "缓存键应以最终生效值为准: {}", String::from_utf8_lossy(&again.stdout));

    // 拿掉 CLI 覆盖，UI 覆盖层才成为胜出层：base_path=/blog 前缀进入产物
    let ui = run(&p, &["build", "--json"]);
    assert!(ui.status.success(), "{}", String::from_utf8_lossy(&ui.stderr));
    let d_ui = field(&String::from_utf8_lossy(&ui.stdout), "digest").unwrap();
    assert_ne!(d_cli, d_ui, "两种最终生效值必须产生不同产物身份");
    let manifest2 = fs::read_to_string(p.join("dist/manifest.json")).unwrap();
    assert!(manifest2.contains("https://ui.example.com/blog"), "UI 层应生效: {}", manifest2);
    let idx2 = fs::read_to_string(p.join("dist/index.html")).unwrap();
    assert!(idx2.contains("/blog/"), "子路径部署语义应生效");

    // verify 与 build 共用同一优先级：Config::load 后再 set_base_url
    let vr_ui = run(&p, &["verify"]);
    assert!(vr_ui.status.success(), "{}", String::from_utf8_lossy(&vr_ui.stderr));
    assert!(String::from_utf8_lossy(&vr_ui.stdout).contains(&d_ui), "verify 与 UI 产物同一 digest");
    let back = run(&p, &["build", "--base-url", "https://cli.example.com", "--json"]);
    assert!(back.status.success(), "{}", String::from_utf8_lossy(&back.stderr));
    let vr_cli = run(&p, &["verify", "--base-url", "https://cli.example.com"]);
    assert!(vr_cli.status.success(), "{}", String::from_utf8_lossy(&vr_cli.stderr));
    assert!(String::from_utf8_lossy(&vr_cli.stdout).contains(&d_cli), "verify 与 CLI 产物同一 digest");
    fs::remove_dir_all(&p).unwrap();
}

/// 内容写路径与发布门禁的 HTTP 端到端：真实服务 + 真实产物。
/// 验证 501 收口、写后可读、发布严格 verify 不通过绝不复制、发布身份链与构建一致。
#[test]
fn content_write_and_publish_over_wire() {
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;

    let p = setup("write-wire");
    let cli = run(&p, &["build", "--base-url", "https://example.com", "--json"]);
    assert!(cli.status.success(), "{}", String::from_utf8_lossy(&cli.stderr));
    let digest = field(&String::from_utf8_lossy(&cli.stdout), "digest").unwrap();

    let mut child = Command::new(env!("CARGO_BIN_EXE_markblog"))
        .current_dir(&p)
        .args(["api", "--port", "0"])
        .stdout(Stdio::piped())
        .spawn().unwrap();
    let mut line = String::new();
    let mut banner_out = BufReader::new(child.stdout.take().unwrap());
    banner_out.read_line(&mut line).unwrap();
    let port: u16 = line.split("http://127.0.0.1:").nth(1).unwrap()
        .split('/').next().unwrap().parse().unwrap();

    let c = http_raw(port, "POST", "/api/content",
        "{\"title\":\"HTTP 草稿\",\"slug\":\"wire-post\",\"date\":\"2026-12-23\",\"tags\":\"rust\"}");
    assert!(c.starts_with("HTTP/1.1 200"), "{}", c);
    assert!(c.contains("\"id\":\"wire-post\""), "{}", c);
    let g = http_raw(port, "GET", "/api/content/wire-post", "");
    assert!(g.starts_with("HTTP/1.1 200") && g.contains("HTTP 草稿"), "{}", g);
    let u = http_raw(port, "PUT", "/api/content/wire-post", "{\"title\":\"已改\",\"draft\":\"false\"}");
    assert!(u.starts_with("HTTP/1.1 200") && u.contains("已改"), "{}", u);
    let d = http_raw(port, "DELETE", "/api/content/wire-post", "");
    assert!(d.starts_with("HTTP/1.1 200") && d.contains("\"deleted\":true"), "{}", d);
    let gone = http_raw(port, "GET", "/api/content/wire-post", "");
    assert!(gone.starts_with("HTTP/1.1 404"), "{}", gone);
    let bad = http_raw(port, "POST", "/api/content", "{\"title\":\"\"}");
    assert!(bad.starts_with("HTTP/1.1 400"), "{}", bad);
    assert!(p.join("posts/2026-12-23-wire-post.md").exists() == false, "删除后文件应消失");

    // 发布：严格 verify 通过才调用本地目录复制适配器
    let pubr = http_raw(port, "POST", "/api/publish", "{\"target\":\"dist\"}");
    assert!(pubr.starts_with("HTTP/1.1 200"), "{}", pubr);
    assert!(pubr.contains("\"adapter\":\"local-copy\""), "{}", pubr);
    assert!(pubr.contains(&digest), "发布身份必须等于构建 digest: {}", pubr);
    assert!(p.join("publish/dist/index.html").is_file(), "发布目录应含产物");
    assert_eq!(fs::read(p.join("publish/dist/index.html")).unwrap(),
        fs::read(p.join("dist/index.html")).unwrap(), "发布目录应与候选产物逐字节一致");

    // 篡改候选产物 → verify 不通过 → 409，且不触碰已发布目录
    let before = fs::read(p.join("publish/dist/index.html")).unwrap();
    fs::write(p.join("dist/index.html"), "tampered").unwrap();
    let refused = http_raw(port, "POST", "/api/publish", "{\"target\":\"dist\"}");
    assert!(refused.starts_with("HTTP/1.1 409"), "{}", refused);
    assert_eq!(fs::read(p.join("publish/dist/index.html")).unwrap(), before,
        "verify 不通过绝不复制任何文件");

    // 未注册适配器仍保留结构化 501（A18）
    let far = http_raw(port, "POST", "/api/publish", "{\"target\":\"github-pages\"}");
    assert!(far.starts_with("HTTP/1.1 501"), "{}", far);
    assert!(far.contains("待落地"), "{}", far);

    let _ = child.kill();
    let _ = child.wait();
    fs::remove_dir_all(&p).unwrap();
}

/// A21 / E7 远程发布目标端到端：注册表 + command 适配器 + 真实服务 + 真实产物 + 真实子进程。
/// 断言身份链、门禁先后顺序、凭据隔离与 501/400/409/502 的责任归属。
#[test]
fn remote_publish_adapter_over_wire() {
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;

    let p = setup("e7-remote");
    let cli = run(&p, &["build", "--base-url", "https://example.com", "--json"]);
    assert!(cli.status.success(), "{}", String::from_utf8_lossy(&cli.stderr));
    let digest = field(&String::from_utf8_lossy(&cli.stdout), "digest").unwrap();

    // fake 远程上传：只记录收到的 argv 与注入的环境变量，不联网
    fs::write(p.join("fake_upload.py"), r#"import os, sys, pathlib
root = pathlib.Path(__file__).parent
(root / 'upload-receipt.txt').write_text(
    '\n'.join(sys.argv[1:]) + '\nTOKEN=' + os.environ.get('MARKBLOG_PUBLISH_REMOTE_X_TOKEN', ''),
    encoding='utf-8')
"#).unwrap();
    let registry = "contract_version = \"1\"\n\
[targets.remote-x]\nadapter = \"command\"\ncommand = \"python\"\n\
args = [\"fake_upload.py\", \"{dir}\", \"{base_url}\", \"{digest}\", \"{target}\", \"{files}\", \"{links}\"]\n\
[targets.failing]\nadapter = \"command\"\ncommand = \"python\"\nargs = [\"-c\", \"import sys; sys.exit(7)\"]\n";
    fs::write(p.join("publish-targets.toml"), registry).unwrap();

    // panic 时也要回收长驻服务，否则遗留进程持有 stdout 会把测试流水线挂住（A14 同理）
    struct KillOnDrop(std::process::Child);
    impl Drop for KillOnDrop {
        fn drop(&mut self) { let _ = self.0.kill(); let _ = self.0.wait(); }
    }
    let mut child = KillOnDrop(Command::new(env!("CARGO_BIN_EXE_markblog"))
        .current_dir(&p)
        .env("MARKBLOG_PUBLISH_REMOTE_X_TOKEN", "SECRET-SENTINEL")
        .args(["api", "--port", "0"])
        .stdout(Stdio::piped())
        .spawn().unwrap());
    let mut line = String::new();
    let mut banner = BufReader::new(child.0.stdout.take().unwrap());
    banner.read_line(&mut line).unwrap();
    let port: u16 = line.split("http://127.0.0.1:").nth(1).unwrap()
        .split('/').next().unwrap().parse().unwrap();

    // 1) 已注册远程目标给出真实执行结果；响应含契约版本与产物身份，不含凭据
    let r = http_raw(port, "POST", "/api/publish", "{\"target\":\"remote-x\"}");
    assert!(r.starts_with("HTTP/1.1 200"), "{}", r);
    assert!(r.contains("\"adapter\":\"command\"") && r.contains("\"contract_version\":\"1\""), "{}", r);
    assert!(r.contains(&digest), "发布身份必须等于构建 digest: {}", r);
    assert!(!r.contains("SECRET-SENTINEL"), "凭据不得进入响应");
    let receipt = fs::read_to_string(p.join("upload-receipt.txt")).unwrap();
    assert!(receipt.contains(&digest) && receipt.contains("https://example.com"), "{}", receipt);
    assert!(receipt.contains("remote-x") && receipt.contains("TOKEN=SECRET-SENTINEL"),
        "凭据只走环境变量: {}", receipt);
    assert!(Path::new(receipt.lines().next().unwrap()).join("index.html").is_file(),
        "适配器收到的 {{dir}} 必须是候选产物目录: {}", receipt);

    // 2) 适配器自身失败 = 502（不是系统欠账、不是用户输入错误）
    let f = http_raw(port, "POST", "/api/publish", "{\"target\":\"failing\"}");
    assert!(f.starts_with("HTTP/1.1 502"), "{}", f);

    // 3) verify 不过 → 409 且绝不调用适配器（receipt 不变，dist 不被改动）
    let before = fs::read(p.join("upload-receipt.txt")).unwrap();
    let original = fs::read(p.join("dist/index.html")).unwrap();
    fs::write(p.join("dist/index.html"), "tampered").unwrap();
    let bad = http_raw(port, "POST", "/api/publish", "{\"target\":\"remote-x\"}");
    assert!(bad.starts_with("HTTP/1.1 409"), "{}", bad);
    assert_eq!(fs::read(p.join("upload-receipt.txt")).unwrap(), before,
        "门禁不过绝不调用适配器");
    fs::write(p.join("dist/index.html"), original).unwrap();

    // 4) 契约版本不兼容 → 409 可行动，不是 501
    fs::write(p.join("publish-targets.toml"), "contract_version = \"2\"\n").unwrap();
    let v = http_raw(port, "POST", "/api/publish", "{\"target\":\"remote-x\"}");
    assert!(v.starts_with("HTTP/1.1 409") && v.contains("契约版本"), "{}", v);

    // 5) 恢复有效注册表后，未注册目标仍是结构化 501；坏字段仍是 400（A18 不破）
    fs::write(p.join("publish-targets.toml"), registry).unwrap();
    let no = http_raw(port, "POST", "/api/publish", "{\"target\":\"github-pages\"}");
    assert!(no.starts_with("HTTP/1.1 501") && no.contains("待落地"), "{}", no);
    assert!(http_raw(port, "POST", "/api/publish", "{\"bogus\":\"x\"}").starts_with("HTTP/1.1 400"));

    drop(child);
    fs::remove_dir_all(&p).unwrap();
}
