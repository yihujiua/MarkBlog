use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

/// 极简模板引擎：只做 `{{key}}` 替换。
/// 刻意不引入 tera/liquid —— 博客的模板需求止步于变量插值，
/// 循环与分支在 Rust 里生成好 HTML 再注入，逻辑与表现反而更清晰。
pub struct Templates {
    base: String,
    index: String,
    /// 首页专用模板：主题可选提供 `templates/home.html`；缺省回退到 index.html（旧行为）。
    home: String,
    post: String,
    tags: String,
    archive: String,
    /// 参与增量缓存键，模板改了必须重建
    pub fingerprint: String,
}

/// 主题目录：themes/<name>/ 存在则用它，否则默认根布局。
/// 逐文件回退，主题只需覆盖想改的那几个模板。
pub fn theme_dir(root: &Path, theme: &str) -> PathBuf {
    let p = root.join("themes").join(theme);
    if p.is_dir() { p } else { root.to_path_buf() }
}

impl Templates {
    pub fn load(root: &Path, theme: &str) -> Result<Self, String> {
        let dir = theme_dir(root, theme);
        let get = |name: &str| -> Result<String, String> {
            let themed = dir.join("templates").join(name);
            let fallback = root.join("templates").join(name);
            let path = if themed.is_file() { themed } else { fallback };
            fs::read_to_string(&path)
                .map_err(|e| format!("缺少模板 {}: {}", path.display(), e))
        };
        let base = get("base.html")?;
        let index = get("index.html")?;
        // 可选 home.html：主题提供则首页使用它，否则回退 index.html 保持旧输出
        let home_path = dir.join("templates").join("home.html");
        let home_fallback = root.join("templates").join("home.html");
        let home = if home_path.is_file() {
            fs::read_to_string(&home_path).map_err(|e| format!("读取 {:?} 失败: {}", home_path, e))?
        } else if home_fallback.is_file() {
            fs::read_to_string(&home_fallback).map_err(|e| format!("读取 {:?} 失败: {}", home_fallback, e))?
        } else {
            index.clone()
        };
        let post = get("post.html")?;
        let tags = get("tags.html")?;
        let archive = get("archive.html")?;
        let fingerprint = crate::util::sha256_hex(
            format!("{}\0{}\0{}\0{}\0{}\0{}", base, index, home, post, tags, archive).as_bytes(),
        );
        Ok(Self { base, index, home, post, tags, archive, fingerprint })
    }

    pub fn base(&self) -> &str { &self.base }
    pub fn index(&self) -> &str { &self.index }
    pub fn home(&self) -> &str { &self.home }
    pub fn post(&self) -> &str { &self.post }
    pub fn tags(&self) -> &str { &self.tags }
    pub fn archive(&self) -> &str { &self.archive }
}

/// `{{key}}` 插值；缺失的 key 一律视为错误。
/// 显式传空串表达"这里不需要内容"，比静默忽略更不容易漏掉模板改错。
/// 校验放在渲染期，而不是对产物做 `{{` 扫描——正文里出现 {{key}} 是合法内容。
pub fn fill(tpl: &str, vars: &HashMap<&str, &str>) -> Result<String, String> {
    let mut out = String::with_capacity(tpl.len() + 256);
    let mut rest = tpl;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            return Err("模板中存在未闭合的 {{".into());
        };
        let key = after[..end].trim();
        match vars.get(key) {
            Some(v) => out.push_str(v),
            None => return Err(format!("模板变量未填充: {}", key)),
        }
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    Ok(out)
}
