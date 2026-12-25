use crate::util;
use pulldown_cmark::{html, Options, Parser};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Meta {
    pub title: String,
    pub date: String,
    pub description: String,
    pub tags: Vec<String>,
    pub draft: bool,
}

impl Default for Meta {
    fn default() -> Self {
        Self {
            // 不用 "Untitled" 之类的哨兵值：那是合法标题，不能用它判定"缺失"
            title: String::new(),
            date: String::new(),
            description: String::new(),
            tags: Vec::new(),
            draft: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Post {
    pub slug: String,
    pub meta: Meta,
    pub body_md: String,
}

/// HTML 转义：所有进入 HTML 文本/属性上下文的外部字符串都必须经过这里。
pub fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

/// 去掉行内 Markdown 标记，供搜索索引抽取纯文本。
/// 链接只保留可见文字，不把 URL 混进可搜索内容。
fn strip_inline(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '`' | '*' | '_' | '~' | '[' => {}
            ']' => {
                if it.peek() == Some(&'(') {
                    it.next();
                    while let Some(x) = it.next() {
                        if x == ')' {
                            break;
                        }
                    }
                }
            }
            _ => out.push(c),
        }
    }
    out
}

/// Markdown -> HTML，开启表格、脚注、删除线、任务列表、标题属性。
pub fn markdown_to_html(md: &str) -> String {
    let mut opts = Options::empty();
    opts.insert(Options::ENABLE_TABLES);
    opts.insert(Options::ENABLE_FOOTNOTES);
    opts.insert(Options::ENABLE_STRIKETHROUGH);
    opts.insert(Options::ENABLE_TASKLISTS);
    opts.insert(Options::ENABLE_HEADING_ATTRIBUTES);
    opts.insert(Options::ENABLE_SMART_PUNCTUATION);
    let parser = Parser::new_ext(md, opts);
    let mut out = String::new();
    html::push_html(&mut out, parser);
    out
}

/// 文件名 -> slug：`2026-12-22-hello.md` => `hello`，再统一 ASCII 规范化。
/// 公开给内容写路径：id 就是文件名派生的 slug，二者必须同源（A14 展示值等于事实）。
pub fn slug_from_path(path: &Path) -> String {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("post");
    // 去掉形如 YYYY-MM-DD- 的日期前缀（get 防止非 UTF-8 边界）
    let rest = if stem.len() > 11 && stem.as_bytes()[4] == b'-' && stem.as_bytes()[7] == b'-' {
        stem.get(11..).unwrap_or(stem)
    } else {
        stem
    };
    util::ascii_slug(rest)
}

impl Post {
    pub fn read(path: &Path) -> Result<Self, String> {
        let raw = fs::read_to_string(path).map_err(|e| format!("读取 {:?} 失败: {}", path, e))?;
        // 统一换行后重新做一次自有字符串的解析，避免悬垂引用
        let normalized = raw.trim_start_matches('\u{feff}').replace("\r\n", "\n");
        let (fm, body) = match normalized.strip_prefix("+++\n") {
            Some(rest) => {
                if let Some(end) = rest.find("\n+++\n") {
                    (Some(rest[..end].to_string()), rest[end + 5..].to_string())
                } else if let Some(end) = rest.find("\n+++") {
                    (Some(rest[..end].to_string()), rest[end + 4..].to_string())
                } else {
                    (None, normalized.clone())
                }
            }
            None => (None, normalized.clone()),
        };
        let meta: Meta = match fm {
            Some(s) => toml::from_str(&s).map_err(|e| format!("{:?} 的 frontmatter 无效: {}", path, e))?,
            None => Meta::default(),
        };
        Ok(Self {
            slug: slug_from_path(path),
            meta,
            body_md: body,
        })
    }

    /// fail fast：坏内容不许静默变成坏页面，错误信息一律带文件路径。
    pub fn validate(&self, path: &Path) -> Result<(), String> {
        let label = path.display();
        let title = self.meta.title.trim();
        if title.is_empty() {
            return Err(format!(
                "{}: frontmatter 缺少有效 title（须用 +++ ... +++ 并指定 title）",
                label
            ));
        }
        if !util::is_valid_date(self.meta.date.trim()) {
            return Err(format!(
                "{}: date 非法 {:?}，要求 YYYY-MM-DD 且为真实存在的日期",
                label, self.meta.date
            ));
        }
        for t in &self.meta.tags {
            if t.trim().is_empty() {
                return Err(format!("{}: tags 中存在空标签", label));
            }
        }
        Ok(())
    }

    pub fn url(&self) -> String {
        format!("/posts/{}.html", self.slug)
    }

    /// 供构建期搜索索引使用的纯文本（去 Markdown 标记，限长）。
    /// 中文无需分词：前端做子串匹配即可命中。
    pub fn search_text(&self, limit: usize) -> String {
        let mut buf = String::new();
        for line in self.body_md.lines() {
            let mut s = line.trim().to_string();
            if s.starts_with("```") || s.starts_with("---") {
                continue;
            }
            while s.starts_with('#') || s.starts_with('>') || s.starts_with('-')
                || s.starts_with('*') || s.starts_with('+')
            {
                s = s[1..].trim_start().to_string();
            }
            buf.push_str(&strip_inline(&s));
            buf.push(' ');
        }
        buf.chars().take(limit).collect()
    }

    pub fn summary(&self) -> String {
        if !self.meta.description.is_empty() {
            return self.meta.description.clone();
        }
        // 从 Markdown 正文里截取一段纯文本作为摘要
        let plain: String = self
            .body_md
            .lines()
            .filter(|l| !l.trim_start().starts_with('#') && !l.trim().is_empty())
            .take(3)
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(160)
            .collect();
        plain
    }
}

/// 按 slug 反查 posts/ 下的源文件。id 来自 URL，已由 dispatch 做单层片段校验；
/// 与 `load_posts` 共用 `slug_from_path`，避免写路径自己发明一套 id → 文件的映射。
pub fn find_path(root: &Path, id: &str) -> Option<PathBuf> {
    let dir = root.join("posts");
    let mut hits: Vec<PathBuf> = fs::read_dir(&dir).ok()?.flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("md"))
        .filter(|p| slug_from_path(p) == id)
        .collect();
    hits.sort();
    hits.into_iter().next()
}

/// 扫描 posts/ 下的所有 .md，按日期倒序（日期相同则按文件名倒序）。
/// 校验覆盖所有文件（含草稿）：草稿终会发布，问题应尽早暴露。
pub fn load_posts(root: &Path, include_drafts: bool) -> Result<Vec<Post>, String> {
    let dir = root.join("posts");
    let mut paths: Vec<PathBuf> = Vec::new();
    if dir.exists() {
        for entry in fs::read_dir(&dir).map_err(|e| format!("读取 posts/ 失败: {}", e))? {
            let p = entry.map_err(|e| e.to_string())?.path();
            if p.extension().and_then(|s| s.to_str()) == Some("md") {
                paths.push(p);
            }
        }
    }
    paths.sort_by(|a, b| b.file_name().cmp(&a.file_name()));

    let mut posts = Vec::new();
    let mut seen: BTreeMap<String, PathBuf> = BTreeMap::new();
    for p in paths {
        let post = Post::read(&p)?;
        post.validate(&p)?;
        if let Some(prev) = seen.insert(post.slug.clone(), p.clone()) {
            return Err(format!(
                "slug 冲突: {} 与 {} 都生成 '{}'（请改用不同的文件名后缀，或合并两篇文章）",
                prev.display(),
                p.display(),
                post.slug
            ));
        }
        if post.meta.draft && !include_drafts {
            continue;
        }
        posts.push(post);
    }
    posts.sort_by(|a, b| b.meta.date.cmp(&a.meta.date).then(a.slug.cmp(&b.slug)));
    Ok(posts)
}

/// TOC 条目：标题层级（2/3）、锚点 id、纯文本标题。
pub struct TocEntry {
    pub level: u8,
    pub id: String,
    pub text: String,
}

fn html_to_text(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">")
        .replace("&quot;", "\"").replace("&#39;", "'").replace("&nbsp;", " ")
        .split_whitespace().collect::<Vec<_>>().join(" ")
}

fn extract_attr_id(attrs: &str) -> Option<String> {
    let mut rest = attrs;
    while let Some(pos) = rest.find("id=") {
        let after = &rest[pos + 3..];
        let mut chars = after.chars();
        if let Some(q) = chars.next() {
            if q == '"' || q == '\'' {
                if let Some(end) = after[1..].find(q) {
                    return Some(after[1..1 + end].to_string());
                }
            }
        }
        rest = &after;
    }
    None
}

/// v0.7.x TOC：在渲染后的文章 HTML 里给 h2/h3 注入稳定 id，并返回目录条目。
/// 只在配置 `toc = "on"` 时调用；`toc = "off"` 走旧路径，保证旧 digest 不变。
pub fn add_heading_anchors(html: &str) -> (String, Vec<TocEntry>) {
    use std::collections::BTreeMap;
    let mut out = String::with_capacity(html.len() + 256);
    let mut toc: Vec<TocEntry> = Vec::new();
    let mut used: BTreeMap<String, usize> = BTreeMap::new();
    let mut i = 0usize;
    while i < html.len() {
        let rem = &html[i..];
        let candidates = ["<h2", "<h3"];
        let mut best: Option<(usize, u8, &str)> = None;
        for cand in candidates {
            if let Some(pos) = rem.find(cand) {
                let abs = i + pos;
                let level = if cand == "<h2" { 2u8 } else { 3u8 };
                let after_ch = html[abs + cand.len()..].chars().next();
                if matches!(after_ch, Some('>') | Some(' ') | Some('\t') | Some('\n') | Some('\r')) {
                    if best.map(|(p, _, _)| abs < p).unwrap_or(true) {
                        best = Some((abs, level, cand));
                    }
                }
            }
        }
        let Some((pos, level, cand)) = best else {
            out.push_str(rem);
            break;
        };
        out.push_str(&html[i..pos]);
        let gt_rel = match html[pos + cand.len()..].find('>') {
            Some(x) => x,
            None => { out.push_str(&html[pos..]); break; }
        };
        let gt = pos + cand.len() + gt_rel;
        let open_tag = &html[pos..=gt];
        let attrs = &html[pos + cand.len()..gt];
        let close_tag = format!("</h{}>", level);
        let inner_start = gt + 1;
        let close_rel = match html[inner_start..].find(&close_tag) {
            Some(x) => x,
            None => { out.push_str(&html[pos..]); break; }
        };
        let close_start = inner_start + close_rel;
        let inner = &html[inner_start..close_start];
        let text = html_to_text(inner);

        let (id, new_open) = if let Some(existing) = extract_attr_id(attrs) {
            used.entry(existing.clone()).or_insert(1);
            (existing, open_tag.to_string())
        } else {
            let base = format!("sec-{}", util::ascii_slug(if text.is_empty() { "section" } else { &text }));
            let mut id = base.clone();
            let mut n = 1usize;
            while used.contains_key(&id) {
                n += 1;
                id = format!("{}-{}", base, n);
            }
            used.insert(id.clone(), 1);
            let new_open = format!("<h{} id=\"{}\"{}>", level, id, attrs);
            (id, new_open)
        };
        if !text.is_empty() {
            toc.push(TocEntry { level, id, text });
        }
        out.push_str(&new_open);
        out.push_str(inner);
        out.push_str(&close_tag);
        i = close_start + close_tag.len();
    }
    (out, toc)
}
