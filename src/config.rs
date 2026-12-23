use serde::Deserialize;
use std::fs;
use std::path::Path;

/// 本地 UI 覆盖文件（L3 状态面）：由 `PUT /api/config` 原子写入，不入库、不进产物目录。
/// 它是覆盖链里唯一可写的层，与 `blog.toml` 解耦（D5 / A5）。
pub const OVERRIDES_FILE: &str = "ui-overrides.json";

/// 解析扁平 JSON 对象为 (key, value) 对：这是 `ui-overrides.json` 文件与
/// `PUT /api/config` 请求体**共用**的格式（值一律为 `util::json_str` 写出的字符串）。
/// 拒绝嵌套对象/数组/数字字面量，避免"写进去读不出来"的第二种格式漂移（A16 思路）。
pub fn parse_override_json(text: &str) -> Result<Vec<(String, String)>, String> {
    let b = text.as_bytes();
    let mut i = 0;
    let mut out: Vec<(String, String)> = Vec::new();
    let skip = |i: &mut usize| {
        while *i < b.len() && b[*i].is_ascii_whitespace() { *i += 1; }
    };
    let string = |i: &mut usize| -> Result<String, String> {
        skip(i);
        if b.get(*i) != Some(&b'"') { return Err("覆盖 JSON 的键/值必须是双引号字符串".into()); }
        *i += 1;
        let mut s = String::new();
        while *i < b.len() {
            match b[*i] {
                b'"' => { *i += 1; return Ok(s); }
                b'\\' => {
                    *i += 1;
                    let Some(&e) = b.get(*i) else { return Err("覆盖 JSON 转义未闭合".into()) };
                    *i += 1;
                    match e {
                        b'"' => s.push('"'), b'\\' => s.push('\\'), b'/' => s.push('/'),
                        b'n' => s.push('\n'), b'r' => s.push('\r'), b't' => s.push('\t'),
                        b'b' => s.push('\u{0008}'), b'f' => s.push('\u{000c}'),
                        b'u' => {
                            if *i + 4 > b.len() { return Err("覆盖 JSON \\u 转义不完整".into()) }
                            let hex = std::str::from_utf8(&b[*i..*i + 4]).unwrap_or("");
                            let n = u32::from_str_radix(hex, 16)
                                .map_err(|_| "覆盖 JSON \\u 转义非法".to_string())?;
                            s.push(char::from_u32(n).ok_or_else(|| "覆盖 JSON \\u 码点非法".to_string())?);
                            *i += 4;
                        }
                        _ => return Err("覆盖 JSON 含未知转义".into()),
                    }
                }
                c if c < 0x20 => return Err("覆盖 JSON 字符串含未转义控制字符".into()),
                _ => {
                    let st = *i;
                    while *i < b.len() && b[*i] != b'"' && b[*i] != b'\\' { *i += 1; }
                    s.push_str(std::str::from_utf8(&b[st..*i])
                        .map_err(|_| "覆盖 JSON 非 UTF-8".to_string())?);
                }
            }
        }
        Err("覆盖 JSON 字符串未闭合".into())
    };
    skip(&mut i);
    if b.get(i) != Some(&b'{') { return Err("覆盖 JSON 必须以 { 开头".into()) }
    i += 1;
    loop {
        skip(&mut i);
        if b.get(i) == Some(&b'}') { i += 1; break }
        let k = string(&mut i)?;
        skip(&mut i);
        if b.get(i) != Some(&b':') { return Err("覆盖 JSON 缺少冒号".into()) }
        i += 1;
        let v = string(&mut i)?;
        if out.iter().any(|(x, _)| x == &k) { return Err(format!("覆盖 JSON 键重复: {}", k)) }
        out.push((k, v));
        skip(&mut i);
        match b.get(i) {
            Some(b',') => i += 1,
            Some(b'}') => { i += 1; break }
            _ => return Err("覆盖 JSON 缺少逗号或右括号".into()),
        }
    }
    skip(&mut i);
    if i != b.len() { return Err("覆盖 JSON 末尾有多余内容".into()) }
    Ok(out)
}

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
    // 空覆盖文件不参与取值，不算一层；"实际生效层"必须等于事实（A14）
    if !read_overrides(root).unwrap_or_default().is_empty() { v.push(OVERRIDES_FILE); }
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

/// 单个覆盖值的语法校验：白名单 + 按 schema 的 `ty` 分派；
/// 整体一致性（theme / utc_offset / base_url）由 `Config::validate` 统一兜，不重复写规则。
pub fn validate_override_value(key: &str, val: &str) -> Result<(), String> {
    let f = CONFIG_SCHEMA.iter().find(|f| f.key == key)
        .ok_or_else(|| format!("配置字段不在 CONFIG_SCHEMA 白名单内: {}", key))?;
    match f.ty {
        "int" => {
            let n = val.parse::<usize>().map_err(|_| format!("{} 必须是正整数: {:?}", key, val))?;
            if n == 0 { return Err(format!("{} 必须大于 0", key)) }
        }
        "enum" => {
            if val.trim().is_empty() || val.contains('/') || val.contains('\\') || val.starts_with('.') {
                return Err(format!("{} 非法（只允许单层名称）: {:?}", key, val))
            }
            if key == "language"
                && !val.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
                return Err(format!("language 非法: {:?}", val))
            }
        }
        "url" => {
            let mut c = Config::default();
            c.set_base_url(Some(val))?;
        }
        _ => {}
    }
    if key == "utc_offset" { crate::util::parse_utc_offset(val)?; }
    Ok(())
}

/// 读取本地覆盖层；文件不存在即为空层。坏文件 fail fast，不静默忽略（A17 / §11.3）。
pub fn read_overrides(root: &Path) -> Result<Vec<(String, String)>, String> {
    let path = root.join(OVERRIDES_FILE);
    if !path.exists() { return Ok(Vec::new()) }
    let raw = fs::read_to_string(&path).map_err(|e| format!("读取 {:?} 失败: {}", path, e))?;
    let pairs = parse_override_json(&raw)?;
    for (k, v) in &pairs { validate_override_value(k, v)? }
    Ok(pairs)
}

/// 原子写入覆盖层：先写暂存再 rename；Windows 上目标已存在时先移走备份，失败回滚。
/// 键按字典序稳定输出，保证相同语义产生相同字节（可重放、可做 digest）。
pub fn write_overrides(root: &Path, pairs: &[(String, String)]) -> Result<(), String> {
    let mut sorted: Vec<&(String, String)> = pairs.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    let mut body = String::from("{");
    for (i, (k, v)) in sorted.iter().enumerate() {
        if i > 0 { body.push(','); }
        body.push_str(&crate::util::json_str(k));
        body.push(':');
        body.push_str(&crate::util::json_str(v));
    }
    body.push_str("}\n");
    let dst = root.join(OVERRIDES_FILE);
    let tmp = root.join(format!("{}.tmp", OVERRIDES_FILE));
    let bak = root.join(format!("{}.old", OVERRIDES_FILE));
    fs::write(&tmp, body).map_err(|e| format!("写覆盖暂存失败: {}", e))?;
    let _ = fs::remove_file(&bak);
    let had = dst.exists();
    if had {
        if let Err(e) = fs::rename(&dst, &bak) {
            let _ = fs::remove_file(&tmp);
            return Err(format!("备份旧覆盖失败: {}", e));
        }
    }
    if let Err(e) = fs::rename(&tmp, &dst) {
        if had { let _ = fs::rename(&bak, &dst); }
        let _ = fs::remove_file(&tmp);
        return Err(format!("提交覆盖失败: {}", e));
    }
    let _ = fs::remove_file(&bak);
    Ok(())
}

/// 把覆盖层应用到配置对象：与 `read_overrides` / `write_overrides` 共用同一套校验，
/// 保证"写进去的值"和"读出来的生效值"是同一套语义（A17 的最终生效值约束）。
pub fn apply_overrides(cfg: &mut Config, pairs: &[(String, String)]) -> Result<(), String> {
    for (k, v) in pairs {
        validate_override_value(k, v)?;
        match k.as_str() {
            "title" => cfg.title = v.clone(),
            "description" => cfg.description = v.clone(),
            "author" => cfg.author = v.clone(),
            "base_url" => cfg.set_base_url(Some(v))?,
            "language" => cfg.language = v.clone(),
            "page_size" => cfg.page_size = v.parse::<usize>()
                .map_err(|_| format!("page_size 非法: {}", v))?,
            "theme" => cfg.theme = v.clone(),
            "utc_offset" => cfg.utc_offset = v.clone(),
            _ => return Err(format!("配置字段不在 CONFIG_SCHEMA 白名单内: {}", k)),
        }
    }
    cfg.validate()
}

/// 覆盖链的机器可读报告（G3 / M2 退出条件）：按生效顺序返回每层显式设置的 (key, value)。
/// 由 API 构造 trace 与每个字段的来源层，前端不自行推导（A2 同源思路）。
pub fn layer_values(root: &Path) -> Result<Vec<(&'static str, Vec<(String, String)>)>, String> {
    let mut out = Vec::new();
    let def = Config::default();
    out.push(("default", CONFIG_SCHEMA.iter()
        .filter_map(|f| def.value(f.key).map(|v| (f.key.to_string(), v))).collect()));
    let bp = root.join("blog.toml");
    if bp.is_file() {
        let raw = fs::read_to_string(&bp).map_err(|e| format!("读取 {:?} 失败: {}", bp, e))?;
        let tv: toml::Value = toml::from_str(&raw).map_err(|e| format!("解析 blog.toml 失败: {}", e))?;
        let mut vals = Vec::new();
        for f in CONFIG_SCHEMA {
            if let Some(v) = tv.get(f.key) {
                let s = match v {
                    toml::Value::String(s) => s.clone(),
                    toml::Value::Integer(n) => n.to_string(),
                    toml::Value::Boolean(x) => x.to_string(),
                    toml::Value::Float(x) => x.to_string(),
                    _ => continue,
                };
                vals.push((f.key.to_string(), s));
            }
        }
        out.push(("blog.toml", vals));
    }
    let ov = read_overrides(root)?;
    if !ov.is_empty() { out.push((OVERRIDES_FILE, ov)); }
    Ok(out)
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
    /// 只加载 default + blog.toml 两层（不含 UI 覆盖），用于计算覆盖 diff。
    pub fn load_base(root: &Path) -> Result<Self, String> {
        let path = root.join("blog.toml");
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(&path).map_err(|e| format!("读取 {:?} 失败: {}", path, e))?;
        let mut cfg: Self = toml::from_str(&raw).map_err(|e| format!("解析 blog.toml 失败: {}", e))?;
        cfg.validate()?;
        Ok(cfg)
    }

    /// 覆盖链应用后的实际生效值：default → blog.toml → ui-overrides.json。
    /// CLI 的 `--base-url` 覆盖在 `build()` 里再叠加，控制面 API 无该上下文。
    pub fn load(root: &Path) -> Result<Self, String> {
        let mut cfg = Self::load_base(root)?;
        let pairs = read_overrides(root)?;
        apply_overrides(&mut cfg, &pairs)?;
        Ok(cfg)
    }

    /// 一处校验、多处消费：blog.toml 与 UI 覆盖层写进来的值都过同一套规则。
    fn validate(&mut self) -> Result<(), String> {
        if self.theme.trim().is_empty() || self.theme.contains('/') || self.theme.contains('\\')
            || self.theme.starts_with('.')
        {
            return Err(format!("theme 非法: {:?}（只允许单层目录名）", self.theme));
        }
        crate::util::parse_utc_offset(&self.utc_offset)?;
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
