use serde::Deserialize;
use std::fs;
use std::path::Path;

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
        }
    }
}

impl Config {
    pub fn load(root: &Path) -> Result<Self, String> {
        let path = root.join("blog.toml");
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(&path).map_err(|e| format!("读取 {:?} 失败: {}", path, e))?;
        let cfg: Self = toml::from_str(&raw).map_err(|e| format!("解析 blog.toml 失败: {}", e))?;
        if cfg.theme.trim().is_empty() || cfg.theme.contains('/') || cfg.theme.contains('\\')
            || cfg.theme.starts_with('.')
        {
            return Err(format!("theme 非法: {:?}（只允许单层目录名）", cfg.theme));
        }
        crate::util::parse_utc_offset(&cfg.utc_offset)?;
        Ok(cfg)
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
}
