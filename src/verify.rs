use crate::util::{digest_dir, json_str};
use std::fs;
use std::path::{Path, PathBuf};

/// 结构化校验报告：CI 判定看 ok/issues，人看 warnings，比对身份看 digest。
#[derive(Default)]
pub struct VerifyReport {
    pub files: usize,
    pub links: usize,
    pub digest: String,
    pub issues: Vec<String>,
    pub warnings: Vec<String>,
}

impl VerifyReport {
    pub fn ok(&self) -> bool {
        self.issues.is_empty()
    }

    /// 单行 JSON，便于 CI 直接解析，不依赖 serde_json。
    pub fn to_json(&self) -> String {
        let arr = |v: &[String]| -> String {
            format!("[{}]", v.iter().map(|s| json_str(s)).collect::<Vec<_>>().join(","))
        };
        format!(
            "{{\"ok\":{},\"files\":{},\"links\":{},\"digest\":{},\"issues\":{},\"warnings\":{}}}",
            self.ok(),
            self.files,
            self.links,
            json_str(&self.digest),
            arr(&self.issues),
            arr(&self.warnings)
        )
    }
}

/// 一份可托管的 dist/ 至少该有的东西
const REQUIRED: [&str; 11] = [
    "index.html",
    "404.html",
    "robots.txt",
    "rss.xml",
    "sitemap.xml",
    "search-index.json",
    "manifest.json",
    "static/style.css",
    "static/search.js",
    "tags/index.html",
    "archive/index.html",
];

/// 由 base_url 生成的产物：只有它们才该参与"本地地址残留"判定。
/// 正文里合法出现 localhost 不该被误判（与上一轮 {{key}} 误报同源）。
const GENERATED: [&str; 3] = ["rss.xml", "sitemap.xml", "robots.txt"];

fn collect(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    for entry in fs::read_dir(dir).map_err(|e| format!("读取 {:?} 失败: {}", dir, e))? {
        let p = entry.map_err(|e| e.to_string())?.path();
        if p.is_dir() {
            collect(&p, out)?;
        } else {
            out.push(p);
        }
    }
    Ok(())
}

/// 取出 HTML 里所有根相对引用（href/src），外链与锚点不参与检查。
fn root_links(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for kw in ["href=\"", "src=\"", "href='", "src='"] {
        let quote = kw.chars().last().unwrap();
        let mut from = 0;
        while let Some(pos) = text[from..].find(kw) {
            let start = from + pos + kw.len();
            match text[start..].find(quote) {
                Some(end) => {
                    let v = &text[start..start + end];
                    if v.starts_with('/') && !v.starts_with("//") {
                        out.push(v.to_string());
                    }
                    from = start + end + 1;
                }
                None => break,
            }
        }
    }
    out
}

fn rel_name(p: &Path, root: &Path) -> String {
    p.strip_prefix(root)
        .unwrap_or(p)
        .to_string_lossy()
        .replace('\\', "/")
}

/// 从 manifest.json 里取出 digest 字段（零依赖，只认紧凑单行格式）。
fn manifest_digest(text: &str) -> Option<&str> {
    let key = "\"digest\":\"";
    let start = text.find(key)? + key.len();
    let end = text[start..].find('"')? + start;
    Some(&text[start..end])
}

/// 从 manifest.json 里取出 base_url 字段：发布门禁以"产物自己记录的部署地址"为身份来源，
/// 而不是当前配置值——配置可以在构建后被改，产物不会（A14）。
pub fn manifest_base(text: &str) -> Option<&str> {
    let key = "\"base_url\":\"";
    let start = text.find(key)? + key.len();
    let end = text[start..].find('"')? + start;
    Some(&text[start..end])
}

/// 从 base_url 取路径部分（"" 或 "/blog"），与 `Config::base_path` 同义。
fn base_path_of(base: &str) -> String {
    let after = base.find("://").map(|i| &base[i + 3..]).unwrap_or(base);
    match after.find('/') {
        Some(i) => after[i..].trim_end_matches('/').to_string(),
        None => String::new(),
    }
}

/// 对一份完整产物（staging 或 dist）做发布前校验。
/// build 在 commit 之前以 strict=false 调用；verify 命令默认 strict=true。
pub fn check(root: &Path, base: &str, strict: bool) -> Result<VerifyReport, String> {
    if !root.is_dir() {
        return Err(format!("产物目录不存在: {}", root.display()));
    }
    let bp = base_path_of(base);
    let prefix = if bp.is_empty() { String::new() } else { format!("{}/", bp) };
    let mut files = Vec::new();
    collect(root, &mut files)?;
    files.sort();
    let digest = digest_dir(root)?;
    let mut r = VerifyReport {
        files: files.len(),
        digest: digest.clone(),
        ..VerifyReport::default()
    };

    for req in REQUIRED {
        if !root.join(req).is_file() {
            r.issues.push(format!("缺少必需产物: {}", req));
        }
    }

    // 身份一致性：manifest 记录的 digest 必须等于当前目录实际内容
    if let Ok(text) = fs::read_to_string(root.join("manifest.json")) {
        match manifest_digest(&text) {
            Some(d) if d == digest => {}
            Some(d) => r.issues.push(format!(
                "产物内容已被改动: manifest 记录 {}，实际 {}", d, digest
            )),
            None => r.issues.push("manifest.json 缺少 digest 字段".into()),
        }
    }

    for f in &files {
        let rel = rel_name(f, root);
        let Ok(text) = fs::read_to_string(f) else { continue };
        // 模板变量完整性由 template::fill 在渲染期保证（缺失即报错），
        // 这里刻意不扫 `{{`：正文里出现 {{key}} 是合法内容，事后扫描必然误报。
        if f.extension().and_then(|s| s.to_str()) == Some("html") {
            for link in root_links(&text) {
                r.links += 1;
                let clean = link.split(|c| c == '?' || c == '#').next().unwrap_or("");
                // 子路径部署时站内链接必须带 base_path 前缀，否则托管方会在根路径 404
                let stripped = if bp.is_empty() {
                    Some(clean)
                } else if clean == bp {
                    Some("")
                } else {
                    clean.strip_prefix(&prefix)
                };
                let Some(path_only) = stripped else {
                    r.issues.push(format!(
                        "{}: 链接 {} 缺少子路径前缀 {}（部署在 {} 下会 404）", rel, link, bp, bp
                    ));
                    continue;
                };
                let relp = path_only.trim_start_matches('/');
                let target = root.join(relp);
                let exists = if relp.is_empty() || relp.ends_with('/') {
                    target.join("index.html").is_file()
                } else {
                    target.is_file()
                };
                if !exists {
                    r.issues.push(format!("{}: 链接 {} 没有对应产物", rel, link));
                }
            }
        }
    }

    // 只检查由 base_url 生成的三份产物，避免把正文里合法的 localhost 当残留
    let mut local_files = Vec::new();
    for name in GENERATED {
        if let Ok(text) = fs::read_to_string(root.join(name)) {
            if text.contains("localhost") || text.contains("127.0.0.1") {
                local_files.push(name);
            }
        }
    }
    if !local_files.is_empty() {
        if strict {
            r.issues.push(format!(
                "发布态产物残留本地地址: {}（请 build --base-url <线上域名>）",
                local_files.join(", ")
            ));
        } else if base.contains("localhost") || base.contains("127.0.0.1") {
            r.warnings.push(format!(
                "{} 含本地地址，仅供本地预览；上线请加 --base-url <线上域名>",
                local_files.join(", ")
            ));
        } else {
            r.issues.push(format!(
                "{} 残留本地地址，与 base_url={} 不一致",
                local_files.join(", "), base
            ));
        }
    }

    // 严格模式下，这三份产物必须确实是用传入的 base 生成的
    if strict {
        for name in GENERATED {
            if let Ok(text) = fs::read_to_string(root.join(name)) {
                if !text.contains(base) {
                    r.issues.push(format!("{} 不含 base_url={}，产物与部署地址不匹配", name, base));
                }
            }
        }
    }
    Ok(r)
}
