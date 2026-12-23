use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// 界面文案表：键在模板里以 `{{i18n_xxx}}` 出现。
/// 文件缺失时回退内置中文表，保证零配置也能构建；不做运行时语言探测。
pub struct I18n {
    strings: BTreeMap<String, String>,
}

fn defaults() -> BTreeMap<String, String> {
    BTreeMap::from([
        ("i18n_nav_home".into(), "首页".into()),
        ("i18n_nav_archive".into(), "归档".into()),
        ("i18n_nav_tags".into(), "标签".into()),
        ("i18n_search_placeholder".into(), "搜索文章…".into()),
        ("i18n_search_label".into(), "搜索文章".into()),
        ("i18n_search_empty".into(), "没有匹配的文章".into()),
        ("i18n_powered".into(), "Powered by Rust + Markdown".into()),
        ("i18n_back_home".into(), "返回首页".into()),
        ("i18n_tags_title".into(), "标签".into()),
        ("i18n_tags_hint".into(), "点击标签查看该标签下的全部文章。".into()),
        ("i18n_archive_title".into(), "归档".into()),
        ("i18n_archive_hint".into(), "按年份浏览全部文章。".into()),
        ("i18n_latest".into(), "最新文章".into()),
        ("i18n_page_heading".into(), "文章 · 第 {} 页".into()),
        ("i18n_page_title".into(), "首页".into()),
        ("i18n_prev".into(), "上一页".into()),
        ("i18n_next".into(), "下一页".into()),
        ("i18n_page_indicator".into(), "第 {} / {} 页".into()),
        ("i18n_articles".into(), "{} 篇".into()),
        ("i18n_notfound_title".into(), "404 · 页面不存在".into()),
        ("i18n_notfound_hint".into(), "你要找的页面不在这里。".into()),
        ("i18n_label_tags".into(), "标签".into()),
        ("i18n_label_archive".into(), "归档".into()),
        ("i18n_label_home".into(), "首页".into()),
        ("i18n_label_notfound".into(), "404".into()),
    ])
}

impl I18n {
    pub fn load(root: &Path, lang: &str) -> Result<Self, String> {
        let mut strings = defaults();
        let path = root.join("i18n").join(format!("{}.toml", lang));
        if path.exists() {
            let raw = fs::read_to_string(&path)
                .map_err(|e| format!("读取 {:?} 失败: {}", path, e))?;
            let val: toml::Value = toml::from_str(&raw)
                .map_err(|e| format!("解析 {:?} 失败: {}", path, e))?;
            let table = val.as_table()
                .ok_or_else(|| format!("{:?} 需为 key = \"value\" 的 TOML 表", path))?;
            for (k, v) in table {
                if let Some(s) = v.as_str() {
                    strings.insert(k.clone(), s.to_string());
                } else {
                    return Err(format!("{:?} 中 {} 的值必须是字符串", path, k));
                }
            }
        }
        Ok(Self { strings })
    }

    /// 键已是模板变量名；缺失键返回空串，由 fill 的严格模式统一报错。
    pub fn pairs(&self) -> impl Iterator<Item = (&str, &str)> {
        self.strings.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }

    pub fn get(&self, key: &str) -> &str {
        self.strings.get(key).map(|s| s.as_str()).unwrap_or("")
    }

    /// 带 `{}` 占位符的文案，只替换第一个占位符。
    pub fn format1(&self, key: &str, a: &str) -> String {
        self.get(key).replacen("{}", a, 1)
    }

    pub fn format2(&self, key: &str, a: &str, b: &str) -> String {
        self.get(key).replacen("{}", a, 1).replacen("{}", b, 1)
    }

    /// 输入指纹：语言文件内容本身参与增量缓存键。
    pub fn fingerprint(&self) -> String {
        let mut s = String::new();
        for (k, v) in &self.strings {
            s.push_str(k); s.push('='); s.push_str(v); s.push('\n');
        }
        crate::util::sha256_hex(s.as_bytes())
    }
}
