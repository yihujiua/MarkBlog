//! 控制面内容写路径（L1 文件层 CRUD，§5.3）：Markdown + TOML frontmatter。
//!
//! 与 `PUT /api/config` 同源：请求体复用 `config::parse_override_json` 的扁平字符串对象格式，
//! 写时校验复用 `Post::read` + `Post::validate`（fail fast、报错带完整路径），
//! 原子提交沿用"暂存 → 备份 → rename → 回滚"。API 侧不长出第二套解析/校验规则（A17）。
//! id 就是 `post::slug_from_path` 从文件名派生的 slug，PUT 不改文件名，保证链接与报告稳定（A14）。

use crate::config;
use crate::post::{self, Meta, Post};
use crate::util::{self, json_str};
use std::fs;
use std::path::{Path, PathBuf};

/// 内容写请求体的字段白名单（扁平 JSON 对象、值一律字符串）。
/// `slug` 仅 POST 有效；PUT 的 id 由 URL 给定且稳定。
pub const CONTENT_FIELDS: &[&str] = &[
    "title", "slug", "date", "description", "tags", "draft", "body_md",
];

pub type CResult = Result<String, (u16, String)>;
pub type CUnit = Result<(), (u16, String)>;

#[derive(Default)]
struct Input {
    title: Option<String>,
    slug: Option<String>,
    date: Option<String>,
    description: Option<String>,
    tags: Option<Vec<String>>,
    draft: Option<bool>,
    body_md: Option<String>,
}

/// 解析扁平字符串 JSON：格式与覆盖层文件共用一套解析器，只把白名单换成内容字段。
fn parse(body: &str) -> Result<Input, (u16, String)> {
    let pairs = config::parse_override_json(body)
        .map_err(|e| (400, format!("内容请求体格式非法（扁平字符串 JSON 对象）: {}", e)))?;
    for (k, _) in &pairs {
        if !CONTENT_FIELDS.contains(&k.as_str()) {
            return Err((400, format!("内容字段不在白名单内: {}（可用 {}）",
                k, CONTENT_FIELDS.join(", "))));
        }
    }
    let get = |k: &str| pairs.iter().find(|(x, _)| x == k).map(|(_, v)| v.clone());
    let draft = match get("draft") {
        Some(v) => match v.as_str() {
            "true" => Some(true),
            "false" => Some(false),
            _ => return Err((400, format!("draft 只允许 \"true\"|\"false\": {:?}", v))),
        },
        None => None,
    };
    // tags 在扁平格式里用逗号分隔字符串表达；空项丢弃，允许显式清空标签
    let tags = get("tags").map(|v| v.split(',')
        .map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect::<Vec<_>>());
    Ok(Input {
        title: get("title"), slug: get("slug"), date: get("date"),
        description: get("description"), tags, draft, body_md: get("body_md"),
    })
}

/// frontmatter 的字符串值用 `util::json_str` 写出：TOML 基本字符串与 JSON 转义同构，
/// 引号/换行/控制字符都不会破坏 frontmatter，读回来仍是同一个值。
fn render(meta: &Meta, body_md: &str) -> String {
    let tags = meta.tags.iter().map(|t| json_str(t)).collect::<Vec<_>>().join(", ");
    format!(
        "+++\ntitle = {}\ndate = {}\ndescription = {}\ntags = [{}]\ndraft = {}\n+++\n\n{}",
        json_str(&meta.title), json_str(&meta.date), json_str(&meta.description),
        tags, meta.draft, body_md.trim_start_matches('\n')
    )
}

/// 暂存文件放在 posts/ 下：以 '.' 开头且扩展名是 tmp，`load_posts` 的 .md 过滤扫不到它。
fn staging(root: &Path, filename: &str) -> PathBuf {
    root.join("posts").join(format!(".{}.tmp", filename))
}

fn backup(root: &Path, filename: &str) -> PathBuf {
    root.join("posts").join(format!(".{}.old", filename))
}

/// 写前校验：先落成暂存文件，再交给 Post::read + validate（fail fast、报错带路径）。
fn validate_text(stage: &Path, text: &str) -> CUnit {
    fs::write(stage, text).map_err(|e| (500, format!("写内容暂存失败: {}", e)))?;
    let p = Post::read(stage).map_err(|e| (400, e))?;
    p.validate(stage).map_err(|e| (400, e))?;
    Ok(())
}

fn cleanup(p: &Path) { let _ = fs::remove_file(p); }

/// POST /api/content：新建文章。返回新文章的 id（= 文件名派生的 slug）。
pub fn create(root: &Path, body: &str) -> CResult {
    let i = parse(body)?;
    let title = i.title.unwrap_or_default();
    if title.trim().is_empty() { return Err((400, "title 不能为空".into())) }
    let slug = util::ascii_slug(i.slug.as_deref().unwrap_or(&title));
    let date = match i.date {
        Some(d) => d,
        None => util::today(config::Config::load(root).map_err(|e| (500, e))?.offset_minutes()),
    };
    let meta = Meta {
        title: title.clone(),
        date: date.clone(),
        description: i.description.unwrap_or_default(),
        tags: i.tags.unwrap_or_default(),
        draft: i.draft.unwrap_or(true),
    };
    let body_md = i.body_md.unwrap_or_else(|| format!("# {}\n\n在这里用 Markdown 写正文。\n", title));
    // 全仓健康 + slug 冲突检测直接复用 load_posts（报错带两个完整路径），不另写一套规则
    post::load_posts(root, true).map_err(|e| (409, e))?;
    // 空项目没有 posts/：只有走到写盘阶段才创建目录，坏输入不会留下目录副作用
    fs::create_dir_all(root.join("posts")).map_err(|e| (500, format!("创建 posts/ 失败: {}", e)))?;

    let filename = format!("{}-{}.md", date, slug);
    let dst = root.join("posts").join(&filename);
    if dst.exists() { return Err((409, format!("文章已存在: {}", dst.display()))) }
    let stage = staging(root, &filename);
    let text = render(&meta, &body_md);
    if let Err(e) = validate_text(&stage, &text) { cleanup(&stage); return Err(e) }
    fs::rename(&stage, &dst).map_err(|e| {
        cleanup(&stage);
        (500, format!("提交文章失败: {}", e))
    })?;
    Ok(slug)
}

/// PUT /api/content/:id：字段级覆盖，未给出的字段保留文件现值。
/// 与 `PUT /api/config` 的 diff 语义不同：内容文件本身就是完整状态，没有可回落的基线层，
/// 故不做"缺失即删"，避免一次漏字段就清空正文（A20）。
pub fn update(root: &Path, id: &str, body: &str) -> CUnit {
    let path = post::find_path(root, id)
        .ok_or_else(|| (404, format!("文章不存在: {}", id)))?;
    let i = parse(body)?;
    if i.slug.is_some() {
        return Err((400, "PUT 不接受 slug：id 由文件名派生且稳定，改名请用新建后删除".into()));
    }
    let old = Post::read(&path).map_err(|e| (500, e))?;
    let mut meta = old.meta.clone();
    if let Some(v) = i.title { meta.title = v; }
    if let Some(v) = i.date { meta.date = v; }
    if let Some(v) = i.description { meta.description = v; }
    if let Some(v) = i.tags { meta.tags = v; }
    if let Some(v) = i.draft { meta.draft = v; }
    let body_md = i.body_md.unwrap_or(old.body_md);
    // 文件名（id）不随 date 改变：slug 由文件名派生，改文件名会让旧链接与报告 id 漂移
    let filename = path.file_name().and_then(|s| s.to_str()).unwrap_or("post.md").to_string();
    let stage = staging(root, &filename);
    if let Err(e) = validate_text(&stage, &render(&meta, &body_md)) { cleanup(&stage); return Err(e) }
    // 原子替换：Windows rename 不能覆盖已存在文件，先备份旧文件，失败回滚（同 config::write_overrides）
    let bak = backup(root, &filename);
    let _ = fs::remove_file(&bak);
    if let Err(e) = fs::rename(&path, &bak) {
        cleanup(&stage);
        return Err((500, format!("备份旧文章失败: {}", e)));
    }
    if let Err(e) = fs::rename(&stage, &path) {
        let _ = fs::rename(&bak, &path);
        cleanup(&stage);
        return Err((500, format!("提交文章失败（已回滚旧文章）: {}", e)));
    }
    let _ = fs::remove_file(&bak);
    Ok(())
}

/// DELETE /api/content/:id：先移出 posts/ 再删除，保证任何时刻都不是"删了一半"。
pub fn remove(root: &Path, id: &str) -> CUnit {
    let path = post::find_path(root, id)
        .ok_or_else(|| (404, format!("文章不存在: {}", id)))?;
    let filename = path.file_name().and_then(|s| s.to_str()).unwrap_or("post.md");
    let bak = backup(root, filename);
    let _ = fs::remove_file(&bak);
    fs::rename(&path, &bak).map_err(|e| (500, format!("移出文章失败: {}", e)))?;
    fs::remove_file(&bak).map_err(|e| (500, format!("删除文章失败: {}", e)))?;
    Ok(())
}
