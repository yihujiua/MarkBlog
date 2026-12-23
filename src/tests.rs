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
