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
    for d in ["templates", "static", "posts", "i18n", "themes"] {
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
