//! `markblog init [dir]` 脚手架：把默认主题/模板/静态资源/i18n 编译期内嵌，
//! 用户不需要宿主机额外文件即可在空目录得到一个可构建的站点。
//! 内嵌内容与仓库文件逐字节一致（由单测守住，防 init 与仓库模板漂移）。

use std::fs;
use std::path::{Path, PathBuf};

const BLOG_TOML: &str = r#"title = "My Blog"
description = "用 Rust 与 Markdown 构建的静态博客"
author = "Your Name"
base_url = "http://localhost:8080"
language = "zh-CN"
page_size = 10
theme = "default"
utc_offset = "+08:00"
tag_page_size = 10
archive_layout = "year"
search_excerpt_chars = 200
toc = "on"
"#;

const SAMPLE_POST: &str = r#"+++
title = "Hello markblog"
date = "2026-01-01"
description = "第一篇示例文章：编辑它，或新建一篇"
tags = ["markblog", "起步"]
draft = false
+++

# Hello markblog

这是 `markblog init` 生成的示例文章。

- 用 `markblog new <slug>` 新建草稿
- 用 `markblog build --base-url <你的域名>` 构建
- 用 `markblog verify --base-url <你的域名>` 校验
- 用 `markblog serve` 在本地预览
"#;

/// (相对路径, 文件内容)。模板/静态资源/i18n/主题直接内嵌仓库文件。
pub const FILES: &[(&str, &str)] = &[
    ("blog.toml", BLOG_TOML),
    ("posts/2026-01-01-hello-markblog.md", SAMPLE_POST),
    ("templates/archive.html", include_str!("../templates/archive.html")),
    ("templates/base.html", include_str!("../templates/base.html")),
    ("templates/index.html", include_str!("../templates/index.html")),
    ("templates/post.html", include_str!("../templates/post.html")),
    ("templates/tags.html", include_str!("../templates/tags.html")),
    ("static/search.js", include_str!("../static/search.js")),
    ("static/theme.js", include_str!("../static/theme.js")),
    ("static/toc.js", include_str!("../static/toc.js")),
    ("static/code.js", include_str!("../static/code.js")),
    ("static/icons.svg", include_str!("../static/icons.svg")),
    ("static/favicon.svg", include_str!("../static/favicon.svg")),
    ("static/fonts/OFL-Syne.txt", include_str!("../static/fonts/OFL-Syne.txt")),
    ("static/style.css", include_str!("../static/style.css")),
    ("i18n/en.toml", include_str!("../i18n/en.toml")),
    ("i18n/zh-CN.toml", include_str!("../i18n/zh-CN.toml")),
    ("themes/compact/templates/base.html", include_str!("../themes/compact/templates/base.html")),
    ("themes/compact/static/style.css", include_str!("../themes/compact/static/style.css")),
    ("themes/paper/templates/base.html", include_str!("../themes/paper/templates/base.html")),
    ("themes/paper/static/style.css", include_str!("../themes/paper/static/style.css")),
    ("themes/console/templates/base.html", include_str!("../themes/console/templates/base.html")),
    ("themes/console/templates/home.html", include_str!("../themes/console/templates/home.html")),
    ("themes/console/templates/post.html", include_str!("../themes/console/templates/post.html")),
    ("themes/console/static/style.css", include_str!("../themes/console/static/style.css")),
];

/// 二进制资源（字体 woff2）：与文本分开用 include_bytes! 内嵌并逐字节校验。
pub const BINARY_FILES: &[(&str, &[u8])] = &[
    ("static/fonts/syne-latin-variable.woff2", include_bytes!("../static/fonts/syne-latin-variable.woff2")),
];

/// 在 `dir` 初始化站点。目标目录不存在则创建；已存在且非空（或已有 blog.toml）拒绝，不覆盖任何文件。
pub fn init(dir: &Path) -> Result<PathBuf, String> {
    if dir.exists() {
        if !dir.is_dir() {
            return Err(format!("初始化目标不是目录: {}", dir.display()));
        }
        let mut it = fs::read_dir(dir).map_err(|e| format!("读取目标目录失败: {}", e))?;
        if it.next().is_some() {
            return Err(format!(
                "目标目录非空，拒绝初始化以免覆盖现有文件: {}（请换一个空目录）",
                dir.display()
            ));
        }
    }
    fs::create_dir_all(dir).map_err(|e| format!("创建目录失败 {}: {}", dir.display(), e))?;
    for (rel, content) in FILES {
        let dst = dir.join(rel);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("创建目录失败 {}: {}", parent.display(), e))?;
        }
        fs::write(&dst, content).map_err(|e| format!("写入 {} 失败: {}", dst.display(), e))?;
    }
    for (rel, bytes) in BINARY_FILES {
        let dst = dir.join(rel);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("创建目录失败 {}: {}", parent.display(), e))?;
        }
        fs::write(&dst, bytes).map_err(|e| format!("写入 {} 失败: {}", dst.display(), e))?;
    }
    Ok(dir.to_path_buf())
}
