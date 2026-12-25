//! 纯函数单元测试：这些函数在架构里位于叶子层，不依赖网络与全局状态。
use crate::template::fill;
use crate::util::{
    ascii_slug, digest_dir, is_valid_date, json_str, parse_utc_offset, rfc822_date, sha256_hex,
    today_at,
};
use crate::verify;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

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


/// A16 / G-META 薄层：元门禁自身的接线不能被悄悄拆掉。
/// 用 include_str! 把 CI 资产编译期嵌入——CI 资产被删会直接编译失败；
/// 与 scripts/check_gates.py 共同构成"检查检查者"，信任根到此终止、不再递归。
#[test]
fn gate_registry_is_wired_and_unique() {
    let sh = include_str!("../scripts/ci.sh");
    let yml = include_str!("../.github/workflows/ci.yml");
    let reg = include_str!("../scripts/gates.json");
    let _cli_surface = include_str!("../scripts/check_cli_surface.py");
    let _docs = include_str!("../scripts/check_docs.py");
    let ids: Vec<&str> = reg.split("\"id\":").skip(1)
        .map(|s| s.split('"').nth(1).unwrap()).collect();
    assert!(ids.len() >= 8, "门禁注册表不得为空");
    let mut uniq = ids.clone();
    uniq.sort_unstable();
    uniq.dedup();
    assert_eq!(uniq.len(), ids.len(), "门禁 id 必须唯一");
    for required in ["G-TEST", "G-BUILD", "G-VERIFY", "G-IDENTITY", "G-CLI-SURFACE",
                     "G-CI-IDENTITY", "G-DOCS", "G-META"] {
        assert!(ids.contains(&required), "缺少门禁 {}", required);
    }
    for (name, text) in [("scripts/ci.sh", sh), (".github/workflows/ci.yml", yml)] {
        assert!(text.contains("check_gates.py"), "{} 未接上元门禁", name);
        for id in &ids {
            assert!(text.contains(&format!("# GATE: {}", id)),
                "{} 缺少门禁标记 {}", name, id);
        }
    }
}

/// scaffold 内嵌的模板/静态资源/i18n/主题必须与仓库文件逐字节一致，防 `init` 与仓库漂移。
#[test]
fn scaffold_embedded_assets_match_repo() {
    use crate::scaffold;
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut checked = 0;
    for (rel, content) in scaffold::FILES {
        if *rel == "blog.toml" || rel.starts_with("posts/") {
            continue;
        }
        let disk = fs::read(root.join(rel)).unwrap_or_else(|e| panic!("缺文件 {}: {}", rel, e));
        assert_eq!(disk, content.as_bytes(), "内嵌资源与仓库文件不一致: {}", rel);
        checked += 1;
    }
    for (rel, bytes) in scaffold::BINARY_FILES {
        let disk = fs::read(root.join(rel)).unwrap_or_else(|e| panic!("缺文件 {}: {}", rel, e));
        assert_eq!(disk, *bytes, "内嵌二进制资源与仓库文件不一致: {}", rel);
        checked += 1;
    }
    assert!(checked >= 10, "有效内嵌资产太少: {}", checked);

    // 反向：仓库里这些目录下的每个文件都必须被 scaffold 收录
    for dir in ["templates", "static", "i18n", "themes/compact", "themes/paper", "themes/console"] {
        fn walk(base: &PathBuf, dir: &PathBuf, out: &mut Vec<String>) {
            for e in fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() { walk(base, &p, out); }
                else {
                    out.push(p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/"));
                }
            }
        }
        let mut files = Vec::new();
        walk(&root, &root.join(dir), &mut files);
        for rel in files {
            assert!(scaffold::FILES.iter().any(|(r, _)| *r == rel)
                    || scaffold::BINARY_FILES.iter().any(|(r, _)| *r == rel),
                "scaffold 漏收仓库资源: {}", rel);
        }
    }
}

/// 配置写路径：--dry-run 不改文件，真正 set 原子写回且能被 Config::load 读回。
#[test]
fn config_set_writes_and_validates() {
    use crate::config;
    let p = sandbox("config-set");
    fs::write(p.join("blog.toml"), "title = \"Old\"\nbase_url = \"https://example.com\"\n").unwrap();
    let diff = config::set_value(&p, "title", "New Title", true).unwrap();
    assert!(diff.contains("Old") && diff.contains("New Title"), "{}", diff);
    let before = fs::read_to_string(p.join("blog.toml")).unwrap();
    assert!(before.contains("Old"), "dry-run 不得落盘");
    config::set_value(&p, "title", "New Title", false).unwrap();
    let raw = fs::read_to_string(p.join("blog.toml")).unwrap();
    assert!(raw.contains("title = \"New Title\""), "{}", raw);
    assert!(!raw.contains("Old"), "{}", raw);
    assert_eq!(config::Config::load(&p).unwrap().title, "New Title");
    // 非法值拒绝且不落盘
    let bad = config::set_value(&p, "page_size", "0", false);
    assert!(bad.is_err());
    assert_eq!(fs::read_to_string(p.join("blog.toml")).unwrap(), raw);
    let bad_key = config::set_value(&p, "bogus", "x", false);
    assert!(bad_key.is_err());
    fs::remove_dir_all(&p).unwrap();
}

/// G-DOCS 薄层：编译期嵌入必需文档，文档被删会直接编译失败（与 scripts/check_docs.py 互补）。
#[test]
fn docs_entries_embed_required_docs() {
    let docs = [
        include_str!("../README.md"),
        include_str!("../docs/README.md"),
        include_str!("../docs/user/INSTALL.md"),
        include_str!("../docs/user/QUICKSTART.md"),
        include_str!("../docs/user/CONTENT.md"),
        include_str!("../docs/user/CONFIG.md"),
        include_str!("../docs/user/DEPLOY.md"),
        include_str!("../docs/user/DOCKER.md"),
        include_str!("../docs/user/EMACS.md"),
        include_str!("../docs/user/PUBLISH.md"),
    ];
    assert!(docs.iter().all(|d| !d.trim().is_empty()), "必需文档不得为空");
    for cmd in ["markblog init", "markblog new", "markblog list", "markblog show",
                "markblog edit", "markblog delete", "markblog validate", "markblog assets",
                "markblog config", "markblog build", "markblog verify", "markblog serve", "markblog publish",
                "markblog doctor", "markblog clean", "markblog --version"] {
        assert!(docs[0].contains(cmd), "README 缺少命令说明: {}", cmd);
    }
}
