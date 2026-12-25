//! 内容文件层操作（纯 CLI，A23）：与构建共用 `Post::read` / `Post::validate`。
//! 写路径仍走"暂存 → 备份 → rename → 回滚"的原子提交；id 由文件名稳定派生（A20 语义保留）。

use crate::config::Config;
use crate::post::{self, Post};
use crate::util::{self, json_str};
use std::fs;
use std::path::{Path, PathBuf};

/// 新建草稿：返回创建的文件路径。文件名 `YYYY-MM-DD-<slug>.md`，标题保留原文。
pub fn create(root: &Path, title: &str, draft: bool) -> Result<PathBuf, String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("标题/slug 不能为空".into());
    }
    let safe = util::ascii_slug(title);
    let display_title: String = title
        .chars()
        .filter(|c| !matches!(c, '"' | '\\' | '\n' | '\r'))
        .collect();
    let display_title = if display_title.is_empty() { safe.clone() } else { display_title };
    let dir = root.join("posts");
    fs::create_dir_all(&dir).map_err(|e| format!("创建 posts/ 失败: {}", e))?;
    let date = util::today(Config::load(root)?.offset_minutes());
    let path = dir.join(format!("{}-{}.md", date, safe));
    if path.exists() {
        return Err(format!("文章已存在: {}", path.display()));
    }
    let body = format!(
        "+++\ntitle = \"{}\"\ndate = \"{}\"\ndescription = \"一句话摘要\"\ntags = [\"rust\"]\ndraft = {}\n+++\n\n# {}\n\n在这里用 Markdown 写正文。\n\n- 支持表格、脚注、任务列表\n- 代码块带高亮钩子（可自行接 highlight.js）\n\n```rust\nfn main() {{\n    println!(\"hello, markblog\");\n}}\n```\n",
        display_title, date, draft, display_title
    );
    // 写前校验：模板生成的 frontmatter 必须能过同一套校验
    let tmp = dir.join(format!(".{}.tmp", path.file_name().and_then(|s| s.to_str()).unwrap_or("post.md")));
    fs::write(&tmp, &body).map_err(|e| format!("写文章暂存失败: {}", e))?;
    let parsed = Post::read(&tmp)?;
    if let Err(e) = parsed.validate(&tmp) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    if let Err(e) = fs::rename(&tmp, &path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("提交文章失败: {}", e));
    }
    Ok(path)
}

/// `list --json`：包含草稿，字段齐全供 Emacs 等编辑器解析。
pub fn list_json(root: &Path) -> Result<String, String> {
    let posts = post::load_posts(root, true)?;
    let items: Vec<String> = posts.iter().map(|p| {
        let tags: Vec<String> = p.meta.tags.iter().map(|t| json_str(t)).collect();
        format!(
            "{{\"id\":{},\"title\":{},\"date\":{},\"description\":{},\"tags\":[{}],\"draft\":{}}}",
            json_str(&p.slug), json_str(&p.meta.title), json_str(&p.meta.date),
            json_str(&p.meta.description), tags.join(","), p.meta.draft
        )
    }).collect();
    Ok(format!("{{\"posts\":[{}]}}", items.join(",")))
}

/// `list` 人类可读表格。
pub fn list_human(root: &Path) -> Result<String, String> {
    let posts = post::load_posts(root, true)?;
    if posts.is_empty() {
        return Ok("（没有文章；用 markblog new <slug> 新建）\n".into());
    }
    let mut out = format!("{:<28} {:<10} {:<10} {}\n", "ID", "DATE", "STATUS", "TITLE");
    for p in &posts {
        out.push_str(&format!("{:<28} {:<10} {:<10} {}\n",
            p.slug, p.meta.date, if p.meta.draft { "draft" } else { "published" }, p.meta.title));
    }
    Ok(out)
}

fn find_post(root: &Path, id: &str) -> Result<(PathBuf, Post), String> {
    let path = post::find_path(root, id)
        .ok_or_else(|| format!("文章不存在: {}", id))?;
    let p = Post::read(&path)?;
    p.validate(&path)?;
    Ok((path, p))
}

/// `show <id> --json`
pub fn show_json(root: &Path, id: &str) -> Result<String, String> {
    let (_path, p) = find_post(root, id)?;
    let tags: Vec<String> = p.meta.tags.iter().map(|t| json_str(t)).collect();
    Ok(format!(
        "{{\"id\":{},\"title\":{},\"date\":{},\"description\":{},\"tags\":[{}],\"draft\":{},\"body_md\":{}}}",
        json_str(&p.slug), json_str(&p.meta.title), json_str(&p.meta.date),
        json_str(&p.meta.description), tags.join(","), p.meta.draft, json_str(&p.body_md)
    ))
}

/// `show <id>` 人类可读输出。
pub fn show_human(root: &Path, id: &str) -> Result<String, String> {
    let (_path, p) = find_post(root, id)?;
    Ok(format!(
        "id: {}\ntitle: {}\ndate: {}\ndraft: {}\ntags: {}\ndescription: {}\n---\n{}",
        p.slug, p.meta.title, p.meta.date, p.meta.draft,
        p.meta.tags.join(", "), p.meta.description, p.body_md
    ))
}

/// `delete <id> --yes`：先移出 posts/ 再删除，任何时刻都不是"删了一半"。
pub fn remove(root: &Path, id: &str) -> Result<(), String> {
    let (path, _post) = find_post(root, id)?;
    let filename = path.file_name().and_then(|s| s.to_str()).unwrap_or("post.md");
    let bak = root.join("posts").join(format!(".{}.old", filename));
    let _ = fs::remove_file(&bak);
    fs::rename(&path, &bak).map_err(|e| format!("移出文章失败: {}", e))?;
    fs::remove_file(&bak).map_err(|e| format!("删除文章失败: {}", e))?;
    Ok(())
}

/// `validate <file>`：只做 frontmatter/内容校验，不构建站点（供编辑器保存钩子调用）。
pub fn validate_file(path: &Path) -> Result<(), String> {
    if !path.is_file() {
        return Err(format!("文件不存在: {}", path.display()));
    }
    let p = Post::read(path)?;
    p.validate(path)
}
