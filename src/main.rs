#[cfg(test)]
mod tests;

mod assets;
mod build;
mod config;
mod content;
mod ext;
mod i18n;
mod post;
mod publish;
mod scaffold;
mod serve;
mod target;
mod template;
mod util;
mod verify;

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn usage() {
    println!(
        "markblog {VERSION} — Rust + Markdown 静态博客引擎（纯 CLI）\n\n\
         用法:\n\
         \x20 markblog init [dir]                    初始化站点（空目录；内嵌默认模板/主题/i18n）\n\
         \x20 markblog new <slug> [--draft]          新建文章 posts/YYYY-MM-DD-<slug>.md（默认 draft）\n\
         \x20 markblog list [--json]                 列出文章（含草稿）\n\
         \x20 markblog show <id> [--json]            查看文章元数据与正文\n\
         \x20 markblog edit <id>                     用 $EDITOR/$VISUAL 打开文章\n\
         \x20 markblog delete <id> --yes             删除文章（必须显式 --yes）\n\
         \x20 markblog validate <file> [--json]      只校验 frontmatter/内容，不构建\n\
         \x20 markblog assets add <file> [--json]    复制图片到 static/uploads/ 并打印 Markdown 引用\n\
         \x20 markblog assets list [--json]          列出 static/uploads/ 资源\n\
         \x20 markblog assets rm <id> --yes          删除资源（必须显式 --yes）\n\
         \x20 markblog config list [--json]          列出配置生效值、类型与来源层\n\
         \x20 markblog config get <key>              读取单个配置生效值\n\
         \x20 markblog config set <key> <value> [--dry-run]\n\
         \x20                                        校验后原子写 blog.toml（--dry-run 只打印 diff）\n\
         \x20 markblog build [--base-url URL] [--drafts] [--out-dir NAME] [--no-incremental] [--json]\n\
         \x20                                        构建站点到 dist/（默认增量）\n\
         \x20 markblog verify [--base-url URL] [--dir NAME] [--no-strict]\n\
         \x20                                        校验产物，默认严格模式，输出单行 JSON\n\
         \x20 markblog serve [--port N]              本地预览（默认 8080，产物写 preview/）\n\
         \x20 markblog publish [--target NAME] [--base-url URL] [--dry-run] [--json]\n\
         \x20                                        严格 verify 后发布；--dry-run 只出摘要不调用适配器\n\
         \x20 markblog doctor [--json]               版本/配置/主题/i18n/发布目标就绪诊断\n\
         \x20 markblog clean                         清理产物、暂存目录与增量缓存\n\
         \x20 markblog --version                     显示版本\n\
         \x20 markblog help                          显示本帮助\n"
    );
}

fn arg_value(args: &[String], flag: &str) -> Option<String> {
    args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned()
}

fn has(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a == flag)
}


/// 参数白名单校验：未知 flag 直接视为输入错误（退出码 2），避免拼错参数时静默执行。
fn check_flags(args: &[String], value_flags: &[&str], bool_flags: &[&str]) -> Result<(), CliErr> {
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a.starts_with("--") {
            if bool_flags.contains(&a) {
                i += 1;
            } else if value_flags.contains(&a) {
                if i + 1 >= args.len() {
                    return Err(CliErr::new(2, format!("参数 {} 需要一个值", a)));
                }
                i += 2;
            } else {
                return Err(CliErr::new(2, format!("未知参数: {}（试试 markblog help）", a)));
            }
        } else {
            i += 1;
        }
    }
    Ok(())
}

fn out_dir(root: &Path, args: &[String]) -> Result<PathBuf, String> {
    let name = arg_value(args, "--out-dir").unwrap_or_else(|| "dist".into());
    if name.is_empty() || name.contains('/') || name.contains('\\') || name.starts_with('.') {
        return Err(format!("--out-dir 非法: {:?}（只允许单层目录名）", name));
    }
    Ok(root.join(name))
}

struct CliErr {
    code: i32,
    msg: String,
}

impl CliErr {
    fn new(code: i32, msg: impl Into<String>) -> Self {
        Self { code, msg: msg.into() }
    }
    fn plain(msg: impl Into<String>) -> Self {
        Self::new(1, msg)
    }
}

impl From<String> for CliErr {
    fn from(s: String) -> Self { Self::plain(s) }
}

fn status_to_exit(status: u16) -> i32 {
    match status {
        400 => 2,
        409 => 3,
        501 => 4,
        _ => 1,
    }
}

fn json_field(text: &str, key: &str) -> Option<String> {
    let pat = format!("\"{}\":\"", key);
    let s = text.find(&pat)? + pat.len();
    let mut out = String::new();
    let mut chars = text[s..].chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                'n' => out.push('\n'), 't' => out.push('\t'), 'r' => out.push('\r'),
                other => out.push(other),
            },
            c => out.push(c),
        }
    }
    None
}

fn json_num(text: &str, key: &str) -> Option<String> {
    let pat = format!("\"{}\":", key);
    let s = text.find(&pat)? + pat.len();
    let rest = &text[s..];
    let end = rest.find(|c: char| !c.is_ascii_digit() && c != '-').unwrap_or(rest.len());
    if end == 0 { None } else { Some(rest[..end].to_string()) }
}

fn json_bool(text: &str, key: &str) -> Option<bool> {
    let pat = format!("\"{}\":", key);
    let s = text.find(&pat)? + pat.len();
    let rest = &text[s..];
    if rest.starts_with("true") { Some(true) }
    else if rest.starts_with("false") { Some(false) }
    else { None }
}

/// 列出单层目录名（主题、i18n 等诊断用）。
fn dir_names(root: &Path, sub: &str) -> Vec<String> {
    let mut v = Vec::new();
    if let Ok(rd) = fs::read_dir(root.join(sub)) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                v.push(e.file_name().to_string_lossy().to_string());
            }
        }
    }
    v.sort();
    v
}

fn file_stems(root: &Path, sub: &str, ext: &str) -> Vec<String> {
    let mut v = Vec::new();
    if let Ok(rd) = fs::read_dir(root.join(sub)) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|s| s.to_str()) == Some(ext) {
                if let Some(s) = p.file_stem().and_then(|s| s.to_str()) {
                    v.push(s.to_string());
                }
            }
        }
    }
    v.sort();
    v
}

fn json_str_array(v: &[String]) -> String {
    format!("[{}]", v.iter().map(|s| util::json_str(s)).collect::<Vec<_>>().join(","))
}

fn doctor_json(root: &Path) -> Result<String, String> {
    let cfg = config::Config::load(root)?;
    let config_json = config::list_json(root)?;
    let posts = post::load_posts(root, true).map(|p| p.len()).unwrap_or(0);
    let themes = dir_names(root, "themes");
    let i18n = file_stems(root, "i18n", "toml");
    let extensions: Vec<String> = ext::Extensions::builtin().registry().iter().map(|(point, id, ver)| format!(
        "{{\"point\":{},\"id\":{},\"contract_version\":{},\"healthy\":true}}",
        util::json_str(point), util::json_str(id), util::json_str(ver)
    )).collect();
    let targets = publish::targets_info(root)?;
    let target_json: Vec<String> = targets.iter().map(|t| format!(
        "{{\"name\":{},\"adapter\":{},\"required_env\":{},\"ready\":{}}}",
        util::json_str(&t.name), util::json_str(&t.adapter),
        json_str_array(&t.required_env), t.ready
    )).collect();
    let effective: Vec<String> = config::CONFIG_SCHEMA.iter()
        .filter_map(|f| cfg.value(f.key).map(|v| format!("{}:{}", util::json_str(f.key), util::json_str(&v))))
        .collect();
    Ok(format!(
        "{{\"version\":{},\"contract_version\":{},\"posts\":{},\"themes\":{},\"i18n\":{},\"config\":{},\"effective\":{{{}}},\"extensions\":[{}],\"targets\":[{}]}}",
        util::json_str(VERSION), util::json_str(ext::CONTRACT_VERSION), posts,
        json_str_array(&themes), json_str_array(&i18n), config_json,
        effective.join(","), extensions.join(","), target_json.join(",")
    ))
}

fn doctor_human(root: &Path) -> Result<String, String> {
    let cfg = config::Config::load(root)?;
    let mut out = format!("markblog {}\n", VERSION);
    out.push_str(&format!("posts: {}\n", post::load_posts(root, true).map(|p| p.len()).unwrap_or(0)));
    out.push_str(&format!("themes: {}\n", dir_names(root, "themes").join(", ")));
    out.push_str(&format!("i18n: {}\n", file_stems(root, "i18n", "toml").join(", ")));
    out.push_str("config:\n");
    for f in config::CONFIG_SCHEMA {
        let v = cfg.value(f.key).unwrap_or_default();
        out.push_str(&format!("  {:<12} = {} ({})\n", f.key, v, f.ty));
    }
    let targets = publish::targets_info(root)?;
    out.push_str("extensions:\n");
    for (point, id, ver) in ext::Extensions::builtin().registry() {
        out.push_str(&format!("  {} {} (contract_version {})\n", point, id, ver));
    }
    out.push_str("publish targets:\n");
    for t in &targets {
        let env = if t.required_env.is_empty() { "-".to_string() } else { t.required_env.join(",") };
        out.push_str(&format!("  {:<16} {:<12} required_env={} ready={}\n",
            t.name, t.adapter, env, t.ready));
    }
    Ok(out)
}

fn human_publish(json: &str) -> String {
    let dry = json_bool(json, "dry_run").unwrap_or(false);
    let mut out = String::new();
    out.push_str(if dry { "发布预演（未调用适配器）\n" } else { "发布完成\n" });
    for key in ["target", "adapter", "contract_version", "base_url", "digest", "dir", "exec"] {
        if let Some(v) = json_field(json, key) {
            out.push_str(&format!("{}: {}\n", key, v));
        }
    }
    for key in ["files", "links", "added", "changed", "removed"] {
        if let Some(v) = json_num(json, key) {
            out.push_str(&format!("{}: {}\n", key, v));
        }
    }
    if let Some(samples_start) = json.find("\"diff_samples\":[") {
        let rest = &json[samples_start + "\"diff_samples\":[".len()..];
        if let Some(end) = rest.find(']') {
            let inner = &rest[..end];
            if !inner.trim().is_empty() {
                out.push_str(&format!("diff_samples: {}\n", inner.replace('"', "")));
            }
        }
    }
    out
}

fn run() -> Result<(), CliErr> {
    let args: Vec<String> = env::args().skip(1).collect();
    let cmd = args.first().map(|s| s.as_str()).unwrap_or("help");
    let root: PathBuf = env::current_dir().map_err(|e| CliErr::plain(e.to_string()))?;

    match cmd {
        "help" | "-h" | "--help" => usage(),
        "--version" | "-V" | "version" => println!("markblog {}", VERSION),
        "init" => {
            let target = args.get(1).cloned().unwrap_or_else(|| ".".into());
            let dir = if Path::new(&target).is_absolute() { PathBuf::from(&target) } else { root.join(&target) };
            let done = scaffold::init(&dir).map_err(|e| CliErr::new(2, e))?;
            println!("已初始化站点: {}", done.display());
            println!("下一步:");
            println!("  markblog new my-first-post");
            println!("  markblog build --base-url https://your.domain");
            println!("  markblog verify --base-url https://your.domain");
            println!("  markblog serve");
            println!("（Docker 环境可用: scripts/markblog.sh <命令> 或 docker compose run --rm cli <命令>）");
        }
        "new" => {
            check_flags(&args[1..], &[], &["--draft"])?;
            let slug = args.get(1).ok_or_else(|| CliErr::new(2, "用法: markblog new <slug> [--draft]"))?;
            if slug.starts_with("--") {
                return Err(CliErr::new(2, "用法: markblog new <slug> [--draft]"));
            }
            let path = content::create(&root, slug, true).map_err(|e| CliErr::new(1, e))?;
            println!("已创建: {}", path.display());
            println!("把 draft 改成 false（或删掉该行）即可发布。");
        }
        "list" => {
            check_flags(&args[1..], &[], &["--json"])?;
            let text = content::list_human(&root)?;
            if has(&args, "--json") {
                println!("{}", content::list_json(&root)?);
            } else {
                print!("{}", text);
            }
        }
        "show" => {
            check_flags(&args[1..], &[], &["--json"])?;
            let id = args.get(1).ok_or_else(|| CliErr::new(2, "用法: markblog show <id> [--json]"))?;
            if has(&args, "--json") {
                println!("{}", content::show_json(&root, id).map_err(|e| CliErr::new(1, e))?);
            } else {
                println!("{}", content::show_human(&root, id).map_err(|e| CliErr::new(1, e))?);
            }
        }
        "edit" => {
            check_flags(&args[1..], &[], &[])?;
            let id = args.get(1).ok_or_else(|| CliErr::new(2, "用法: markblog edit <id>"))?;
            let path = post::find_path(&root, id)
                .ok_or_else(|| CliErr::new(1, format!("文章不存在: {}", id)))?;
            let editor = env::var("VISUAL").ok().filter(|s| !s.trim().is_empty())
                .or_else(|| env::var("EDITOR").ok().filter(|s| !s.trim().is_empty()))
                .ok_or_else(|| CliErr::new(2, "未设置 $EDITOR/$VISUAL：请设置编辑器，或直接打开文件编辑"))?;
            let mut parts = editor.split_whitespace();
            let bin = parts.next().ok_or_else(|| CliErr::new(2, "$EDITOR 为空"))?;
            let status = Command::new(bin).args(parts).arg(&path).status()
                .map_err(|e| CliErr::new(1, format!("启动编辑器 {:?} 失败: {}", editor, e)))?;
            if !status.success() {
                return Err(CliErr::new(1, format!("编辑器退出码非 0: {:?}", status.code())));
            }
        }
        "delete" => {
            check_flags(&args[1..], &[], &["--yes"])?;
            let id = args.get(1).ok_or_else(|| CliErr::new(2, "用法: markblog delete <id> --yes"))?;
            if !has(&args, "--yes") {
                return Err(CliErr::new(2, "删除文章必须显式加 --yes 确认（不可恢复）"));
            }
            content::remove(&root, id).map_err(|e| CliErr::new(1, e))?;
            println!("已删除: {}", id);
        }
        "validate" => {
            check_flags(&args[1..], &[], &["--json"])?;
            let file = args.get(1).ok_or_else(|| CliErr::new(2, "用法: markblog validate <file> [--json]"))?;
            let path = if Path::new(file).is_absolute() { PathBuf::from(file) } else { root.join(file) };
            match content::validate_file(&path) {
                Ok(()) => {
                    if has(&args, "--json") {
                        println!("{{\"ok\":true,\"file\":{}}}", util::json_str(&path.display().to_string()));
                    } else {
                        println!("校验通过: {}", path.display());
                    }
                }
                Err(e) => {
                    if has(&args, "--json") {
                        println!("{{\"ok\":false,\"file\":{},\"error\":{}}}",
                            util::json_str(&path.display().to_string()), util::json_str(&e));
                    }
                    return Err(CliErr::new(2, e));
                }
            }
        }
        "assets" => {
            let sub = args.get(1).map(|s| s.as_str()).unwrap_or("list");
            match sub {
                "add" => {
                    check_flags(&args[2..], &[], &["--json"])?;
                    let file = args.get(2).ok_or_else(|| CliErr::new(2, "用法: markblog assets add <file> [--json]"))?;
                    let path = if Path::new(file).is_absolute() { PathBuf::from(file) } else { root.join(file) };
                    let added = assets::add(&root, &path).map_err(|e| CliErr::new(2, e))?;
                    if has(&args, "--json") {
                        println!("{}", added.to_json());
                    } else {
                        println!("已添加资源: {}", added.file);
                        println!("Markdown: {}", added.markdown);
                    }
                }
                "list" => {
                    check_flags(&args[2..], &[], &["--json"])?;
                    if has(&args, "--json") {
                        println!("{}", assets::list_json(&root)?);
                    } else {
                        print!("{}", assets::list_human(&root)?);
                    }
                }
                "rm" => {
                    check_flags(&args[2..], &[], &["--yes"])?;
                    let id = args.get(2).ok_or_else(|| CliErr::new(2, "用法: markblog assets rm <id> --yes"))?;
                    if !has(&args, "--yes") {
                        return Err(CliErr::new(2, "删除资源必须显式加 --yes 确认（不可恢复）"));
                    }
                    assets::remove(&root, id).map_err(|e| CliErr::new(2, e))?;
                    println!("已删除资源: {}", id);
                }
                other => return Err(CliErr::new(2, format!("未知 assets 子命令: {}（可用 add|list|rm）", other))),
            }
        }
        "config" => {
            let sub = args.get(1).map(|s| s.as_str()).unwrap_or("list");
            match sub {
                "list" => {
                    check_flags(&args[2..], &[], &["--json"])?;
                    if has(&args, "--json") {
                        println!("{}", config::list_json(&root)?);
                    } else {
                        print!("{}", config::list_human(&root)?);
                    }
                }
                "get" => {
                    check_flags(&args[2..], &[], &[])?;
                    let key = args.get(2).ok_or_else(|| CliErr::new(2, "用法: markblog config get <key>"))?;
                    println!("{}", config::get_value(&root, key).map_err(|e| CliErr::new(2, e))?);
                }
                "set" => {
                    check_flags(&args[2..], &[], &["--dry-run"])?;
                    let key = args.get(2).ok_or_else(|| CliErr::new(2, "用法: markblog config set <key> <value> [--dry-run]"))?;
                    let value = args.get(3).ok_or_else(|| CliErr::new(2, "用法: markblog config set <key> <value> [--dry-run]"))?;
                    let dry = has(&args, "--dry-run");
                    let msg = config::set_value(&root, key, value, dry).map_err(|e| CliErr::new(2, e))?;
                    if dry { println!("预演: {}", msg); } else { println!("已更新: {}", msg); }
                }
                other => return Err(CliErr::new(2, format!("未知 config 子命令: {}（可用 list|get|set）", other))),
            }
        }
        "build" => {
            check_flags(&args[1..], &["--base-url", "--out-dir"], &["--drafts", "--no-incremental", "--json"])?;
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
            check_flags(&args[1..], &["--base-url", "--dir"], &["--no-strict"])?;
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
                return Err(CliErr::new(3, format!("校验未通过: {} 个问题", r.issues.len())));
            }
        }
        "serve" => {
            check_flags(&args[1..], &["--port"], &[])?;
            let port: u16 = arg_value(&args, "--port")
                .and_then(|s| s.parse().ok())
                .unwrap_or(8080);
            serve::serve(&root, port)?;
        }
        "publish" => {
            check_flags(&args[1..], &["--target", "--base-url"], &["--dry-run", "--json"])?;
            let target = arg_value(&args, "--target").unwrap_or_else(|| "dist".into());
            let base = arg_value(&args, "--base-url");
            let dry = has(&args, "--dry-run");
            match publish::publish(&root, publish::PublishOptions {
                target: &target,
                base_url: base.as_deref(),
                dry_run: dry,
            }) {
                Ok(json) => {
                    if has(&args, "--json") {
                        println!("{}", json);
                    } else {
                        print!("{}", human_publish(&json));
                    }
                }
                Err((status, msg)) => return Err(CliErr::new(status_to_exit(status), msg)),
            }
        }
        "doctor" => {
            check_flags(&args[1..], &[], &["--json"])?;
            if has(&args, "--json") {
                println!("{}", doctor_json(&root)?);
            } else {
                print!("{}", doctor_human(&root)?);
            }
        }
        "clean" => build::clean(&root)?,
        other => return Err(CliErr::new(2, format!("未知命令: {}（试试 markblog help）", other))),
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("错误: {}", e.msg);
        std::process::exit(e.code);
    }
}

