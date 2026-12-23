#[cfg(test)]
mod tests;

mod api;
mod build;
mod config;
mod content;
mod ext;
mod i18n;
mod post;
mod publish;
mod serve;
mod target;
mod template;
mod util;
mod verify;

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn usage() {
    println!(
        "markblog — Rust + Markdown 博客引擎\n\n\
         用法:\n\
         \x20 markblog new <slug>       新建一篇文章 (posts/YYYY-MM-DD-<slug>.md)\n\
         \x20 markblog build           构建站点到 dist/（默认启用增量构建）\n\
         \x20   --drafts              构建时包含草稿\n\
         \x20   --base-url <url>      覆盖 RSS/sitemap/robots 的站点地址\n\
         \x20   --out-dir <name>      产物目录名（默认 dist）\n\
         \x20   --no-incremental      强制全量重建\n\
         \x20   --json                单行 JSON 报告，供 CI 读取\n\
         \x20 markblog serve         本地预览（默认 8080，产物写 preview/）\n\
         \x20   --port <n>            指定端口\n\
         \x20 markblog api           控制面后端 API（默认 127.0.0.1:8090）\n\
         \x20   --port <n>            指定端口（0 = 由系统分配）\n\
         \x20   --bind <addr>         绑定地址；非 loopback 需 MARKBLOG_TOKEN\n\
         \x20 markblog verify        校验产物，默认严格模式并输出单行 JSON\n\
         \x20   --base-url <url>     期望的部署地址\n\
         \x20   --dir <name>         要校验的产物目录（默认 dist）\n\
         \x20   --no-strict          允许本地地址（仅预览态自检）\n\
         \x20 markblog clean         删除产物、暂存目录与增量缓存\n\
         \x20 markblog help          显示本帮助\n"
    );
}

fn arg_value(args: &[String], flag: &str) -> Option<String> {
    args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned()
}

fn has(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a == flag)
}

fn out_dir(root: &Path, args: &[String]) -> Result<PathBuf, String> {
    let name = arg_value(args, "--out-dir").unwrap_or_else(|| "dist".into());
    if name.is_empty() || name.contains('/') || name.contains('\\') || name.starts_with('.') {
        return Err(format!("--out-dir 非法: {:?}（只允许单层目录名）", name));
    }
    Ok(root.join(name))
}

fn cmd_new(root: &Path, slug: &str) -> Result<(), String> {
    if slug.trim().is_empty() {
        return Err("slug 不能为空".into());
    }
    // 文件名与文章页、标签页共用同一套 ASCII 规范化，避免"新建时合法、构建时变样"。
    // 但标题是内容，保留用户原文（仅剔除会破坏 TOML 的字符）。
    let safe = util::ascii_slug(slug);
    let display_title: String = slug
        .trim()
        .chars()
        .filter(|c| !matches!(c, '"' | '\\' | '\n' | '\r'))
        .collect();
    let display_title = if display_title.is_empty() { safe.clone() } else { display_title };
    let dir = root.join("posts");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let date = util::today(config::Config::load(root)?.offset_minutes());
    let path = dir.join(format!("{}-{}.md", date, safe));
    if path.exists() {
        return Err(format!("文件已存在: {}", path.display()));
    }
    let body = format!(
        "+++\ntitle = \"{}\"\ndate = \"{}\"\ndescription = \"一句话摘要\"\ntags = [\"rust\"]\ndraft = true\n+++\n\n# {}\n\n在这里用 Markdown 写正文。\n\n- 支持表格、脚注、任务列表\n- 代码块带高亮钩子（可自行接 highlight.js）\n\n```rust\nfn main() {{\n    println!(\"hello, markblog\");\n}}\n```\n",
        display_title, date, display_title
    );
    fs::write(&path, body).map_err(|e| e.to_string())?;
    println!("已创建: {}", path.display());
    println!("把 draft 改成 false（或删掉该行）即可发布。");
    Ok(())
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    let cmd = args.first().map(|s| s.as_str()).unwrap_or("help");
    let root: PathBuf = env::current_dir().map_err(|e| e.to_string())?;

    match cmd {
        "build" => {
            let base = arg_value(&args, "--base-url");
            let out = out_dir(&root, &args)?;
            let r = build::build(&root, build::BuildOptions {
                include_drafts: has(&args, "--drafts"),
                base_url: base.as_deref(),
                out_dir: &out,
                incremental: !has(&args, "--no-incremental"),
            })?;
            if has(&args, "--json") {
                println!("{}", r.to_json());
            } else {
                println!("构建完成: {} 篇文章, {} 个标签, {} 个文件 -> {}",
                    r.posts, r.tags, r.files, r.out_dir);
                println!("分页 {} 页 / 归档 {} 个年份 / 站内链接 {} 条", r.pages, r.years, r.links);
                println!("base_url: {} | 主题: {} | 语言: {}", r.base_url, r.theme, r.language);
                println!("digest: {}", r.digest);
                if r.skipped {
                    println!("增量命中: 输入与产物均未变化，跳过重建");
                }
                for w in &r.warnings {
                    println!("警告: {}", w);
                }
            }
        }
        "verify" => {
            let base = arg_value(&args, "--base-url");
            let dir = build::dist_dir(&root);
            let dir = if let Some(name) = arg_value(&args, "--dir") {
                root.join(name)
            } else { dir };
            let mut cfg = config::Config::load(&root)?;
            cfg.set_base_url(base.as_deref())?;
            let strict = !has(&args, "--no-strict");
            let r = verify::check(&dir, cfg.base(), strict)?;
            println!("{}", r.to_json());
            if !r.ok() {
                return Err(format!("校验未通过: {} 个问题", r.issues.len()));
            }
        }
        "serve" => {
            let port: u16 = arg_value(&args, "--port")
                .and_then(|s| s.parse().ok())
                .unwrap_or(8080);
            serve::serve(&root, port)?;
        }
        "api" => {
            let port: u16 = arg_value(&args, "--port")
                .and_then(|s| s.parse().ok())
                .unwrap_or(8090);
            let bind = arg_value(&args, "--bind").unwrap_or_else(|| "127.0.0.1".into());
            api::serve_api(&root, port, &bind)?;
        }
        "new" => {
            let slug = args.get(1).ok_or("用法: markblog new <slug>")?;
            cmd_new(&root, slug)?;
        }
        "clean" => build::clean(&root)?,
        "help" | "-h" | "--help" => usage(),
        other => return Err(format!("未知命令: {}（试试 markblog help）", other)),
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("错误: {}", e);
        std::process::exit(1);
    }
}
