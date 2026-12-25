//! CLI 集成测试：在独立临时目录里跑真实二进制，验证"纯 CLI + 构建是纯函数 + 门禁有约束力"。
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

/// 测试夹具：与真实博客 `posts/` 解耦的 v0.1.0 输入快照（digest 兼容基线在这里锁定）。
fn setup(tag: &str) -> PathBuf {
    let p = sandbox(tag);
    let r = project_root();
    let fixture = r.join("tests/fixtures/v010-site");
    for d in ["templates", "static", "posts", "i18n"] {
        copy_dir(&fixture.join(d), &p.join(d));
    }
    copy_dir(&r.join("themes"), &p.join("themes"));
    fs::copy(fixture.join("blog.toml"), p.join("blog.toml")).unwrap();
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

fn run_env(p: &Path, args: &[&str], envs: &[(&str, &str)]) -> Output {
    let mut c = Command::new(env!("CARGO_BIN_EXE_markblog"));
    c.current_dir(p).args(args);
    for (k, v) in envs {
        c.env(k, v);
    }
    c.output().unwrap()
}

fn stdout(o: &Output) -> String { String::from_utf8_lossy(&o.stdout).into_owned() }
fn stderr(o: &Output) -> String { String::from_utf8_lossy(&o.stderr).into_owned() }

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
    assert!(b.status.success(), "{}", stderr(&b));
    let build_digest = field(&stdout(&b), "digest").expect("build 报告应含 digest");

    let v = run(&p, &["verify", "--base-url", "https://example.com"]);
    assert!(v.status.success(), "{}", stderr(&v));
    let verify_digest = field(&stdout(&v), "digest").unwrap();
    assert_eq!(build_digest, verify_digest, "构建与部署前校验必须指向同一份内容");

    let bad = run(&p, &["verify"]);
    assert!(!bad.status.success(), "产物与部署地址不匹配时应被拦住");
    assert_eq!(bad.status.code(), Some(3), "verify 失败应为前置条件退出码 3");
    fs::remove_dir_all(&p).unwrap();
}

#[test]
fn incremental_hits_and_invalidates() {
    let p = setup("incr");
    let a = run(&p, &["build", "--base-url", "https://example.com", "--json"]);
    assert!(a.status.success());
    assert!(!stdout(&a).contains("\"incremental_hit\":true"));

    let b = run(&p, &["build", "--base-url", "https://example.com", "--json"]);
    assert!(stdout(&b).contains("\"incremental_hit\":true"),
        "输入与产物都没变，第二次应命中增量");

    let post = p.join("posts/2026-12-22-why-static.md");
    let content = fs::read(&post).unwrap();
    fs::write(&post, &content).unwrap();
    let c = run(&p, &["build", "--base-url", "https://example.com", "--json"]);
    assert!(!stdout(&c).contains("\"incremental_hit\":true"),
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
    assert!(stderr(&bad).contains("2099-01-01-broken.md"), "报错须带完整路径");
    assert_eq!(snapshot(&p.join("dist")), before, "失败后产物必须逐字节不变");
    fs::remove_dir_all(&p).unwrap();
}

#[test]
fn crash_recovery_restores_the_only_backup() {
    let p = setup("crash");
    assert!(run(&p, &["build", "--base-url", "https://example.com"]).status.success());
    let before = snapshot(&p.join("dist"));
    fs::rename(p.join("dist"), p.join("dist.old")).unwrap();
    assert!(!p.join("dist").exists());

    let b = run(&p, &["build", "--base-url", "https://example.com", "--no-incremental"]);
    assert!(b.status.success(), "{}", stderr(&b));
    assert!(p.join("dist").exists(), "崩溃恢复后产物目录必须存在");
    assert!(!p.join("dist.old").exists(), "备份目录应被回收");
    assert_eq!(snapshot(&p.join("dist")), before, "恢复后的产物与上次成功构建一致");
    fs::remove_dir_all(&p).unwrap();
}

#[test]
fn theme_and_language_switch_changes_output() {
    let p = setup("theme");
    // 使用当前仓库静态资源（compact 主题需要新的 toc.js 等资源；fixture 静态仅用于旧 digest 锁定）
    copy_dir(&project_root().join("static"), &p.join("static"));
    let cfg = p.join("blog.toml");
    let text = fs::read_to_string(&cfg).unwrap();
    let mut text = text.lines().filter(|l| !l.starts_with("language =") && !l.starts_with("theme ="))
        .collect::<Vec<_>>().join("\n");
    text.push_str("\ntheme = \"compact\"\nlanguage = \"en\"\n");
    fs::write(&cfg, text).unwrap();

    let b = run(&p, &["build", "--json"]);
    assert!(b.status.success(), "{}", stderr(&b));
    let index = fs::read_to_string(p.join("dist/index.html")).unwrap();
    assert!(index.contains("Latest posts"), "英文 i18n 应生效");
    assert!(index.contains("body class=\"compact\""), "主题模板应覆盖默认模板");
    assert!(stdout(&b).contains("\"theme\":\"compact\""));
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
    assert!(!html.contains("href=\"/\""), "根链接必须是 /blog/ 而非 /");

    let v = run(&p, &["verify", "--base-url", base]);
    assert!(v.status.success(), "{}", stdout(&v));
    assert!(stdout(&v).contains("\"ok\":true"));
    fs::remove_dir_all(&p).unwrap();
}

/// §6.2 兼容承诺：同一份输入在相同 base-url 下的 digest 必须与 v0.1.0 历史基线完全一致。
#[test]
fn v010_digest_is_preserved() {
    let p = setup("v010");
    let b = run(&p, &["build", "--base-url", "https://example.com", "--json"]);
    assert!(b.status.success(), "{}", stderr(&b));
    let digest = field(&stdout(&b), "digest").unwrap();
    assert_eq!(
        digest,
        "d06d4ef239722d21bcd99c931e82f8cc8f76a34025e6cd00f129b218397294c2",
        "v0.1.0 产物字节基线不得改变"
    );
    fs::remove_dir_all(&p).unwrap();
}

#[test]
fn init_scaffolds_buildable_site() {
    let p = sandbox("init");
    let init = run(&p, &["init", "site"]);
    assert!(init.status.success(), "{}", stderr(&init));
    let site = p.join("site");
    for rel in ["blog.toml", "posts/2026-01-01-hello-markblog.md", "templates/base.html",
                "static/style.css", "i18n/zh-CN.toml", "themes/compact/templates/base.html"] {
        assert!(site.join(rel).is_file(), "init 应生成 {}", rel);
    }
    let b = run(&site, &["build", "--base-url", "https://example.com", "--json"]);
    assert!(b.status.success(), "{}", stderr(&b));
    let v = run(&site, &["verify", "--base-url", "https://example.com"]);
    assert!(v.status.success(), "{}", stderr(&v));

    // 非空目录拒绝初始化，不覆盖现有文件
    let again = run(&p, &["init", "site"]);
    assert!(!again.status.success(), "非空目录必须拒绝初始化");
    assert_eq!(again.status.code(), Some(2));
    assert!(fs::read_to_string(site.join("blog.toml")).unwrap().contains("My Blog"));

    let ver = run(&p, &["--version"]);
    assert!(ver.status.success());
    assert!(stdout(&ver).contains("markblog "));
    assert!(stdout(&ver).contains(env!("CARGO_PKG_VERSION")));
    fs::remove_dir_all(&p).unwrap();
}

#[test]
fn list_show_delete_and_validate_cli() {
    let p = setup("content-cli");
    let list = run(&p, &["list", "--json"]);
    assert!(list.status.success(), "{}", stderr(&list));
    let lj = stdout(&list);
    assert!(lj.contains("\"id\":\"why-static\""), "{}", lj);
    assert!(lj.contains("\"tags\":["), "list --json 应包含 tags: {}", lj);

    let human = run(&p, &["list"]);
    assert!(human.status.success());
    assert!(stdout(&human).contains("why-static"));

    let show = run(&p, &["show", "why-static", "--json"]);
    assert!(show.status.success(), "{}", stderr(&show));
    let sj = stdout(&show);
    assert!(sj.contains("\"title\":") && sj.contains("\"body_md\":\""), "{}", sj);

    let valid = run(&p, &["validate", "posts/2026-12-22-why-static.md"]);
    assert!(valid.status.success(), "{}", stderr(&valid));

    fs::write(p.join("posts/2099-01-01-broken.md"), "# no frontmatter\n").unwrap();
    let bad = run(&p, &["validate", "posts/2099-01-01-broken.md"]);
    assert!(!bad.status.success(), "validate 必须拒绝坏 frontmatter");
    assert_eq!(bad.status.code(), Some(2));
    assert!(stderr(&bad).contains("2099-01-01-broken.md"), "错误须带文件路径");
    fs::remove_file(p.join("posts/2099-01-01-broken.md")).unwrap();

    // delete 必须显式 --yes
    let no = run(&p, &["delete", "why-static"]);
    assert!(!no.status.success());
    assert_eq!(no.status.code(), Some(2));
    assert!(p.join("posts/2026-12-22-why-static.md").is_file(), "未确认不得删除");
    let del = run(&p, &["delete", "why-static", "--yes"]);
    assert!(del.status.success(), "{}", stderr(&del));
    assert!(!p.join("posts/2026-12-22-why-static.md").exists(), "删除后文件应消失");
    let gone = run(&p, &["show", "why-static"]);
    assert!(!gone.status.success());
    fs::remove_dir_all(&p).unwrap();
}

#[test]
fn config_set_changes_built_output() {
    let p = setup("config-cli");
    let base = run(&p, &["build", "--base-url", "https://example.com", "--json"]);
    assert!(base.status.success(), "{}", stderr(&base));
    let d0 = field(&stdout(&base), "digest").unwrap();

    let before = fs::read_to_string(p.join("blog.toml")).unwrap();
    let dry = run(&p, &["config", "set", "title", "CLI 新标题", "--dry-run"]);
    assert!(dry.status.success(), "{}", stderr(&dry));
    assert!(stdout(&dry).contains("顶层视野") && stdout(&dry).contains("CLI 新标题"), "{}", stdout(&dry));
    assert_eq!(fs::read_to_string(p.join("blog.toml")).unwrap(), before, "dry-run 不得落盘");

    let set = run(&p, &["config", "set", "title", "CLI 新标题"]);
    assert!(set.status.success(), "{}", stderr(&set));
    let raw = fs::read_to_string(p.join("blog.toml")).unwrap();
    assert!(raw.contains("title = \"CLI 新标题\""), "{}", raw);
    assert!(raw.contains("# RSS / sitemap"), "行级写回应保留注释: {}", raw);

    let ov = run(&p, &["build", "--base-url", "https://example.com", "--json"]);
    assert!(ov.status.success(), "{}", stderr(&ov));
    let d1 = field(&stdout(&ov), "digest").unwrap();
    assert_ne!(d0, d1, "配置写回必须真实改变产物字节");
    let idx = fs::read_to_string(p.join("dist/index.html")).unwrap();
    assert!(idx.contains("CLI 新标题"), "产物首页应体现新配置");
    let vr = run(&p, &["verify", "--base-url", "https://example.com"]);
    assert!(vr.status.success(), "{}", stderr(&vr));
    assert!(stdout(&vr).contains(&d1), "verify 与 build 必须同一 digest");

    let shown = run(&p, &["config", "get", "title"]);
    assert!(shown.status.success());
    assert_eq!(stdout(&shown).trim(), "CLI 新标题");
    let list = run(&p, &["config", "list", "--json"]);
    assert!(list.status.success());
    let lj = stdout(&list);
    assert!(lj.contains("\"key\":\"title\"") && lj.contains("\"source\":\"blog.toml\""), "{}", lj);
    let list_h = run(&p, &["config", "list"]);
    assert!(stdout(&list_h).contains("title"));

    // 非法值 / 非法键：退出码 2 且不落盘
    let raw2 = fs::read_to_string(p.join("blog.toml")).unwrap();
    let bad = run(&p, &["config", "set", "page_size", "0"]);
    assert_eq!(bad.status.code(), Some(2));
    let bad_key = run(&p, &["config", "set", "bogus", "x"]);
    assert_eq!(bad_key.status.code(), Some(2));
    assert_eq!(fs::read_to_string(p.join("blog.toml")).unwrap(), raw2);

    // 改回基线：产物回到基线 digest（缓存键取生效值，无假覆盖）
    let back = run(&p, &["config", "set", "title", "顶层视野"]);
    assert!(back.status.success(), "{}", stderr(&back));
    let b2 = run(&p, &["build", "--base-url", "https://example.com", "--json"]);
    assert_eq!(field(&stdout(&b2), "digest").unwrap(), d0, "改回基线后 digest 应复原");
    fs::remove_dir_all(&p).unwrap();
}

#[test]
fn content_and_publish_flow_cli() {
    let p = setup("content-publish");
    let b = run(&p, &["build", "--base-url", "https://example.com", "--json"]);
    assert!(b.status.success(), "{}", stderr(&b));
    let digest = field(&stdout(&b), "digest").unwrap();

    let dry = run(&p, &["publish", "--target", "dist", "--dry-run", "--json"]);
    assert!(dry.status.success(), "{}", stderr(&dry));
    let dj = stdout(&dry);
    assert!(dj.contains("\"dry_run\":true"), "{}", dj);
    assert!(dj.contains(&digest), "{}", dj);
    assert!(!p.join("publish/dist").exists(), "dry-run 不得写发布目录");
    assert!(dj.contains("\"added\":"), "dry-run 应给出变更摘要: {}", dj);

    let pubr = run(&p, &["publish", "--target", "dist", "--json"]);
    assert!(pubr.status.success(), "{}", stderr(&pubr));
    let pj = stdout(&pubr);
    assert!(pj.contains("\"adapter\":\"local-copy\""), "{}", pj);
    assert!(pj.contains(&digest), "发布身份必须等于构建 digest: {}", pj);
    assert!(pj.contains("\"dry_run\":false"), "{}", pj);
    assert_eq!(fs::read(p.join("publish/dist/index.html")).unwrap(),
        fs::read(p.join("dist/index.html")).unwrap(), "发布目录应与候选产物逐字节一致");

    // 已发布后再 dry-run：摘要应为 0 变更
    let dry2 = run(&p, &["publish", "--target", "dist", "--dry-run", "--json"]);
    let dj2 = stdout(&dry2);
    assert!(dj2.contains("\"added\":0") && dj2.contains("\"changed\":0") && dj2.contains("\"removed\":0"),
        "已发布后摘要应无变更: {}", dj2);

    // 篡改候选产物 → verify 不通过 → 退出码 3，且不触碰已发布目录
    let before = fs::read(p.join("publish/dist/index.html")).unwrap();
    fs::write(p.join("dist/index.html"), "tampered").unwrap();
    let refused = run(&p, &["publish", "--target", "dist"]);
    assert_eq!(refused.status.code(), Some(3), "{}", stderr(&refused));
    assert!(stderr(&refused).contains("verify"), "{}", stderr(&refused));
    assert_eq!(fs::read(p.join("publish/dist/index.html")).unwrap(), before,
        "verify 不通过绝不复制任何文件");

    // 未注册目标 → 退出码 4（系统欠账，不是输入错误）
    let far = run(&p, &["publish", "--target", "github-pages"]);
    assert_eq!(far.status.code(), Some(4), "{}", stderr(&far));
    assert!(stderr(&far).contains("待落地"), "{}", stderr(&far));
    fs::remove_dir_all(&p).unwrap();
}

#[test]
fn remote_publish_target_over_cli() {
    let p = setup("remote-cli");
    let b = run(&p, &["build", "--base-url", "https://example.com", "--json"]);
    assert!(b.status.success(), "{}", stderr(&b));
    let digest = field(&stdout(&b), "digest").unwrap();

    fs::write(p.join("fake_upload.sh"), r#"#!/bin/sh
printf '%s\n' "$@" > upload-receipt.txt
printf 'TOKEN=%s\n' "$MARKBLOG_PUBLISH_REMOTE_X_TOKEN" >> upload-receipt.txt
"#).unwrap();
    let registry = "contract_version = \"1\"\n\
[targets.remote-x]\nadapter = \"command\"\ncommand = \"sh\"\n\
args = [\"fake_upload.sh\", \"{dir}\", \"{base_url}\", \"{digest}\", \"{target}\", \"{files}\", \"{links}\"]\n\
[targets.failing]\nadapter = \"command\"\ncommand = \"sh\"\nargs = [\"-c\", \"exit 7\"]\n";
    fs::write(p.join("publish-targets.toml"), registry).unwrap();

    // 1) 已注册远程目标给出真实执行结果；输出含契约版本与身份，不含凭据
    let r = run_env(&p, &["publish", "--target", "remote-x", "--json"],
        &[("MARKBLOG_PUBLISH_REMOTE_X_TOKEN", "SECRET-SENTINEL")]);
    assert!(r.status.success(), "{}", stderr(&r));
    let rj = stdout(&r);
    assert!(rj.contains("\"adapter\":\"command\"") && rj.contains("\"contract_version\":\"1\""), "{}", rj);
    assert!(rj.contains(&digest), "{}", rj);
    assert!(!rj.contains("SECRET-SENTINEL"), "凭据不得进入输出");
    assert!(rj.contains("\"ready\":true"), "{}", rj);
    let receipt = fs::read_to_string(p.join("upload-receipt.txt")).unwrap();
    assert!(receipt.contains(&digest) && receipt.contains("https://example.com"), "{}", receipt);
    assert!(receipt.contains("remote-x") && receipt.contains("TOKEN=SECRET-SENTINEL"),
        "凭据只走环境变量: {}", receipt);
    assert!(Path::new(receipt.lines().next().unwrap()).join("index.html").is_file(),
        "适配器收到的 {{dir}} 必须是候选产物目录: {}", receipt);

    // 2) 预检：缺少 token 时只报变量名，不回显值；dry-run 不调用适配器
    let dry = run_env(&p, &["publish", "--target", "remote-x", "--dry-run", "--json"], &[]);
    assert!(dry.status.success(), "{}", stderr(&dry));
    let dj = stdout(&dry);
    assert!(dj.contains("MARKBLOG_PUBLISH_REMOTE_X_TOKEN"), "{}", dj);
    assert!(dj.contains("\"ready\":false"), "{}", dj);
    assert!(dj.contains("\"dry_run\":true"), "{}", dj);

    let doctor = run(&p, &["doctor", "--json"]);
    assert!(doctor.status.success(), "{}", stderr(&doctor));
    assert!(stdout(&doctor).contains("remote-x") && stdout(&doctor).contains("required_env"), "{}", stdout(&doctor));

    // 3) 适配器自身失败 = 退出码 1（502 等价）
    let f = run(&p, &["publish", "--target", "failing"]);
    assert_eq!(f.status.code(), Some(1), "{}", stderr(&f));

    // 4) verify 不过 → 退出码 3 且绝不调用适配器
    let before = fs::read(p.join("upload-receipt.txt")).unwrap();
    let original = fs::read(p.join("dist/index.html")).unwrap();
    fs::write(p.join("dist/index.html"), "tampered").unwrap();
    let bad = run_env(&p, &["publish", "--target", "remote-x"],
        &[("MARKBLOG_PUBLISH_REMOTE_X_TOKEN", "SECRET-SENTINEL")]);
    assert_eq!(bad.status.code(), Some(3), "{}", stderr(&bad));
    assert_eq!(fs::read(p.join("upload-receipt.txt")).unwrap(), before, "门禁不过绝不调用适配器");
    fs::write(p.join("dist/index.html"), original).unwrap();

    // 5) 契约版本不兼容 → 退出码 3 可行动
    fs::write(p.join("publish-targets.toml"), "contract_version = \"2\"\n").unwrap();
    let v = run(&p, &["publish", "--target", "remote-x"]);
    assert_eq!(v.status.code(), Some(3), "{}", stderr(&v));
    assert!(stderr(&v).contains("契约版本"), "{}", stderr(&v));

    // 6) 恢复注册表：未注册目标仍是 4；输入错误是 2
    fs::write(p.join("publish-targets.toml"), registry).unwrap();
    let no = run(&p, &["publish", "--target", "github-pages"]);
    assert_eq!(no.status.code(), Some(4));
    let bogus = run(&p, &["publish", "--bogus"]);
    assert_eq!(bogus.status.code(), Some(2), "未知 flag 应视为输入错误: {}", stderr(&bogus));
    fs::remove_dir_all(&p).unwrap();
}

/// 本地预览：`serve` 只写 preview/、只读直出，且不改动 dist/。
#[test]
fn serve_cli_previews_without_touching_dist() {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::process::Stdio;
    use std::time::Duration;

    let p = setup("serve-cli");
    let cli = run(&p, &["build", "--base-url", "https://example.com", "--json"]);
    assert!(cli.status.success(), "{}", stderr(&cli));
    let before = field(&stdout(&cli), "digest").unwrap();

    // 找一个空闲端口
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);

    let mut child = Command::new(env!("CARGO_BIN_EXE_markblog"))
        .current_dir(&p)
        .args(["serve", "--port", &port.to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn().unwrap();
    let mut connected = false;
    for _ in 0..40 {
        if let Ok(mut s) = TcpStream::connect(("127.0.0.1", port)) {
            s.set_read_timeout(Some(Duration::from_millis(500))).unwrap();
            let _ = s.write_all(b"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
            let mut buf = Vec::new();
            let _ = s.read_to_end(&mut buf);
            let text = String::from_utf8_lossy(&buf);
            if text.starts_with("HTTP/1.1 200 OK") && text.contains("<!DOCTYPE html>") {
                connected = true;
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = child.kill();
    let _ = child.wait();
    assert!(connected, "serve 应在预览端口返回 HTML");
    assert!(p.join("preview/index.html").is_file(), "预览产物应落在 preview/");
    let manifest = fs::read_to_string(p.join("dist/manifest.json")).unwrap();
    assert!(manifest.contains(&before), "预览不得污染 dist/: {}", manifest);
    fs::remove_dir_all(&p).unwrap();
}

#[test]
fn assets_cli_manages_uploads_and_builds() {
    let p = setup("assets");
    // 合法图片：复制到 static/uploads/ 并打印 Markdown 引用
    fs::write(p.join("pic.png"), b"fake-png-bytes").unwrap();
    let add = run(&p, &["assets", "add", "pic.png", "--json"]);
    assert!(add.status.success(), "{}", stderr(&add));
    let aj = stdout(&add);
    assert!(aj.contains("\"id\":\"pic.png\""), "{}", aj);
    assert!(aj.contains("![pic](/static/uploads/pic.png)"), "{}", aj);
    assert!(p.join("static/uploads/pic.png").is_file());

    // 同名同内容 → 复用；同名不同内容 → 追加哈希后缀，不覆盖已有资源
    let again = run(&p, &["assets", "add", "pic.png", "--json"]);
    assert!(again.status.success());
    assert!(stdout(&again).contains("\"id\":\"pic.png\""));
    fs::write(p.join("pic.png"), b"different-bytes").unwrap();
    let diff = run(&p, &["assets", "add", "pic.png", "--json"]);
    assert!(diff.status.success(), "{}", stderr(&diff));
    let dj = stdout(&diff);
    assert!(dj.contains("\"id\":\"pic-"), "不同内容应生成新 id: {}", dj);
    assert_eq!(fs::read(p.join("static/uploads/pic.png")).unwrap(), b"fake-png-bytes");

    let list = run(&p, &["assets", "list", "--json"]);
    assert!(list.status.success(), "{}", stderr(&list));
    assert!(stdout(&list).contains("static/uploads/pic.png"), "{}", stdout(&list));

    // 构建后进入 dist/static/uploads/
    let b = run(&p, &["build", "--base-url", "https://example.com", "--json"]);
    assert!(b.status.success(), "{}", stderr(&b));
    assert!(p.join("dist/static/uploads/pic.png").is_file());

    // 删除必须显式 --yes；删除后重建产物中消失
    let no = run(&p, &["assets", "rm", "pic.png"]);
    assert_eq!(no.status.code(), Some(2));
    assert!(p.join("static/uploads/pic.png").is_file());
    let del = run(&p, &["assets", "rm", "pic.png", "--yes"]);
    assert!(del.status.success(), "{}", stderr(&del));
    assert!(!p.join("static/uploads/pic.png").exists());
    let b2 = run(&p, &["build", "--base-url", "https://example.com", "--no-incremental"]);
    assert!(b2.status.success(), "{}", stderr(&b2));
    assert!(!p.join("dist/static/uploads/pic.png").exists());

    // 非法扩展名（禁 svg）、超大文件、路径穿越
    fs::write(p.join("evil.svg"), b"<svg></svg>").unwrap();
    let svg = run(&p, &["assets", "add", "evil.svg"]);
    assert_eq!(svg.status.code(), Some(2));
    assert!(stderr(&svg).contains("svg"), "{}", stderr(&svg));
    fs::write(p.join("big.png"), vec![0u8; 5 * 1024 * 1024 + 1]).unwrap();
    let big = run(&p, &["assets", "add", "big.png"]);
    assert_eq!(big.status.code(), Some(2));
    assert!(stderr(&big).contains("过大"), "{}", stderr(&big));
    let trav = run(&p, &["assets", "rm", "../blog.toml", "--yes"]);
    assert_eq!(trav.status.code(), Some(2));
    assert!(p.join("blog.toml").is_file());
    fs::remove_dir_all(&p).unwrap();
}

#[test]
fn publish_recipes_example_registry_and_dry_run() {
    let p = setup("recipes");
    let r = project_root();
    copy_dir(&r.join("examples"), &p.join("examples"));
    fs::copy(r.join("examples/publish-targets.toml"), p.join("publish-targets.toml")).unwrap();

    let b = run(&p, &["build", "--base-url", "https://example.com", "--json"]);
    assert!(b.status.success(), "{}", stderr(&b));
    let digest = field(&stdout(&b), "digest").unwrap();

    let doctor = run(&p, &["doctor", "--json"]);
    assert!(doctor.status.success(), "{}", stderr(&doctor));
    for t in ["github-pages", "netlify", "s3"] {
        assert!(stdout(&doctor).contains(&format!("\"name\":\"{}\"", t)), "{}", stdout(&doctor));
        let dry = run(&p, &["publish", "--target", t, "--dry-run", "--json"]);
        assert!(dry.status.success(), "{}: {}", t, stderr(&dry));
        let dj = stdout(&dry);
        assert!(dj.contains("\"dry_run\":true") && dj.contains(&digest), "{}", dj);
        assert!(dj.contains("\"ready\":false"), "未设 token 时预检应报缺失: {}", dj);
        assert!(!p.join("publish").exists(), "dry-run 不得写发布目录");
    }

    for script in ["github-pages.sh", "netlify.sh", "s3.sh"] {
        let path = p.join("examples/publishers").join(script);
        let syntax = Command::new("bash").args(["-n", path.to_str().unwrap()]).output().unwrap();
        assert!(syntax.status.success(), "{} 语法错误: {}", script, stderr(&syntax));
        let dry = Command::new("sh")
            .arg(&path).arg(p.join("dist")).arg("t")
            .env("MARKBLOG_PUBLISH_DRY_RUN", "1")
            .output().unwrap();
        assert!(dry.status.success(), "{}: {}", script, stderr(&dry));
        assert!(stdout(&dry).contains("[dry-run]"), "{}: {}", script, stdout(&dry));
    }
    fs::remove_dir_all(&p).unwrap();
}

#[test]
fn markblog_wrapper_forwards_only_markblog_env() {
    use std::os::unix::fs::PermissionsExt;
    let p = sandbox("wrapper-env");
    let bin = p.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let out = p.join("docker-args.txt");
    let fake = bin.join("docker");
    fs::write(&fake, r#"#!/bin/sh
case "$1 $2" in
  "compose version") echo "Docker Compose version v2.0.0"; exit 0 ;;
  "image inspect") exit 0 ;;
esac
printf '%s\n' "$@" > "$FAKE_DOCKER_OUT"
exit 0
"#).unwrap();
    fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();

    let old_path = std::env::var("PATH").unwrap_or_default();
    let script = project_root().join("scripts/markblog.sh");
    let output = Command::new("bash")
        .arg(&script)
        .arg("--version")
        .current_dir(&p)
        .env("PATH", format!("{}:{}", bin.display(), old_path))
        .env("FAKE_DOCKER_OUT", &out)
        .env("MARKBLOG_SENTINEL", "keep-me")
        .env("MARKBLOG_WORKSPACE", &p)
        .env("OTHER_SECRET", "must-not-pass")
        .output().unwrap();
    assert!(output.status.success(), "{}", stderr(&output));
    let args = fs::read_to_string(&out).unwrap();
    assert!(args.contains("-e\nMARKBLOG_SENTINEL\n"), "应透传 MARKBLOG_*: {}", args);
    assert!(!args.contains("OTHER_SECRET"), "非 MARKBLOG_* 不得透传: {}", args);
    assert!(!args.contains("MARKBLOG_WORKSPACE"), "compose 自己使用 WORKSPACE，不透传 -e: {}", args);
    assert!(args.contains("compose\nrun\n--rm\n"), "{}", args);
    assert!(args.contains("cli\n--version"), "{}", args);
    fs::remove_dir_all(&p).unwrap();
}

/// P1-6 / M4 全链路：草稿 → 预览 → 构建 → verify → dry-run → 发布 → 篡改拦截。
#[test]
fn cli_full_chain_draft_to_publish() {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::process::Stdio;
    use std::time::Duration;

    let p = setup("full-chain");
    let new = run(&p, &["new", "chain-post"]);
    assert!(new.status.success(), "{}", stderr(&new));
    let list = run(&p, &["list", "--json"]);
    assert!(stdout(&list).contains("\"id\":\"chain-post\""), "{}", stdout(&list));
    let post = fs::read_dir(p.join("posts")).unwrap().flatten().map(|e| e.path())
        .find(|f| f.file_name().unwrap().to_string_lossy().ends_with("-chain-post.md"))
        .expect("应生成 chain-post 文件");

    // 1) 预览（serve，含草稿）
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let mut child = Command::new(env!("CARGO_BIN_EXE_markblog"))
        .current_dir(&p)
        .args(["serve", "--port", &port.to_string()])
        .stdout(Stdio::null()).stderr(Stdio::null())
        .spawn().unwrap();
    let mut preview_ok = false;
    for _ in 0..50 {
        if let Ok(mut s) = TcpStream::connect(("127.0.0.1", port)) {
            s.set_read_timeout(Some(Duration::from_millis(500))).unwrap();
            let _ = s.write_all(b"GET /posts/chain-post.html HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
            let mut buf = Vec::new();
            let _ = s.read_to_end(&mut buf);
            let text = String::from_utf8_lossy(&buf);
            if text.starts_with("HTTP/1.1 200 OK") && text.contains("chain-post") {
                preview_ok = true;
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = child.kill();
    let _ = child.wait();
    assert!(preview_ok, "serve 预览应包含草稿文章");

    // 2) 正式 build 不含草稿（digest 回到默认基线）
    let b = run(&p, &["build", "--base-url", "https://example.com", "--json"]);
    assert!(b.status.success(), "{}", stderr(&b));
    assert!(!p.join("dist/posts/chain-post.html").exists(), "草稿不得进入正式产物");
    let d0 = field(&stdout(&b), "digest").unwrap();
    assert_eq!(d0, "d06d4ef239722d21bcd99c931e82f8cc8f76a34025e6cd00f129b218397294c2");

    // 3) 改为发布态后重新构建并严格 verify
    let raw = fs::read_to_string(&post).unwrap();
    assert!(raw.contains("draft = true"));
    fs::write(&post, raw.replace("draft = true", "draft = false")).unwrap();
    let b = run(&p, &["build", "--base-url", "https://example.com", "--json"]);
    assert!(b.status.success(), "{}", stderr(&b));
    assert!(p.join("dist/posts/chain-post.html").is_file());
    let digest = field(&stdout(&b), "digest").unwrap();
    assert_ne!(digest, d0);
    let v = run(&p, &["verify", "--base-url", "https://example.com"]);
    assert!(v.status.success(), "{}", stderr(&v));
    assert!(stdout(&v).contains(&digest));

    // 4) dry-run 预演 → 真正发布
    let dry = run(&p, &["publish", "--target", "dist", "--dry-run", "--json"]);
    assert!(dry.status.success(), "{}", stderr(&dry));
    assert!(stdout(&dry).contains("\"dry_run\":true") && stdout(&dry).contains(&digest));
    let pubr = run(&p, &["publish", "--target", "dist", "--json"]);
    assert!(pubr.status.success(), "{}", stderr(&pubr));
    assert_eq!(snapshot(&p.join("publish/dist")), snapshot(&p.join("dist")),
        "发布目录与 dist/ 应逐字节一致");
    assert!(stdout(&pubr).contains(&digest));

    // 5) 篡改产物后发布失败（退出码 3），已发布目录不动
    let before = snapshot(&p.join("publish/dist"));
    fs::write(p.join("dist/index.html"), "tampered").unwrap();
    let bad = run(&p, &["publish", "--target", "dist"]);
    assert_eq!(bad.status.code(), Some(3), "{}", stderr(&bad));
    assert_eq!(snapshot(&p.join("publish/dist")), before);
    fs::remove_dir_all(&p).unwrap();
}

/// GitHub Pages 项目页子路径部署：Markdown 正文里的根相对链接/图片自动补 base_path，
/// 已带前缀的不重复添加，外链不变。
#[test]
fn subpath_build_rewrites_markdown_root_links() {
    let p = setup("subpath-md");
    fs::write(p.join("pic.png"), b"fake-png").unwrap();
    let add = run(&p, &["assets", "add", "pic.png"]);
    assert!(add.status.success(), "{}", stderr(&add));
    // 配置仍是 localhost（base_path 为空），assets add 输出 /static/uploads/pic.png
    assert!(stdout(&add).contains("(/static/uploads/pic.png)"), "{}", stdout(&add));
    fs::write(p.join("posts/2026-12-23-link-test.md"), r#"+++
title = "Link Test"
date = "2026-12-23"
description = "subpath links"
tags = ["test"]
draft = false
+++

![pic](/static/uploads/pic.png)

[archive](/archive/) and [pre](/blog/posts/why-static.html) and [ext](https://example.com/x)
"#).unwrap();
    let base = "https://example.com/blog";
    let b = run(&p, &["build", "--base-url", base, "--no-incremental"]);
    assert!(b.status.success(), "{}", stderr(&b));
    let html = fs::read_to_string(p.join("dist/posts/link-test.html")).unwrap();
    assert!(html.contains("src=\"/blog/static/uploads/pic.png\""), "{}", html);
    assert!(html.contains("href=\"/blog/archive/\""), "{}", html);
    assert!(!html.contains("href=\"/blog/blog/"), "已带前缀的不应重复添加: {}", html);
    assert!(html.contains("href=\"https://example.com/x\""), "外链不得改写: {}", html);
    let v = run(&p, &["verify", "--base-url", base]);
    assert!(v.status.success(), "{}", stdout(&v));
    fs::remove_dir_all(&p).unwrap();
}

/// 大数据量基础能力：标签云按篇数排序 + 标签分页 + 按年归档（每年可分页）+ 搜索摘要瘦身。
#[test]
fn scaled_site_paginates_tags_archives_and_compacts_search() {
    let p = setup("scale");
    // 25 篇同标签文章 + 1 篇 2025 年文章，跨两个年份
    for i in 1..=25 {
        let date = format!("2026-06-{:02}", (i % 28) + 1);
        let body = format!("# common {}\n\n{}", i, "正文".repeat(150));
        fs::write(p.join(format!("posts/{}-common-{:02}.md", date, i)), format!(
            "+++\ntitle = \"Common {}\"\ndate = \"{}\"\ndescription = \"d\"\ntags = [\"common\"]\ndraft = false\n+++\n\n{}\n",
            i, date, body)).unwrap();
    }
    fs::write(p.join("posts/2025-03-01-old-post.md"), format!(
        "+++\ntitle = \"Old\"\ndate = \"2025-03-01\"\ndescription = \"d\"\ntags = [\"rare\"]\ndraft = false\n+++\n\n# Old\n\n{}TAIL_MARKER_SHOULD_BE_TRUNCATED",
        "长".repeat(200))).unwrap();

    for (k, v) in [("tag_page_size", "10"), ("archive_layout", "year"), ("search_excerpt_chars", "80")] {
        let r = run(&p, &["config", "set", k, v]);
        assert!(r.status.success(), "{}: {}", k, stderr(&r));
    }
    let list = run(&p, &["config", "list", "--json"]);
    assert!(list.status.success());
    let lj = stdout(&list);
    for k in ["tag_page_size", "archive_layout", "search_excerpt_chars"] {
        assert!(lj.contains(&format!("\"key\":\"{}\"", k)), "缺少配置项 {}: {}", k, lj);
    }

    let base = "https://example.com/blog";
    let b = run(&p, &["build", "--base-url", base, "--json"]);
    assert!(b.status.success(), "{}", stderr(&b));
    let v = run(&p, &["verify", "--base-url", base]);
    assert!(v.status.success(), "{}", stdout(&v));

    // 标签云：common(25 篇) 排在 rare/rust 前面
    let tags_index = fs::read_to_string(p.join("dist/tags/index.html")).unwrap();
    let pos = |needle: &str| tags_index.find(needle).unwrap_or_else(|| panic!("缺少 {}", needle));
    assert!(pos("#common") < pos("#rare"), "标签云应按篇数倒序: {}", tags_index);
    assert!(tags_index.contains("<sup>25</sup>"), "标签应显示篇数");

    // 标签分页：tags/common.html + tags/common/page/{2,3}.html
    for rel in ["tags/common.html", "tags/common/page/2.html", "tags/common/page/3.html"] {
        assert!(p.join("dist").join(rel).is_file(), "缺少标签分页 {}", rel);
    }
    let t1 = fs::read_to_string(p.join("dist/tags/common.html")).unwrap();
    assert!(t1.contains("href=\"/blog/tags/common/page/2.html\""), "{}", t1);
    let t2 = fs::read_to_string(p.join("dist/tags/common/page/2.html")).unwrap();
    assert!(t2.contains("href=\"/blog/tags/common.html\"") && t2.contains("href=\"/blog/tags/common/page/3.html\""), "{}", t2);

    // 按年归档：/archive/ 年份索引 + 每年页面 + 2026 年分页
    let arch = fs::read_to_string(p.join("dist/archive/index.html")).unwrap();
    assert!(arch.contains("href=\"/blog/archive/2026/\""), "{}", arch);
    assert!(arch.contains("href=\"/blog/archive/2025/\""), "{}", arch);
    assert!(p.join("dist/archive/2025/index.html").is_file());
    assert!(p.join("dist/archive/2026/index.html").is_file());
    assert!(p.join("dist/archive/2026/page/2.html").is_file());
    assert!(p.join("dist/archive/2026/page/3.html").is_file());
    let a26 = fs::read_to_string(p.join("dist/archive/2026/index.html")).unwrap();
    assert!(a26.contains("href=\"/blog/archive/2026/page/2.html\""), "{}", a26);

    // 搜索索引瘦身：每篇正文截断到 80 字符，索引里不再出现尾部标记
    let search = fs::read_to_string(p.join("dist/search-index.json")).unwrap();
    assert!(!search.contains("TAIL_MARKER_SHOULD_BE_TRUNCATED"), "搜索索引未按配置截断: {}", &search[..search.len().min(500)]);

    // sitemap 包含分页与年份页面
    let sm = fs::read_to_string(p.join("dist/sitemap.xml")).unwrap();
    for u in ["/blog/tags/common/page/2.html", "/blog/archive/2026/page/2.html", "/blog/archive/2025/"] {
        assert!(sm.contains(u), "sitemap 缺少 {}: {}", u, sm);
    }
    fs::remove_dir_all(&p).unwrap();
}

/// 双语文章：*-zh / *-en 自动配对，文章右上角提供切换；默认只展示站点默认语言（中文）版本。
#[test]
fn bilingual_posts_have_switch_and_default_chinese() {
    let p = setup("bilingual");
    // 使用当前仓库模板（fixture 的模板是 v0.1.0 快照，用于锁定旧 digest）
    let repo = project_root();
    for d in ["templates", "static", "i18n"] {
        copy_dir(&repo.join(d), &p.join(d));
    }
    fs::write(p.join("posts/2026-12-24-lang-demo-zh.md"), r#"+++
title = "中文标题"
date = "2026-12-24"
description = "中文摘要"
tags = ["双语", "git"]
draft = false
+++

# 中文正文

这是中文版本。
"#).unwrap();
    fs::write(p.join("posts/2026-12-24-lang-demo-en.md"), r#"+++
title = "English Title"
date = "2026-12-24"
description = "English summary"
tags = ["bilingual", "security"]
draft = false
+++

# English body

This is the English version.
"#).unwrap();
    let base = "https://example.com/blog";
    let b = run(&p, &["build", "--base-url", base, "--no-incremental"]);
    assert!(b.status.success(), "{}", stderr(&b));
    let v = run(&p, &["verify", "--base-url", base]);
    assert!(v.status.success(), "{}", stdout(&v));

    let zh = fs::read_to_string(p.join("dist/posts/lang-demo-zh.html")).unwrap();
    let en = fs::read_to_string(p.join("dist/posts/lang-demo-en.html")).unwrap();
    assert!(zh.contains("href=\"/blog/posts/lang-demo-en.html\"") && zh.contains("English"), "中文页应有切换链接: {}", zh);
    assert!(zh.contains("lang-current") && zh.contains("中文"), "中文页当前语言应为中文: {}", zh);
    assert!(en.contains("href=\"/blog/posts/lang-demo-zh.html\"") && en.contains("中文"), "英文页应有切换链接: {}", en);
    assert!(en.contains("lang-current") && en.contains("English"), "英文页当前语言应为英文: {}", en);

    // 默认中文：首页/归档/搜索/RSS 只展示中文版本；英文详情页仍可访问
    let index = fs::read_to_string(p.join("dist/index.html")).unwrap();
    assert!(index.contains("中文标题") && !index.contains("English Title"), "首页默认应只展示中文: {}", index);
    let arch = fs::read_to_string(p.join("dist/archive/index.html")).unwrap();
    assert!(arch.contains("中文标题") && !arch.contains("English Title"));
    let search = fs::read_to_string(p.join("dist/search-index.json")).unwrap();
    assert!(search.contains("中文标题") && !search.contains("English Title"));
    let rss = fs::read_to_string(p.join("dist/rss.xml")).unwrap();
    assert!(rss.contains("中文标题") && !rss.contains("English Title"));
    let tags = fs::read_to_string(p.join("dist/tags/index.html")).unwrap();
    assert!(!tags.contains("#bilingual") && !tags.contains("#security"), "仅英文文章使用的标签不进标签云: {}", tags);
    assert!(p.join("dist/tags/bilingual.html").is_file(), "英文页的标签链接仍需有对应页面");
    let sm = fs::read_to_string(p.join("dist/sitemap.xml")).unwrap();
    assert!(sm.contains("/posts/lang-demo-zh.html") && sm.contains("/posts/lang-demo-en.html"));

    // 站点语言切到 en 后，默认展示英文版本
    let set = run(&p, &["config", "set", "language", "en"]);
    assert!(set.status.success(), "{}", stderr(&set));
    let b2 = run(&p, &["build", "--base-url", base, "--no-incremental"]);
    assert!(b2.status.success(), "{}", stderr(&b2));
    let index2 = fs::read_to_string(p.join("dist/index.html")).unwrap();
    assert!(index2.contains("English Title") && !index2.contains("中文标题"), "默认语言应跟随 language 配置: {}", index2);
    let v2 = run(&p, &["verify", "--base-url", base]);
    assert!(v2.status.success(), "{}", stdout(&v2));
    fs::remove_dir_all(&p).unwrap();
}

/// console 主题：新增可选主题首页模板（home.html）+ Hero 统计变量 + 静态资源缓存版本参数。
#[test]
fn console_theme_renders_landing_stats_and_asset_version() {
    let p = setup("console-theme");
    let repo = project_root();
    for d in ["templates", "static", "i18n", "themes"] {
        copy_dir(&repo.join(d), &p.join(d));
    }
    let set = run(&p, &["config", "set", "theme", "console"]);
    assert!(set.status.success(), "{}", stderr(&set));
    let base = "https://example.com/blog";
    let b = run(&p, &["build", "--base-url", base, "--json"]);
    assert!(b.status.success(), "{}", stderr(&b));
    let v = run(&p, &["verify", "--base-url", base]);
    assert!(v.status.success(), "{}", stdout(&v));

    let home = fs::read_to_string(p.join("dist/index.html")).unwrap();
    assert!(home.contains("class=\"hero\""), "console 首页应有 Hero: {}", &home[..home.len().min(300)]);
    assert!(home.contains("class=\"hero-stats\"") && home.contains("post_count") == false, "{}", home);
    // 统计变量来自构建期（fixture：2 篇已发布文章）
    assert!(home.contains("<dd>2</dd>"), "Hero 应渲染文章/标签/年份统计: {}", home);
    assert!(home.contains("style.css?v="), "CSS 引用应带 asset_version: {}", home);
    assert!(home.contains("search.js?v="), "JS 引用应带 asset_version: {}", home);
    assert!(p.join("dist/posts/why-static.html").is_file());
    let post = fs::read_to_string(p.join("dist/posts/why-static.html")).unwrap();
    assert!(post.contains("console-article") && post.contains("lang-switch"), "文章页应使用浅色阅读面板并保留语言切换占位");

    // 内容变化 → asset_version 变化
    let ver1 = home.split("style.css?v=").nth(1).unwrap().split('"').next().unwrap().to_string();
    fs::write(p.join("posts/2026-12-22-why-static.md"), fs::read_to_string(p.join("posts/2026-12-22-why-static.md")).unwrap().replace("第一性原理", "第一性原理（改）")).unwrap();
    let b2 = run(&p, &["build", "--base-url", base, "--no-incremental"]);
    assert!(b2.status.success(), "{}", stderr(&b2));
    let home2 = fs::read_to_string(p.join("dist/index.html")).unwrap();
    let ver2 = home2.split("style.css?v=").nth(1).unwrap().split('"').next().unwrap().to_string();
    assert_ne!(ver1, ver2, "内容变化后静态资源版本应更新");

    // 默认主题仍保持原样可用
    assert!(run(&p, &["config", "set", "theme", "default"]).status.success());
    let b3 = run(&p, &["build", "--base-url", base, "--no-incremental"]);
    assert!(b3.status.success(), "{}", stderr(&b3));
    let home3 = fs::read_to_string(p.join("dist/index.html")).unwrap();
    assert!(!home3.contains("class=\"hero\""), "切换回默认主题不应保留 console Hero");
    fs::remove_dir_all(&p).unwrap();
}

/// 文章 TOC：开启 toc 后生成标题锚点、目录 HTML 与滚动高亮脚本；重复标题自动唯一 id。
#[test]
fn toc_generates_heading_ids_and_scrollspy_assets() {
    let p = setup("toc");
    let repo = project_root();
    for d in ["templates", "static", "i18n", "themes"] {
        copy_dir(&repo.join(d), &p.join(d));
    }
    assert!(run(&p, &["config", "set", "toc", "on"]).status.success());
    fs::write(p.join("posts/2026-12-24-toc-demo.md"), r#"+++
title = "TOC Demo"
date = "2026-12-24"
description = "toc"
tags = ["doc"]
draft = false
+++

## 第一节

内容一。

## 第一节

内容二。

### 子节

内容三。
"#).unwrap();
    let base = "https://example.com/blog";
    let b = run(&p, &["build", "--base-url", base, "--no-incremental"]);
    assert!(b.status.success(), "{}", stderr(&b));
    let v = run(&p, &["verify", "--base-url", base]);
    assert!(v.status.success(), "{}", stdout(&v));

    let html = fs::read_to_string(p.join("dist/posts/toc-demo.html")).unwrap();
    assert!(html.contains("<aside class=\"toc\""), "缺少 TOC 侧栏: {}", html);
    assert!(html.contains("href=\"#sec-"), "缺少 TOC 锚点链接: {}", html);
    let id1 = "id=\"sec-u7b2c-u4e00-u8282\"";
    let id2 = "id=\"sec-u7b2c-u4e00-u8282-2\"";
    assert!(html.contains(id1), "缺少首个标题 id: {}", html);
    assert!(html.contains(id2), "重复标题应生成 -2 后缀: {}", html);
    assert!(html.contains("toc-l3"), "h3 应有缩进类: {}", html);
    assert!(html.contains("toc.js?v="), "文章应加载 toc.js 并带版本号");
    assert!(p.join("dist/static/toc.js").is_file());
    let css = fs::read_to_string(p.join("dist/static/style.css")).unwrap();
    assert!(css.contains(".toc a.active"), "CSS 应包含 TOC 激活样式");
    fs::remove_dir_all(&p).unwrap();
}

/// 全部主题菜单图标 + console 主题昼夜切换与三态按钮/资源；所有主题都能通过严格 verify。
#[test]
fn day_night_theme_icons_and_toggle_assets() {
    let p = setup("daynight");
    let repo = project_root();
    for d in ["templates", "static", "i18n", "themes"] {
        copy_dir(&repo.join(d), &p.join(d));
    }
    let base = "https://example.com/blog";
    for theme in ["default", "compact", "paper", "console"] {
        assert!(run(&p, &["config", "set", "theme", theme]).status.success());
        let b = run(&p, &["build", "--base-url", base, "--no-incremental"]);
        assert!(b.status.success(), "{}: {}", theme, stderr(&b));
        let v = run(&p, &["verify", "--base-url", base]);
        assert!(v.status.success(), "{}: {}", theme, stdout(&v));
        let home = fs::read_to_string(p.join("dist/index.html")).unwrap();
        assert!(home.matches("class=\"nav-icon\"").count() >= 4, "{} 菜单缺图标", theme);
        assert!(home.contains("class=\"search-icon\""), "{} 搜索框缺图标", theme);
        assert!(home.contains("toc.js?v="), "{} 未加载 toc.js", theme);
        if theme == "console" {
            assert!(home.contains("id=\"theme-toggle\""), "console 缺主题切换按钮");
            assert!(home.contains("class=\"icon icon-auto\"") || home.contains("icon icon-auto"), "缺 auto 图标");
            assert!(home.contains("class=\"icon icon-light\"") || home.contains("icon icon-light"), "缺 light 图标");
            assert!(home.contains("class=\"icon icon-dark\"") || home.contains("icon icon-dark"), "缺 dark 图标");
            assert!(home.contains("theme.js?v="), "console 缺 theme.js");
            assert!(path_exists(&p.join("dist/static/theme.js")));
            let css = fs::read_to_string(p.join("dist/static/style.css")).unwrap();
            assert!(css.contains("html[data-theme=\"light\"]"), "console 缺白天变量");
            assert!(css.contains("html[data-theme=\"dark\"]"), "console 缺夜晚变量");
            assert!(css.contains("data-theme-mode=\"auto\""), "console 缺三态图标切换规则");
            let js = fs::read_to_string(p.join("dist/static/theme.js")).unwrap();
            assert!(js.contains("markblog-theme") && js.contains("getHours"), "theme.js 应含自动时间规则");
        }
    }
    fs::remove_dir_all(&p).unwrap();
}

fn path_exists(p: &Path) -> bool { p.is_file() }

/// 代码高亮与复制按钮：页面加载 code.js，CSS 提供 token/复制按钮样式，所有主题 base 模板接入。
#[test]
fn code_highlight_and_copy_assets_present() {
    let p = setup("code");
    let repo = project_root();
    for d in ["templates", "static", "i18n", "themes"] {
        copy_dir(&repo.join(d), &p.join(d));
    }
    fs::write(p.join("posts/2026-12-24-code-demo.md"), r#"+++
title = "Code Demo"
date = "2026-12-24"
description = "code"
tags = ["code"]
draft = false
+++

```rust
fn main() {
    let x = 42; // comment
    println!("hi");
}
```

```bash
./scripts/markblog.sh build --base-url https://example.com
```

```toml
title = "demo" # comment
```
"#).unwrap();
    let base = "https://example.com/blog";
    let b = run(&p, &["build", "--base-url", base, "--no-incremental"]);
    assert!(b.status.success(), "{}", stderr(&b));
    let v = run(&p, &["verify", "--base-url", base]);
    assert!(v.status.success(), "{}", stdout(&v));

    let html = fs::read_to_string(p.join("dist/posts/code-demo.html")).unwrap();
    assert!(html.contains("class=\"language-rust\"") && html.contains("class=\"language-bash\""),
        "pulldown-cmark 应输出 language-* 类: {}", html);
    assert!(html.contains("code.js?v="), "文章页应加载 code.js 并带版本号");
    assert!(p.join("dist/static/code.js").is_file());
    let js = fs::read_to_string(p.join("dist/static/code.js")).unwrap();
    for needle in ["navigator.clipboard", "execCommand", "language-", "tok-", "已复制", "复制失败"] {
        assert!(js.contains(needle), "code.js 缺少 {} 逻辑", needle);
    }
    let css = fs::read_to_string(p.join("dist/static/style.css")).unwrap();
    for needle in [".code-copy", ".code-toolbar", ".tok-keyword", ".tok-string", ".tok-comment"] {
        assert!(css.contains(needle), "style.css 缺少 {} 样式", needle);
    }
    for f in ["templates/base.html", "themes/compact/templates/base.html",
              "themes/paper/templates/base.html", "themes/console/templates/base.html"] {
        let src = fs::read_to_string(repo.join(f)).unwrap();
        assert!(src.contains("code.js?v="), "{} 未加载 code.js", f);
    }
    fs::remove_dir_all(&p).unwrap();
}

/// markblog 品牌图标系统与 console 首页视觉：Logo mark、图标 sprite、favicon、终端构建卡片、Feature Grid。
#[test]
fn console_home_visual_icons_and_favicon() {
    let p = setup("visual");
    let repo = project_root();
    for d in ["templates", "static", "i18n", "themes"] {
        copy_dir(&repo.join(d), &p.join(d));
    }
    assert!(run(&p, &["config", "set", "theme", "console"]).status.success());
    let base = "https://example.com/blog";
    let b = run(&p, &["build", "--base-url", base, "--no-incremental"]);
    assert!(b.status.success(), "{}", stderr(&b));
    let v = run(&p, &["verify", "--base-url", base]);
    assert!(v.status.success(), "{}", stdout(&v));

    let home = fs::read_to_string(p.join("dist/index.html")).unwrap();
    for needle in ["class=\"hero-copy\"", "class=\"terminal\"", "class=\"hero-cta\"",
                   "class=\"features\"", "class=\"brand-mark\"", "rel=\"icon\"",
                   "favicon.svg", "icons.svg#i-terminal", "icons.svg#i-shield",
                   "icons.svg#i-home", "icons.svg#i-sun"] {
        assert!(home.contains(needle), "console 首页缺少 {}: {}", needle, &home[..home.len().min(500)]);
    }
    assert_eq!(home.matches("class=\"feature-card\"").count(), 6, "应有 6 张核心能力卡片");
    assert!(home.contains("<use href=\"/blog/static/icons.svg#i-languages\">"));
    assert!(p.join("dist/static/icons.svg").is_file());
    assert!(p.join("dist/static/favicon.svg").is_file());
    let sprite = fs::read_to_string(p.join("dist/static/icons.svg")).unwrap();
    for sym in ["i-home", "i-archive", "i-tag", "i-rss", "i-search", "i-sun", "i-moon",
                "i-auto", "i-terminal", "i-container", "i-shield", "i-git", "i-palette",
                "i-globe", "i-languages", "i-editor", "i-book", "i-copy"] {
        assert!(sprite.contains(&format!("id=\"{}\"", sym)), "icons.svg 缺少 symbol {}", sym);
    }
    let css = fs::read_to_string(p.join("dist/static/style.css")).unwrap();
    assert!(css.contains(".terminal") && css.contains(".feature-card") && css.contains(".hero-cta"));
    for f in ["templates/base.html", "themes/compact/templates/base.html",
              "themes/paper/templates/base.html", "themes/console/templates/base.html"] {
        let src = fs::read_to_string(repo.join(f)).unwrap();
        assert!(src.contains("favicon.svg"), "{} 缺 favicon", f);
        assert!(src.contains("icons.svg#i-home"), "{} 缺图标 sprite 引用", f);
    }
    fs::remove_dir_all(&p).unwrap();
}

/// 方案 A：console 主题自托管 Syne（Latin 子集 woff2 + OFL 许可），中文继续系统字体。
#[test]
fn syne_font_is_self_hosted_for_console() {
    let p = setup("font");
    let repo = project_root();
    for d in ["templates", "static", "i18n", "themes"] {
        copy_dir(&repo.join(d), &p.join(d));
    }
    assert!(run(&p, &["config", "set", "theme", "console"]).status.success());
    let base = "https://example.com/blog";
    let b = run(&p, &["build", "--base-url", base, "--no-incremental"]);
    assert!(b.status.success(), "{}", stderr(&b));
    let v = run(&p, &["verify", "--base-url", base]);
    assert!(v.status.success(), "{}", stdout(&v));

    let font = p.join("dist/static/fonts/syne-latin-variable.woff2");
    assert!(font.is_file(), "构建产物缺少自托管 Syne woff2");
    let bytes = fs::read(&font).unwrap();
    assert!(bytes.len() > 1000 && &bytes[..4] == b"wOF2", "不是合法 woff2 字体");
    assert!(p.join("dist/static/fonts/OFL-Syne.txt").is_file(), "缺少 OFL 许可文件");
    let css = fs::read_to_string(p.join("dist/static/style.css")).unwrap();
    assert!(css.contains("@font-face") && css.contains("font-family: \"Syne\""), "缺少 Syne @font-face");
    assert!(css.contains("syne-latin-variable.woff2") && css.contains("font-display: swap"), "缺少本地字体源/swap");
    assert!(css.contains("--font-display: \"Syne\""), "展示字体栈应指向 Syne");
    let home = fs::read_to_string(p.join("dist/index.html")).unwrap();
    assert!(home.contains("syne-latin-variable.woff2") && home.contains("rel=\"preload\""), "console 应预加载 Syne woff2");
    fs::remove_dir_all(&p).unwrap();
}
