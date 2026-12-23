use serde::Deserialize;
use std::fs;
use std::path::Path;

/// 配置项 schema（§4.3）：一处声明，多处消费（UI 表单 / 校验 / 缓存键 / 报告来源）。
/// `affects_cache` 即"影响范围"——它驱动增量缓存键，取代过去逐一拼字段的写法。
/// 敏感项不进 schema：自托管 token 只由环境变量注入，不落 UI 表单与仓库（§5.6 / N7）。
#[derive(Clone, Copy)]
pub struct ConfigField {
    pub key: &'static str,
    pub ty: &'static str,
    pub group: &'static str,
    pub i18n_key: &'static str,
    pub affects_cache: bool,
    pub sensitive: bool,
}

/// 实际生效的配置层（§11.3 / A17）：只列真正参与取值的层，不列设计稿中尚未实现的层。
/// 控制面 API 无 CLI 覆盖上下文，故不含 "cli"；展示值必须等于事实（A14）。
pub fn effective_layers(root: &Path) -> Vec<&'static str> {
    let mut v = vec!["default"];
    if root.join("blog.toml").is_file() { v.push("blog.toml"); }
    v
}

/// 覆盖链胜出层 = 最后一个实际生效层。
pub fn winner(root: &Path) -> &'static str {
    effective_layers(root).last().copied().unwrap_or("default")
}

/// `v0.3.0` 配置回写的 schema 白名单校验（A17）：不在 CONFIG_SCHEMA 的键一律拒绝。
/// 数据探针显示"文件指纹粗粒度兜底"会把 schema 外键当作配置变更，白名单把回写
/// 收敛到 8 个已知字段；此函数是纯函数，供写路径直接复用、不依赖回写已落地。
pub fn validate_override_keys(keys: &[String]) -> Result<(), String> {
    for k in keys {
        if !CONFIG_SCHEMA.iter().any(|f| f.key == k) {
            return Err(format!("配置字段不在 CONFIG_SCHEMA 白名单内: {}", k));
        }
    }
    Ok(())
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
