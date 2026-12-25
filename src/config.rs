use serde::Deserialize;
use std::fs;
use std::path::Path;

/// 配置项 schema：一处声明，多处消费（CLI 表单 / 校验 / 缓存键 / 来源报告）。
/// `affects_cache` 即"影响范围"——它驱动增量缓存键，取代过去逐一拼字段的写法。
#[derive(Clone, Copy)]
pub struct ConfigField {
    pub key: &'static str,
    pub ty: &'static str,
    pub group: &'static str,
    pub i18n_key: &'static str,
    pub affects_cache: bool,
    pub sensitive: bool,
}

pub const CONFIG_SCHEMA: &[ConfigField] = &[
    ConfigField { key: "title", ty: "string", group: "site", i18n_key: "cfg_title", affects_cache: true, sensitive: false },
    ConfigField { key: "description", ty: "string", group: "site", i18n_key: "cfg_description", affects_cache: true, sensitive: false },
    ConfigField { key: "author", ty: "string", group: "site", i18n_key: "cfg_author", affects_cache: true, sensitive: false },
    ConfigField { key: "base_url", ty: "url", group: "site", i18n_key: "cfg_base_url", affects_cache: true, sensitive: false },
    ConfigField { key: "language", ty: "enum", group: "theme-i18n", i18n_key: "cfg_language", affects_cache: true, sensitive: false },
    ConfigField { key: "page_size", ty: "int", group: "content", i18n_key: "cfg_page_size", affects_cache: true, sensitive: false },
    ConfigField { key: "theme", ty: "enum", group: "theme-i18n", i18n_key: "cfg_theme", affects_cache: true, sensitive: false },
    ConfigField { key: "utc_offset", ty: "string", group: "site", i18n_key: "cfg_utc_offset", affects_cache: true, sensitive: false },
    ConfigField { key: "tag_page_size", ty: "int", group: "content", i18n_key: "cfg_tag_page_size", affects_cache: true, sensitive: false },
    ConfigField { key: "archive_layout", ty: "enum", group: "content", i18n_key: "cfg_archive_layout", affects_cache: true, sensitive: false },
    ConfigField { key: "search_excerpt_chars", ty: "int", group: "content", i18n_key: "cfg_search_excerpt_chars", affects_cache: true, sensitive: false },
    ConfigField { key: "toc", ty: "enum", group: "content", i18n_key: "cfg_toc", affects_cache: true, sensitive: false },
];

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Config {
    pub title: String,
    pub description: String,
    pub author: String,
    pub base_url: String,
    pub language: String,
    pub page_size: usize,
    pub theme: String,
    /// 本地时区偏移（"+08:00"）：决定 `new` 的默认日期与页脚年份，不依赖平台时区 API。
    pub utc_offset: String,
    /// 标签页每页文章数；0 = 不翻页（旧行为，保默认 digest 兼容）。
    pub tag_page_size: usize,
    /// 归档布局：single = 单页全部年份（旧行为）/ year = 年份索引 + 每年独立页面。
    pub archive_layout: String,
    /// 搜索索引每篇正文摘录的字符上限（600 = 旧行为）。
    pub search_excerpt_chars: usize,
    /// 文章目录：off = 不生成（旧行为，保默认 digest 兼容）/ on = 标题锚点 + 右侧 TOC。
    pub toc: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            title: "My Blog".into(),
            description: "Written in Markdown".into(),
            author: "Anonymous".into(),
            base_url: "http://localhost:8080".into(),
            language: "zh-CN".into(),
            page_size: 10,
            theme: "default".into(),
            utc_offset: "+08:00".into(),
            tag_page_size: 0,
            archive_layout: "single".into(),
            search_excerpt_chars: 600,
            toc: "off".into(),
        }
    }
}

impl Config {
    /// 只加载 default + blog.toml 两层。纯 CLI 产品没有 UI 覆盖层（A23）。
    pub fn load(root: &Path) -> Result<Self, String> {
        let path = root.join("blog.toml");
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(&path).map_err(|e| format!("读取 {:?} 失败: {}", path, e))?;
        let mut cfg: Self = toml::from_str(&raw).map_err(|e| format!("解析 blog.toml 失败: {}", e))?;
        cfg.validate()?;
        Ok(cfg)
    }

    /// 一处校验、多处消费：手改 blog.toml 与 `config set` 写入都过同一套规则。
    pub fn validate(&mut self) -> Result<(), String> {
        if self.theme.trim().is_empty() || self.theme.contains('/') || self.theme.contains('\\')
            || self.theme.starts_with('.')
        {
            return Err(format!("theme 非法: {:?}（只允许单层目录名）", self.theme));
        }
        crate::util::parse_utc_offset(&self.utc_offset)?;
        if !matches!(self.archive_layout.as_str(), "single" | "year") {
            return Err(format!("archive_layout 非法: {:?}（可用 single|year）", self.archive_layout));
        }
        if self.page_size == 0 {
            return Err("page_size 必须大于 0".into());
        }
        if self.search_excerpt_chars == 0 {
            return Err("search_excerpt_chars 必须大于 0".into());
        }
        if !matches!(self.toc.as_str(), "off" | "on") {
            return Err(format!("toc 非法: {:?}（可用 off|on）", self.toc));
        }
        self.set_base_url(None)
    }

    /// 本地时区偏移（分钟）。load 已校验格式，这里失败只会出现在手改 Config 的场景。
    pub fn offset_minutes(&self) -> i32 {
        crate::util::parse_utc_offset(&self.utc_offset).unwrap_or(0)
    }

    /// base_url 的路径部分：""（根域名）或 "/blog"（子路径部署）。
    /// HTML 里的站内链接必须带这个前缀，否则托管在子路径时全部 404。
    pub fn base_path(&self) -> String {
        let b = self.base();
        let after_scheme = b.find("://").map(|i| &b[i + 3..]).unwrap_or(b);
        match after_scheme.find('/') {
            Some(i) => after_scheme[i..].trim_end_matches('/').to_string(),
            None => String::new(),
        }
    }

    /// 命令行覆盖优先，随后统一规范化并校验。
    /// RSS / sitemap 只认绝对地址：本地预览由 serve 传入 127.0.0.1，线上由 --base-url 传入。
    pub fn set_base_url(&mut self, override_url: Option<&str>) -> Result<(), String> {
        if let Some(u) = override_url {
            self.base_url = u.to_string();
        }
        let u = self.base_url.trim().trim_end_matches('/');
        let host = u
            .strip_prefix("http://")
            .or_else(|| u.strip_prefix("https://"))
            .ok_or_else(|| {
                format!("base_url 非法: {:?}（要求 http:// 或 https:// 开头的绝对地址）", self.base_url)
            })?;
        // robots.txt 的 Sitemap 行不经过 HTML 转义，URL 里出现空白或尖括号能注入内容
        if host.is_empty() || host.starts_with('/')
            || u.chars().any(|c| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\''))
        {
            return Err(format!("base_url 非法: {:?}（缺少主机名或含非法字符）", self.base_url));
        }
        self.base_url = u.to_string();
        Ok(())
    }

    /// 已规范化、无尾部斜杠，可直接拼接 `/posts/...`。
    pub fn base(&self) -> &str {
        self.base_url.trim_end_matches('/')
    }

    /// schema 驱动取值：CLI 覆盖已写入 self.base_url，因此这里拿到的是最终值。
    pub fn value(&self, key: &str) -> Option<String> {
        Some(match key {
            "title" => self.title.clone(),
            "description" => self.description.clone(),
            "author" => self.author.clone(),
            "base_url" => self.base().to_string(),
            "language" => self.language.clone(),
            "page_size" => self.page_size.to_string(),
            "theme" => self.theme.clone(),
            "utc_offset" => self.utc_offset.clone(),
            "tag_page_size" => self.tag_page_size.to_string(),
            "archive_layout" => self.archive_layout.clone(),
            "search_excerpt_chars" => self.search_excerpt_chars.to_string(),
            "toc" => self.toc.clone(),
            _ => return None,
        })
    }

    /// 影响范围驱动增量缓存键：只输出标记了 affects_cache 的字段，按 key 稳定排序。
    /// 新增配置项只要改 CONFIG_SCHEMA 一处，缓存逻辑无需跟随修改（G4 的具体落地）。
    pub fn cache_affecting(&self) -> Vec<(&'static str, String)> {
        let mut v: Vec<(&'static str, String)> = CONFIG_SCHEMA
            .iter()
            .filter(|f| f.affects_cache)
            .filter_map(|f| self.value(f.key).map(|val| (f.key, val)))
            .collect();
        v.sort_by(|a, b| a.0.cmp(b.0));
        v
    }
}

/// 校验 schema 键是否存在；所有 `config` 子命令共用。
pub fn schema_field(key: &str) -> Result<&'static ConfigField, String> {
    CONFIG_SCHEMA.iter().find(|f| f.key == key)
        .ok_or_else(|| format!("配置字段不在 CONFIG_SCHEMA 白名单内: {}（可用 {}）",
            key, CONFIG_SCHEMA.iter().map(|f| f.key).collect::<Vec<_>>().join(", ")))
}

/// 按 schema 类型解析并写入 Config 对象，不落盘。
fn apply_value(cfg: &mut Config, key: &str, raw: &str) -> Result<(), String> {
    let f = schema_field(key)?;
    match (f.ty, key) {
        ("int", "page_size") => {
            let n = raw.trim().parse::<usize>()
                .map_err(|_| format!("{} 必须是正整数: {:?}", key, raw))?;
            if n == 0 { return Err(format!("{} 必须大于 0", key)) }
            cfg.page_size = n;
        }
        ("int", "tag_page_size") => {
            cfg.tag_page_size = raw.trim().parse::<usize>()
                .map_err(|_| format!("{} 必须是非负整数: {:?}", key, raw))?;
        }
        ("int", "search_excerpt_chars") => {
            let n = raw.trim().parse::<usize>()
                .map_err(|_| format!("{} 必须是正整数: {:?}", key, raw))?;
            if n == 0 { return Err(format!("{} 必须大于 0", key)) }
            cfg.search_excerpt_chars = n;
        }
        ("enum", "archive_layout") => {
            let v = raw.trim();
            if !matches!(v, "single" | "year") {
                return Err(format!("archive_layout 非法: {:?}（可用 single|year）", raw));
            }
            cfg.archive_layout = v.to_string();
        }
        ("enum", "toc") => {
            let v = raw.trim();
            if !matches!(v, "off" | "on") {
                return Err(format!("toc 非法: {:?}（可用 off|on）", raw));
            }
            cfg.toc = v.to_string();
        }
        ("url", _) => {
            cfg.set_base_url(Some(raw.trim()))?;
        }
        ("enum", "language") => {
            let v = raw.trim();
            if v.is_empty() || v.contains('/') || v.contains('\\') || v.starts_with('.')
                || !v.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            {
                return Err(format!("language 非法: {:?}（只允许字母/数字/-/_）", raw));
            }
            cfg.language = v.to_string();
        }
        ("enum", "theme") => {
            let v = raw.trim();
            if v.is_empty() || v.contains('/') || v.contains('\\') || v.starts_with('.') {
                return Err(format!("theme 非法: {:?}（只允许单层目录名）", raw));
            }
            cfg.theme = v.to_string();
        }
        (_, "title") => cfg.title = raw.to_string(),
        (_, "description") => cfg.description = raw.to_string(),
        (_, "author") => cfg.author = raw.to_string(),
        (_, "utc_offset") => {
            crate::util::parse_utc_offset(raw)?;
            cfg.utc_offset = raw.trim().to_string();
        }
        _ => return Err(format!("配置字段不支持写入: {}", key)),
    }
    Ok(())
}

/// blog.toml 里显式出现的键（用于 `config list` 标注来源层）。
fn blog_toml_keys(root: &Path) -> Vec<String> {
    let path = root.join("blog.toml");
    let Ok(raw) = fs::read_to_string(&path) else { return Vec::new() };
    let Ok(v) = toml::from_str::<toml::Value>(&raw) else { return Vec::new() };
    let Some(t) = v.as_table() else { return Vec::new() };
    t.keys().cloned().collect()
}

/// 把值渲染成 TOML 字面量：字符串用 `json_str`（TOML basic string 与 JSON 转义同构），整数原样。
fn toml_literal(key: &str, value: &str) -> Result<String, String> {
    let f = schema_field(key)?;
    match f.ty {
        "int" => {
            let n = value.trim().parse::<usize>()
                .map_err(|_| format!("{} 必须是正整数: {:?}", key, value))?;
            if n == 0 && key != "tag_page_size" { return Err(format!("{} 必须大于 0", key)) }
            Ok(n.to_string())
        }
        _ => Ok(crate::util::json_str(value)),
    }
}

/// 行级更新 blog.toml，保留注释与其它行的顺序；缺失键追加到末尾。
fn render_updated_toml(original: &str, key: &str, literal: &str) -> String {
    let mut lines: Vec<String> = original.lines().map(|s| s.to_string()).collect();
    let mut replaced = false;
    for line in &mut lines {
        let t = line.trim_start();
        if let Some(rest) = t.strip_prefix(key) {
            let rest = rest.trim_start();
            if let Some(after) = rest.strip_prefix('=') {
                let _ = after;
                let indent = &line[..line.len() - t.len()];
                *line = format!("{}{} = {}", indent, key, literal);
                replaced = true;
                break;
            }
        }
    }
    if !replaced {
        lines.push(format!("{} = {}", key, literal));
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

fn atomic_write(path: &Path, text: &str) -> Result<(), String> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("blog.toml");
    let tmp = parent.join(format!(".{}.tmp", name));
    let bak = parent.join(format!(".{}.old", name));
    fs::write(&tmp, text).map_err(|e| format!("写配置暂存失败: {}", e))?;
    let _ = fs::remove_file(&bak);
    let had = path.exists();
    if had {
        if let Err(e) = fs::rename(path, &bak) {
            let _ = fs::remove_file(&tmp);
            return Err(format!("备份旧配置失败: {}", e));
        }
    }
    if let Err(e) = fs::rename(&tmp, path) {
        if had { let _ = fs::rename(&bak, path); }
        let _ = fs::remove_file(&tmp);
        return Err(format!("提交配置失败: {}", e));
    }
    let _ = fs::remove_file(&bak);
    Ok(())
}

/// `config set <key> <value>`：校验通过才原子写 `blog.toml`；`dry_run` 只返回 diff。
/// 失败一律不落盘；调用方把校验失败映射为退出码 2。
pub fn set_value(root: &Path, key: &str, value: &str, dry_run: bool) -> Result<String, String> {
    let current = Config::load(root)?;
    let mut desired = current.clone();
    apply_value(&mut desired, key, value)?;
    desired.validate()?;
    let old_val = current.value(key).unwrap_or_default();
    let new_val = desired.value(key).unwrap_or_default();
    let diff = format!("{}: {} -> {}", key, old_val, new_val);
    if dry_run {
        return Ok(diff);
    }
    if old_val == new_val {
        return Ok(format!("{}（未变化）", diff));
    }
    let literal = toml_literal(key, &new_val)?;
    let path = root.join("blog.toml");
    let original = fs::read_to_string(&path).unwrap_or_default();
    let updated = render_updated_toml(&original, key, &literal);
    // 二次解析校验：渲染结果必须能被 Config::load 等价读回
    let reparsed: Config = toml::from_str(&updated)
        .map_err(|e| format!("生成的 blog.toml 无法解析（未写入）: {}", e))?;
    let mut check = reparsed;
    check.validate().map_err(|e| format!("生成的配置未通过校验（未写入）: {}", e))?;
    atomic_write(&path, &updated)?;
    Ok(diff)
}

/// `config get <key>`
pub fn get_value(root: &Path, key: &str) -> Result<String, String> {
    schema_field(key)?;
    let cfg = Config::load(root)?;
    cfg.value(key).ok_or_else(|| format!("配置字段无值: {}", key))
}

/// `config list` 的机器可读数据：每个字段的生效值、类型、来源层与缓存影响标记。
pub fn list_json(root: &Path) -> Result<String, String> {
    let cfg = Config::load(root)?;
    let explicit = blog_toml_keys(root);
    let items: Vec<String> = CONFIG_SCHEMA.iter().map(|f| {
        let value = cfg.value(f.key).unwrap_or_default();
        let source = if explicit.iter().any(|k| k == f.key) { "blog.toml" } else { "default" };
        let default = Config::default().value(f.key).unwrap_or_default();
        format!(
            "{{\"key\":{},\"value\":{},\"default\":{},\"type\":{},\"group\":{},\"i18n_key\":{},\"sensitive\":{},\"source\":{},\"affects_cache\":{}}}",
            crate::util::json_str(f.key), crate::util::json_str(&value),
            crate::util::json_str(&default), crate::util::json_str(f.ty),
            crate::util::json_str(f.group), crate::util::json_str(f.i18n_key),
            f.sensitive, crate::util::json_str(source), f.affects_cache
        )
    }).collect();
    Ok(format!("{{\"fields\":[{}]}}", items.join(",")))
}

/// `config list` 的人类可读表格。
pub fn list_human(root: &Path) -> Result<String, String> {
    let cfg = Config::load(root)?;
    let explicit = blog_toml_keys(root);
    let mut out = String::new();
    for f in CONFIG_SCHEMA {
        let v = cfg.value(f.key).unwrap_or_default();
        let src = if explicit.iter().any(|k| k == f.key) { "blog.toml" } else { "default" };
        out.push_str(&format!("{:<12} = {:<32} ({}, {})\n", f.key, v, f.ty, src));
    }
    Ok(out)
}
