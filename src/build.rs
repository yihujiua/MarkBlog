use crate::config::Config;
use crate::ext::{Extensions, Renderer};
use crate::i18n::I18n;
use crate::post::{add_heading_anchors, esc, Post, TocEntry};
use crate::template::{theme_dir, Templates};
use crate::util::{self, year};
use crate::verify;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

pub struct BuildOptions<'a> {
    pub include_drafts: bool,
    pub base_url: Option<&'a str>,
    pub out_dir: &'a Path,
    pub incremental: bool,
}

pub struct Report {
    pub posts: usize,
    pub tags: usize,
    pub files: usize,
    pub base_url: String,
    pub pages: usize,
    pub years: usize,
    pub links: usize,
    pub warnings: Vec<String>,
    pub digest: String,
    pub out_dir: String,
    pub skipped: bool,
    pub theme: String,
    pub language: String,
}

impl Report {
    /// 机器可判定的构建结果，供 CI 与部署脚本读取。
    pub fn to_json(&self) -> String {
        let arr = |v: &[String]| -> String {
            format!("[{}]", v.iter().map(|s| util::json_str(s)).collect::<Vec<_>>().join(","))
        };
        format!(
            "{{\"ok\":true,\"posts\":{},\"tags\":{},\"files\":{},\"pages\":{},\"years\":{},\"links\":{},\"digest\":{},\"base_url\":{},\"out_dir\":{},\"theme\":{},\"language\":{},\"incremental_hit\":{},\"warnings\":{}}}",
            self.posts, self.tags, self.files, self.pages, self.years, self.links,
            util::json_str(&self.digest), util::json_str(&self.base_url),
            util::json_str(&self.out_dir), util::json_str(&self.theme),
            util::json_str(&self.language), self.skipped, arr(&self.warnings)
        )
    }
}

/// 站点级统计与版本信息，注入模板（Base / Home）。
struct SiteInfo {
    post_count: String,
    tag_count: String,
    year_count: String,
    latest_year: String,
    asset_version: String,
}

fn site_vars<'a>(cfg: &'a Config, year_str: &'a str, base_path: &'a str, info: &'a SiteInfo) -> Vec<(&'static str, &'a str)> {
    vec![
        ("site_title", cfg.title.as_str()),
        ("description", cfg.description.as_str()),
        ("author", cfg.author.as_str()),
        ("language", cfg.language.as_str()),
        ("year", year_str),
        ("base_path", base_path),
        ("post_count", info.post_count.as_str()),
        ("tag_count", info.tag_count.as_str()),
        ("year_count", info.year_count.as_str()),
        ("latest_year", info.latest_year.as_str()),
        ("asset_version", info.asset_version.as_str()),
    ]
}

/// 所有 fill 的统一入口：自动注入全套 i18n 变量，严格模式下不会因漏键报错。
fn tfill(tpl: &str, vars: &[(&str, &str)], i18n: &I18n, r: &dyn Renderer) -> Result<String, String> {
    let mut m: HashMap<&str, &str> = vars.iter().copied().collect();
    for (k, v) in i18n.pairs() {
        m.insert(k, v);
    }
    r.fill(tpl, &m)
}

fn page(tpls: &Templates, cfg: &Config, i18n: &I18n, r: &dyn Renderer, title: &str, content: &str, info: &SiteInfo) -> Result<String, String> {
    let yr = year(cfg.offset_minutes());
    let bp = cfg.base_path();
    let mut v: Vec<(&str, &str)> = site_vars(cfg, &yr, &bp, info);
    v.push(("title", title));
    v.push(("content", content));
    tfill(tpls.base(), &v, i18n, r)
}

/// 生成文章右侧 TOC HTML（无标题时返回空串）。
fn toc_html(entries: &[TocEntry]) -> String {
    if entries.is_empty() { return String::new(); }
    let mut s = String::from("<aside class=\"toc\" aria-label=\"目录\"><details class=\"toc-box\" open><summary>目录</summary><ul>");
    for e in entries {
        let cls = if e.level >= 3 { " class=\"toc-l3\"" } else { "" };
        s.push_str(&format!("<li{}><a href=\"#{}\">{}</a></li>", cls, esc(&e.id), esc(&e.text)));
    }
    s.push_str("</ul></details></aside>");
    s
}

fn tag_links(p: &Post, bp: &str) -> String {
    p.meta
        .tags
        .iter()
        .map(|t| format!("<a class=\"tag\" href=\"{}/tags/{}.html\">#{}</a>", bp, url_tag(t), esc(t)))
        .collect::<Vec<_>>()
        .join(" ")
}

fn list_item(p: &Post, bp: &str) -> String {
    format!(
        "<li><a class=\"post-link\" href=\"{}{}\">{}</a><time>{}</time><p>{}</p><div class=\"tags\">{}</div></li>",
        bp,
        p.url(),
        esc(&p.meta.title),
        esc(&p.meta.date),
        esc(&p.summary()),
        tag_links(p, bp)
    )
}


/// Markdown 正文里写在源文件中的根相对链接（`/posts/x.html`、`/static/uploads/x.png`）
/// 在子路径部署（如 GitHub Pages 项目页 `/MarkBlog/`）时必须补上 base_path 前缀。
/// 只处理 href/src 的 `/` 开头且非协议相对（`//`）的引用；已带前缀的不重复添加；
/// `bp` 为空时原样返回，默认构建 digest 不变。
fn rewrite_root_relative_links(html: &str, bp: &str) -> String {
    if bp.is_empty() { return html.to_string(); }
    let prefix = format!("{}/", bp);
    let kws = ["href=\"", "src=\"", "href='", "src='"];
    let mut out = String::with_capacity(html.len());
    let mut i = 0usize;
    while i < html.len() {
        let mut best: Option<(usize, &str, char)> = None;
        for kw in kws {
            if let Some(pos) = html[i..].find(kw) {
                let abs = i + pos;
                if best.map(|(p, _, _)| abs < p).unwrap_or(true) {
                    let quote = kw.chars().last().unwrap();
                    best = Some((abs, kw, quote));
                }
            }
        }
        let Some((pos, kw, quote)) = best else {
            out.push_str(&html[i..]);
            break;
        };
        out.push_str(&html[i..pos + kw.len()]);
        let vstart = pos + kw.len();
        if let Some(vend_rel) = html[vstart..].find(quote) {
            let vend = vstart + vend_rel;
            let value = &html[vstart..vend];
            let should_prefix = value.starts_with('/')
                && !value.starts_with("//")
                && value != bp
                && !value.starts_with(&prefix);
            if should_prefix {
                out.push_str(bp);
            }
            out.push_str(value);
            out.push(quote);
            i = vend + 1;
        } else {
            out.push_str(&html[vstart..]);
            break;
        }
    }
    out
}

/// 双语文章约定：文件名 slug 以 `-zh` / `-en` 结尾时视为同一篇文章的两种语言版本，
/// 返回 (去掉后缀的 base, "zh"|"en")。
pub fn split_translation_slug(slug: &str) -> Option<(&str, &str)> {
    if let Some(base) = slug.strip_suffix("-zh") {
        if !base.is_empty() { return Some((base, "zh")); }
    }
    if let Some(base) = slug.strip_suffix("-en") {
        if !base.is_empty() { return Some((base, "en")); }
    }
    None
}

/// 文章页右上角的语言切换片段：只有配对（同 base 同时存在 -zh 与 -en）才输出。
/// 当前语言高亮为不可点击文本，另一种语言是指向对应文章页的链接。
fn lang_switch_html(slug: &str, bp: &str, groups: &BTreeMap<String, BTreeMap<String, String>>) -> String {
    let Some((base, lang)) = split_translation_slug(slug) else { return String::new(); };
    let Some(group) = groups.get(base) else { return String::new(); };
    let (Some(zh), Some(en)) = (group.get("zh"), group.get("en")) else { return String::new(); };
    match lang {
        "zh" => format!(
            "<span class=\"lang-current\" lang=\"zh-CN\">中文</span><span class=\"lang-sep\">/</span><a href=\"{}/posts/{}.html\" lang=\"en\" hreflang=\"en\">English</a>",
            bp, esc(en)),
        "en" => format!(
            "<a href=\"{}/posts/{}.html\" lang=\"zh-CN\" hreflang=\"zh-CN\">中文</a><span class=\"lang-sep\">/</span><span class=\"lang-current\" lang=\"en\">English</span>",
            bp, esc(zh)),
        _ => String::new(),
    }
}

/// 标签名 -> 文件名片段，与文章 slug 共用同一套 ASCII 规范化。
pub fn url_tag(tag: &str) -> String {
    util::ascii_slug(tag)
}

/// 第 1 页是首页，其余落在 /page/N.html
fn page_url(n: usize) -> String {
    if n <= 1 { "/".to_string() } else { format!("/page/{}.html", n) }
}

/// 分页窗口：只渲染首尾与当前页附近 2 页，避免链接数随页数 O(N²) 增长。
/// `page_url` 返回站内路径（不含 base_path），这里拼 HTML 时补前缀。
fn pagination_html(cur: usize, total: usize, i18n: &I18n, bp: &str) -> String {
    if total <= 1 {
        return String::new();
    }
    let mut s = String::from("<nav class=\"pagination\" aria-label=\"分页\">");
    if cur > 1 {
        s.push_str(&format!("<a class=\"prev\" href=\"{}{}\">&larr; {}</a>",
            bp, page_url(cur - 1), esc(i18n.get("i18n_prev"))));
    } else {
        s.push_str(&format!("<span class=\"prev disabled\">&larr; {}</span>", esc(i18n.get("i18n_prev"))));
    }
    let mut prev = 0usize;
    for n in 1..=total {
        if n == 1 || n == total || n.abs_diff(cur) <= 2 {
            if prev != 0 && n - prev > 1 {
                s.push_str("<span class=\"ellipsis\">…</span>");
            }
            if n == cur {
                s.push_str(&format!("<span class=\"current\">{}</span>", n));
            } else {
                s.push_str(&format!("<a href=\"{}{}\">{}</a>", bp, page_url(n), n));
            }
            prev = n;
        }
    }
    if cur < total {
        s.push_str(&format!("<a class=\"next\" href=\"{}{}\">{} &rarr;</a>",
            bp, page_url(cur + 1), esc(i18n.get("i18n_next"))));
    } else {
        s.push_str(&format!("<span class=\"next disabled\">{} &rarr;</span>", esc(i18n.get("i18n_next"))));
    }
    s.push_str(&format!("<span class=\"page-indicator\">{}</span>",
        esc(&i18n.format2("i18n_page_indicator", &cur.to_string(), &total.to_string()))));
    s.push_str("</nav>");
    s
}

/// 通用分节分页导航（标签页 / 年份归档页）：链接路径由 `url_for(n)` 提供（不含 base_path）。
fn section_pagination_html(
    cur: usize, total: usize, i18n: &I18n, bp: &str, url_for: &dyn Fn(usize) -> String,
) -> String {
    if total <= 1 { return String::new(); }
    let mut s = String::from("<nav class=\"pagination\" aria-label=\"分页\">");
    if cur > 1 {
        s.push_str(&format!("<a class=\"prev\" href=\"{}{}\">&larr; {}</a>",
            bp, url_for(cur - 1), esc(i18n.get("i18n_prev"))));
    } else {
        s.push_str(&format!("<span class=\"prev disabled\">&larr; {}</span>", esc(i18n.get("i18n_prev"))));
    }
    let mut prev = 0usize;
    for n in 1..=total {
        if n == 1 || n == total || n.abs_diff(cur) <= 2 {
            if prev != 0 && n - prev > 1 {
                s.push_str("<span class=\"ellipsis\">…</span>");
            }
            if n == cur {
                s.push_str(&format!("<span class=\"current\">{}</span>", n));
            } else {
                s.push_str(&format!("<a href=\"{}{}\">{}</a>", bp, url_for(n), n));
            }
            prev = n;
        }
    }
    if cur < total {
        s.push_str(&format!("<a class=\"next\" href=\"{}{}\">{} &rarr;</a>",
            bp, url_for(cur + 1), esc(i18n.get("i18n_next"))));
    } else {
        s.push_str(&format!("<span class=\"next disabled\">{} &rarr;</span>", esc(i18n.get("i18n_next"))));
    }
    s.push_str(&format!("<span class=\"page-indicator\">{}</span>",
        esc(&i18n.format2("i18n_page_indicator", &cur.to_string(), &total.to_string()))));
    s.push_str("</nav>");
    s
}

/// 构建期搜索索引：纯静态 JSON，服务层不新增任何端点。
fn search_index(posts: &[&Post], excerpt_chars: usize) -> String {
    let mut s = String::from("{\"posts\":[\n");
    for (i, p) in posts.iter().enumerate() {
        if i > 0 {
            s.push_str(",\n");
        }
        let tags: Vec<String> = p.meta.tags.iter().map(|t| util::json_str(t)).collect();
        s.push_str(&format!(
            "{{\"title\":{},\"url\":{},\"date\":{},\"tags\":[{}],\"text\":{}}}",
            util::json_str(&p.meta.title),
            util::json_str(&p.url()),
            util::json_str(&p.meta.date),
            tags.join(","),
            util::json_str(&p.search_text(excerpt_chars))
        ));
    }
    s.push_str("\n]}\n");
    s
}

/// 按年份倒序聚合，全部在构建期切片。
fn archive_content(tpls: &Templates, posts: &[&Post], i18n: &I18n, r: &dyn Renderer, bp: &str) -> Result<(String, usize), String> {
    let mut by_year: BTreeMap<&str, Vec<&Post>> = BTreeMap::new();
    for p in posts {
        let y = p.meta.date.get(..4).unwrap_or("未知");
        by_year.entry(y).or_default().push(*p);
    }
    let mut sections = String::new();
    for (y, ps) in by_year.iter().rev() {
        sections.push_str(&format!(
            "<section class=\"archive-year\"><h2>{} <sup>{}</sup></h2><ul class=\"post-list\">",
            esc(y),
            esc(&i18n.format1("i18n_articles", &ps.len().to_string()))
        ));
        for p in ps {
            sections.push_str(&list_item(p, bp));
        }
        sections.push_str("</ul></section>");
    }
    let v = [("years", sections.as_str())];
    Ok((tfill(tpls.archive(), &v, i18n, r)?, by_year.len()))
}

pub fn copy_dir(src: &Path, dst: &Path) -> Result<(), String> {
    if !src.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(src).map_err(|e| format!("读取 {:?} 失败: {}", src, e))? {
        let p = entry.map_err(|e| e.to_string())?.path();
        let name = p.file_name().unwrap_or_default();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        let target = dst.join(name);
        if p.is_dir() {
            copy_dir(&p, &target)?;
        } else {
            let data = fs::read(&p).map_err(|e| format!("读取 {:?} 失败: {}", p, e))?;
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            fs::write(&target, data).map_err(|e| format!("写入 {:?} 失败: {}", target, e))?;
        }
    }
    Ok(())
}

/// 原子提交：Windows 上 rename 不能覆盖已存在的目录，
/// 故先把旧产物挪到 *.old，再把 staging 挪到目标；失败则回滚旧产物。
/// 崩溃恢复：目标不存在但备份存在时，先恢复备份（那是唯一剩下的旧产物）。
pub fn commit(backup: &Path, staging: &Path, out: &Path) -> Result<(), String> {
    if !out.exists() && backup.exists() {
        fs::rename(backup, out).map_err(|e| format!("恢复上次崩溃的备份失败: {}", e))?;
    }
    if backup.exists() {
        fs::remove_dir_all(backup).map_err(|e| format!("清理备份目录失败: {}", e))?;
    }
    let had = out.exists();
    if had {
        fs::rename(out, backup).map_err(|e| format!("备份旧产物失败: {}", e))?;
    }
    if let Err(e) = fs::rename(staging, out) {
        if had {
            let _ = fs::rename(backup, out);
        }
        return Err(format!("提交产物失败（已回滚旧产物）: {}", e));
    }
    if had {
        let _ = fs::remove_dir_all(backup);
    }
    Ok(())
}

// ---- 增量缓存：粒度是整次构建（构建是纯函数，产物依赖全量文章集） ----
struct Cache { key: String, digest: String }

fn json_field(text: &str, key: &str) -> Option<String> {
    let pat = format!("\"{}\":\"", key);
    let start = text.find(&pat)? + pat.len();
    let end = text[start..].find('"')? + start;
    Some(text[start..end].to_string())
}

fn read_cache(p: &Path) -> Option<Cache> {
    let text = fs::read_to_string(p).ok()?;
    Some(Cache { key: json_field(&text, "key")?, digest: json_field(&text, "digest")? })
}

fn write_cache(p: &Path, key: &str, digest: &str) -> Result<(), String> {
    fs::write(p, format!("{{\"key\":{},\"digest\":{}}}\n",
        util::json_str(key), util::json_str(digest)))
        .map_err(|e| format!("写入 {:?} 失败: {}", p, e))
}

fn mtime_stamp(p: &Path) -> u128 {
    fs::metadata(p)
        .and_then(|m| m.modified())
        .map(|t| t.duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos())
        .unwrap_or(0)
}

/// 输入指纹：只读元数据不读内容，这是"增量"的意义所在。
fn input_key(root: &Path, opts: &BuildOptions<'_>, cfg: &Config, tpls: &Templates, i18n: &I18n) -> String {
    fn walk(dir: &Path, prefix: &str, out: &mut Vec<(String, String)>) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            let name = p.file_name().unwrap_or_default().to_string_lossy();
            let rel = if prefix.is_empty() { name.to_string() } else { format!("{}/{}", prefix, name) };
            if p.is_dir() {
                walk(&p, &rel, out);
            } else if !rel.starts_with('.') {
                out.push((rel.clone(), format!("{}:{}", mtime_stamp(&p),
                    fs::metadata(&p).map(|m| m.len()).unwrap_or(0))));
            }
        }
    }
    let mut entries = Vec::new();
    for d in ["posts", "templates", "static", "i18n"] {
        walk(&root.join(d), "", &mut entries);
    }
    let tdir = theme_dir(root, &cfg.theme);
    if tdir != root {
        walk(&tdir, "themes", &mut entries);
    }
    // blog.toml 不再指纹：其值已由 cfg.cache_affecting() 覆盖，且 cfg 在 build() 中
    // 已应用 CLI 覆盖（set_base_url）后再传入，即"最终生效值"（A17）。再对文件做
    // mtime/len 指纹会把 schema 外键、被覆盖的 base_url 等无关变更变成假阳性重建。
    for f in ["Cargo.toml"] {
        let p = root.join(f);
        if p.exists() {
            entries.push((f.into(), format!("{}:{}", mtime_stamp(&p),
                fs::metadata(&p).map(|m| m.len()).unwrap_or(0))));
        }
    }
    entries.sort();
    let mut s = String::new();
    for (k, v) in entries {
        s.push_str(&k); s.push('='); s.push_str(&v); s.push('\n');
    }
    // 配置字段由 schema 的「影响范围」生成缓存键：新增配置项只改 CONFIG_SCHEMA 一处（G4 / §6.2）
    for (k, v) in cfg.cache_affecting() {
        s.push_str(&format!("cfg|{}={}\n", k, v));
    }
    s.push_str(&format!(
        "kernel|{}|{}|{}|{}|{}\n",
        tpls.fingerprint, i18n.fingerprint(), opts.include_drafts,
        opts.out_dir.display(), env!("CARGO_PKG_VERSION")
    ));
    if let Ok(exe) = std::env::current_exe() {
        s.push_str(&format!("bin|{}\n", mtime_stamp(&exe)));
    }
    util::sha256_hex(s.as_bytes())
}

fn plain(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect()
}

/// CLI / CI / UI 三条入口共用的唯一构建入口（A6 / §5.7）。
/// 默认扩展实现与 v0.1.0 逐字节一致；替换实现只能经由 Extensions 注册，不改主流程。
pub fn build(root: &Path, opts: BuildOptions<'_>) -> Result<Report, String> {
    build_with(root, opts, &Extensions::builtin())
}

/// 带扩展注册表的构建入口：主流程（读输入 → 计算 → 门禁 → 提交 → 报告）不变。
pub fn build_with(root: &Path, opts: BuildOptions<'_>, ext: &Extensions) -> Result<Report, String> {
    let r = ext.renderer.as_ref();
    // ---- 计算阶段：只读输入 + 纯内存产出，任何失败都不会触碰产物目录 ----
    let mut cfg = Config::load(root)?;
    cfg.set_base_url(opts.base_url)?;
    let tpls = Templates::load(root, &cfg.theme)?;
    let i18n = I18n::load(root, &cfg.language)?;
    let posts = ext.content.load(root, opts.include_drafts)?;
    let base = cfg.base().to_string();
    let bp = cfg.base_path();

    // 双语配对：slug 以 -zh/-en 结尾且两种语言同时存在时，同一篇文章的另一种语言版本。
    // 站点默认语言（blog.toml language 前缀，默认 zh-CN -> zh）的版本进入列表/归档/标签云/搜索/RSS；
    // 其它语言版本仍生成独立页面（右上角切换可达），但默认不进入列表，保证“默认中文”。
    let mut lang_groups: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for p in &posts {
        if let Some((base_slug, lang)) = split_translation_slug(&p.slug) {
            lang_groups.entry(base_slug.to_string()).or_default()
                .insert(lang.to_string(), p.slug.clone());
        }
    }
    let default_lang = cfg.language.split(|c| c == '-' || c == '_').next().unwrap_or("zh").to_ascii_lowercase();
    let mut hidden_slugs: BTreeSet<String> = BTreeSet::new();
    for group in lang_groups.values() {
        if group.len() > 1 && group.contains_key(&default_lang) {
            for (lang, slug) in group {
                if *lang != default_lang { hidden_slugs.insert(slug.clone()); }
            }
        }
    }
    let listed: Vec<&Post> = posts.iter().filter(|p| !hidden_slugs.contains(&p.slug)).collect();
    let out = opts.out_dir;
    let name = out.file_name().and_then(|s| s.to_str()).unwrap_or("dist");
    let staging = root.join(format!("{}.tmp", name));
    let backup = root.join(format!("{}.old", name));
    let cache_path = root.join(format!(".markblog-cache-{}.json", name));

    // 标签聚合与 slug 冲突检测：all_by_tag 保证被隐藏的译文页里的标签链接也有对应页面；
    // visible_by_tag 用于列表/标签云/分页（默认语言可见文章）。
    let mut all_by_tag: BTreeMap<String, Vec<&Post>> = BTreeMap::new();
    for p in &posts {
        for t in &p.meta.tags {
            all_by_tag.entry(t.clone()).or_default().push(p);
        }
    }
    let mut visible_by_tag: BTreeMap<String, Vec<&Post>> = BTreeMap::new();
    for p in &listed {
        for t in &p.meta.tags {
            visible_by_tag.entry(t.clone()).or_default().push(p);
        }
    }
    let mut tag_slugs: BTreeMap<String, String> = BTreeMap::new();
    for t in all_by_tag.keys() {
        let s = url_tag(t);
        if let Some(prev) = tag_slugs.insert(s.clone(), t.clone()) {
            return Err(format!(
                "标签 slug 冲突: {:?} 与 {:?} 都生成 '{}'（请调整标签名）",
                prev, t, s
            ));
        }
    }

    let key = input_key(root, &opts, &cfg, &tpls, &i18n);
    let year_set: BTreeSet<&str> = listed.iter().map(|p| p.meta.date.get(..4).unwrap_or("未知")).collect();
    let info = SiteInfo {
        post_count: listed.len().to_string(),
        tag_count: visible_by_tag.len().to_string(),
        year_count: year_set.len().to_string(),
        latest_year: year_set.iter().next_back().copied().unwrap_or("").to_string(),
        asset_version: key.chars().take(8).collect(),
    };
    // 增量短路：输入指纹一致 + 目标目录内容指纹一致 + 门禁通过，才允许跳过
    if opts.incremental {
        if let Some(c) = read_cache(&cache_path) {
            if c.key == key {
                if let Ok(vr) = verify::check(out, &base, false) {
                    if vr.ok() && vr.digest == c.digest {
                        return Ok(Report {
                            posts: posts.len(), tags: all_by_tag.len(), files: vr.files,
                            base_url: base.clone(), pages: (listed.len() + cfg.page_size.max(1) - 1) / cfg.page_size.max(1),
                            years: listed.iter().map(|p| p.meta.date.get(..4).unwrap_or("")).collect::<std::collections::BTreeSet<_>>().len(),
                            links: vr.links, warnings: vr.warnings, digest: vr.digest,
                            out_dir: out.display().to_string(), skipped: true,
                            theme: cfg.theme.clone(), language: cfg.language.clone(),
                        });
                    }
                }
            }
        }
    }

    // 全部产物先算成 (相对路径, 内容)
    let mut artifacts: Vec<(String, String)> = Vec::new();

    // 1) 文章页
    for p in &posts {
        let tags = tag_links(p, &bp);
        // E2 接缝：默认实现委托 markdown_to_html，替换实现只改注册处
        let rendered = rewrite_root_relative_links(&r.markdown(&p.body_md), &bp);
        let (body, toc_entries) = if cfg.toc == "on" {
            add_heading_anchors(&rendered)
        } else {
            (rendered, Vec::new())
        };
        let toc = toc_html(&toc_entries);
        let lang_switch = lang_switch_html(&p.slug, &bp, &lang_groups);
        let v = [
            ("title", p.meta.title.as_str()),
            ("date", p.meta.date.as_str()),
            ("tags", tags.as_str()),
            ("body", body.as_str()),
            ("base_path", bp.as_str()),
            ("lang_switch", lang_switch.as_str()),
            ("toc", toc.as_str()),
        ];
        let content = tfill(tpls.post(), &v, &i18n, r)?;
        let html = page(&tpls, &cfg, &i18n, r, &p.meta.title, &content, &info)?;
        artifacts.push((format!("posts/{}.html", p.slug), html));
    }

    // 2) 首页分页（只列默认语言可见文章）
    let page_size = cfg.page_size.max(1);
    let total_pages = if listed.is_empty() { 1 } else { (listed.len() + page_size - 1) / page_size };
    for i in 0..total_pages {
        let start = i * page_size;
        let end = (start + page_size).min(listed.len());
        let items: String = listed[start..end].iter().map(|p| list_item(p, &bp)).collect::<Vec<_>>().join("\n");
        let heading = if i == 0 {
            i18n.get("i18n_latest").to_string()
        } else {
            i18n.format1("i18n_page_heading", &(i + 1).to_string())
        };
        let pagination = pagination_html(i + 1, total_pages, &i18n, &bp);
        let yr = year(cfg.offset_minutes());
        let mut v = site_vars(&cfg, &yr, &bp, &info);
        v.push(("heading", heading.as_str()));
        v.push(("posts", items.as_str()));
        v.push(("pagination", pagination.as_str()));
        let title: &str = if i == 0 { i18n.get("i18n_page_title") } else { &heading };
        let content = tfill(tpls.home(), &v, &i18n, r)?;
        let html = page(&tpls, &cfg, &i18n, r, title, &content, &info)?;
        let rel = if i == 0 { "index.html".to_string() } else { format!("page/{}.html", i + 1) };
        artifacts.push((rel, html));
    }

    // 3) 标签页（tag_page_size > 0 时启用标签云按篇数排序 + 标签分页；= 0 保持旧输出）
    let tag_page_size = cfg.tag_page_size;
    let cloud: String = if tag_page_size > 0 {
        let mut entries: Vec<(&String, &Vec<&Post>)> = visible_by_tag.iter().collect();
        entries.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(b.0)));
        entries.iter()
            .map(|(t, ps)| format!(
                "<a class=\"tag tag-lg\" href=\"{}/tags/{}.html\">#{} <sup>{}</sup></a>",
                bp, url_tag(t), esc(t), ps.len()
            ))
            .collect::<Vec<_>>().join(" ")
    } else {
        visible_by_tag.iter()
            .map(|(t, ps)| format!(
                "<a class=\"tag tag-lg\" href=\"{}/tags/{}.html\">#{} <sup>{}</sup></a>",
                bp, url_tag(t), esc(t), ps.len()
            ))
            .collect::<Vec<_>>().join(" ")
    };
    let tv = [("tags", cloud.as_str())];
    let tag_page_content = tfill(tpls.tags(), &tv, &i18n, r)?;
    artifacts.push(("tags/index.html".into(),
        page(&tpls, &cfg, &i18n, r, i18n.get("i18n_label_tags"), &tag_page_content, &info)?));

    let mut tag_pagination: Vec<(String, usize)> = Vec::new();
    for (tag, all_ps) in &all_by_tag {
        let ps: &Vec<&Post> = match visible_by_tag.get(tag) {
            Some(v) if !v.is_empty() => v,
            _ => all_ps,
        };
        let slug = url_tag(tag);
        let heading = format!("#{}", tag);
        if tag_page_size == 0 {
            let items: String = ps.iter().map(|p| list_item(p, &bp)).collect::<Vec<_>>().join("\n");
            let empty = "";
            let v = [("heading", heading.as_str()), ("posts", items.as_str()), ("pagination", empty)];
            let content = tfill(tpls.index(), &v, &i18n, r)?;
            let html = page(&tpls, &cfg, &i18n, r, &heading, &content, &info)?;
            artifacts.push((format!("tags/{}.html", slug), html));
        } else {
            let total = (ps.len() + tag_page_size - 1) / tag_page_size;
            if total > 1 { tag_pagination.push((slug.clone(), total)); }
            for i in 0..total {
                let start = i * tag_page_size;
                let end = (start + tag_page_size).min(ps.len());
                let items: String = ps[start..end].iter().map(|p| list_item(p, &bp)).collect::<Vec<_>>().join("\n");
                let pagination = if total > 1 {
                    let slug_owned = slug.clone();
                    section_pagination_html(i + 1, total, &i18n, &bp, &move |n| {
                        if n == 1 { format!("/tags/{}.html", slug_owned) }
                        else { format!("/tags/{}/page/{}.html", slug_owned, n) }
                    })
                } else { String::new() };
                let v = [("heading", heading.as_str()), ("posts", items.as_str()), ("pagination", pagination.as_str())];
                let content = tfill(tpls.index(), &v, &i18n, r)?;
                let title = if i == 0 { heading.clone() } else { format!("{} · 第 {} 页", heading, i + 1) };
                let html = page(&tpls, &cfg, &i18n, r, &title, &content, &info)?;
                let rel = if i == 0 { format!("tags/{}.html", slug) } else { format!("tags/{}/page/{}.html", slug, i + 1) };
                artifacts.push((rel, html));
            }
        }
    }

    // 4) 年份归档：single 保持旧单页输出；year 生成 /archive/ 索引 + /archive/YYYY/ 每年独立页
    let by_year: BTreeMap<&str, Vec<&Post>> = {
        let mut m: BTreeMap<&str, Vec<&Post>> = BTreeMap::new();
        for p in &listed {
            let y = p.meta.date.get(..4).unwrap_or("未知");
            m.entry(y).or_default().push(p);
        }
        m
    };
    let year_count = by_year.len();
    if cfg.archive_layout == "single" {
        let (archive_html, _) = archive_content(&tpls, &listed, &i18n, r, &bp)?;
        artifacts.push(("archive/index.html".into(),
            page(&tpls, &cfg, &i18n, r, i18n.get("i18n_label_archive"), &archive_html, &info)?));
    } else {
        let index_sections: String = by_year.iter().rev().map(|(y, ps)| format!(
            "<section class=\"archive-year\"><h2><a href=\"{}/archive/{}/\">{}</a> <sup>{}</sup></h2></section>",
            bp, esc(y), esc(y), esc(&i18n.format1("i18n_articles", &ps.len().to_string()))
        )).collect::<Vec<_>>().join("\n");
        let archive_html = tfill(tpls.archive(), &[("years", index_sections.as_str())], &i18n, r)?;
        artifacts.push(("archive/index.html".into(),
            page(&tpls, &cfg, &i18n, r, i18n.get("i18n_label_archive"), &archive_html, &info)?));
        let archive_page_size = cfg.page_size.max(1);
        for (y, ps) in &by_year {
            let total = (ps.len() + archive_page_size - 1) / archive_page_size;
            for i in 0..total {
                let start = i * archive_page_size;
                let end = (start + archive_page_size).min(ps.len());
                let items: String = ps[start..end].iter().map(|p| list_item(p, &bp)).collect::<Vec<_>>().join("\n");
                let heading = format!("{} · {}", y, i18n.format1("i18n_articles", &ps.len().to_string()));
                let pagination = if total > 1 {
                    let y_owned = y.to_string();
                    section_pagination_html(i + 1, total, &i18n, &bp, &move |n| {
                        if n == 1 { format!("/archive/{}/", y_owned) }
                        else { format!("/archive/{}/page/{}.html", y_owned, n) }
                    })
                } else { String::new() };
                let v = [("heading", heading.as_str()), ("posts", items.as_str()), ("pagination", pagination.as_str())];
                let content = tfill(tpls.index(), &v, &i18n, r)?;
                let title = if i == 0 { heading.clone() } else { format!("{} · 第 {} 页", heading, i + 1) };
                let html = page(&tpls, &cfg, &i18n, r, &title, &content, &info)?;
                let rel = if i == 0 { format!("archive/{}/index.html", y) } else { format!("archive/{}/page/{}.html", y, i + 1) };
                artifacts.push((rel, html));
            }
        }
    }

    // 5) RSS 2.0（pubDate 须为 RFC 822）
    let mut rss = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<rss version=\"2.0\"><channel>\n",
    );
    rss.push_str(&format!("<title>{}</title>\n", esc(&cfg.title)));
    rss.push_str(&format!("<link>{}</link>\n", esc(&base)));
    rss.push_str(&format!("<description>{}</description>\n", esc(&cfg.description)));
    rss.push_str(&format!("<language>{}</language>\n", esc(&cfg.language)));
    for p in listed.iter().take(20) {
        let pub_date = util::rfc822_date(p.meta.date.trim())
            .ok_or_else(|| format!("文章 {} 的日期无法转成 RFC 822: {}", p.slug, p.meta.date))?;
        rss.push_str("<item>\n");
        rss.push_str(&format!("<title>{}</title>\n", esc(&p.meta.title)));
        rss.push_str(&format!("<link>{}{}</link>\n", esc(&base), p.url()));
        rss.push_str(&format!("<guid>{}{}</guid>\n", esc(&base), p.url()));
        rss.push_str(&format!("<pubDate>{}</pubDate>\n", pub_date));
        rss.push_str(&format!("<description>{}</description>\n", esc(&p.summary())));
        rss.push_str("</item>\n");
    }
    rss.push_str("</channel></rss>\n");
    artifacts.push(("rss.xml".into(), rss));

    // 6) sitemap（含分页与归档页）
    let mut sm = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n");
    let mut urls: Vec<String> = vec![format!("{}/", base), format!("{}/archive/", base)];
    for n in 2..=total_pages {
        urls.push(format!("{}{}", base, page_url(n)));
    }
    urls.extend(posts.iter().map(|p| format!("{}{}", base, p.url())));
    urls.extend(all_by_tag.keys().map(|t| format!("{}/tags/{}.html", base, url_tag(t))));
    if tag_page_size > 0 {
        for (slug, total) in &tag_pagination {
            for n in 2..=*total {
                urls.push(format!("{}/tags/{}/page/{}.html", base, slug, n));
            }
        }
    }
    if cfg.archive_layout == "year" {
        for (y, ps) in &by_year {
            urls.push(format!("{}/archive/{}/", base, y));
            let total = (ps.len() + cfg.page_size.max(1) - 1) / cfg.page_size.max(1);
            for n in 2..=total {
                urls.push(format!("{}/archive/{}/page/{}.html", base, y, n));
            }
        }
    }
    for u in urls {
        sm.push_str(&format!("<url><loc>{}</loc></url>\n", esc(&u)));
    }
    sm.push_str("</urlset>\n");
    artifacts.push(("sitemap.xml".into(), sm));

    // 7) 构建期搜索索引
    artifacts.push(("search-index.json".into(), search_index(&listed, cfg.search_excerpt_chars)));

    // 8) 404 与 robots：让产物目录拷到任意静态服务器即可用
    let nf = format!(
        "<h1 class=\"page-title\">{}</h1><p class=\"hint\">{}</p><p><a href=\"{}/\">&larr; {}</a></p>",
        esc(i18n.get("i18n_notfound_title")),
        esc(i18n.get("i18n_notfound_hint")),
        bp,
        esc(i18n.get("i18n_back_home"))
    );
    artifacts.push(("404.html".into(),
        page(&tpls, &cfg, &i18n, r, i18n.get("i18n_label_notfound"), &nf, &info)?));
    artifacts.push((
        "robots.txt".into(),
        format!("User-agent: *\nAllow: /\nSitemap: {}/sitemap.xml\n", plain(&base)),
    ));

    // ---- 提交阶段：写 staging，校验通过后才原子替换产物目录 ----
    if staging.exists() {
        fs::remove_dir_all(&staging).map_err(|e| format!("清理暂存目录失败: {}", e))?;
    }
    fs::create_dir_all(&staging).map_err(|e| format!("创建暂存目录失败: {}", e))?;
    for (rel, content) in &artifacts {
        let path = staging.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("创建 {:?} 失败: {}", parent, e))?;
        }
        fs::write(&path, content.as_bytes()).map_err(|e| format!("写入 {:?} 失败: {}", path, e))?;
    }
    // 默认静态资源先铺底，主题静态资源覆盖同名文件
    copy_dir(&root.join("static"), &staging.join("static"))?;
    let tdir = theme_dir(root, &cfg.theme);
    if tdir != root {
        copy_dir(&tdir.join("static"), &staging.join("static"))?;
    }

    // 身份写入：digest 由"除 manifest 外的全部产物"算出，manifest 自身不参与
    let digest = util::digest_dir(&staging)?;
    fs::write(
        staging.join("manifest.json"),
        format!("{{\"digest\":{},\"base_url\":{},\"theme\":{},\"language\":{}}}\n",
            util::json_str(&digest), util::json_str(&base),
            util::json_str(&cfg.theme), util::json_str(&cfg.language)),
    ).map_err(|e| format!("写入 manifest.json 失败: {}", e))?;

    // 校验是提交前的门禁：不过就报错返回，产物目录保持上次成功产物
    let vr = verify::check(&staging, &base, false)?;
    if !vr.ok() {
        return Err(format!("产物校验未通过（产物目录未改动）: {}", vr.issues.join("; ")));
    }
    commit(&backup, &staging, out)?;
    write_cache(&cache_path, &key, &vr.digest)?;

    Ok(Report {
        posts: posts.len(),
        tags: all_by_tag.len(),
        files: vr.files,
        base_url: base,
        pages: total_pages,
        years: year_count,
        links: vr.links,
        warnings: vr.warnings,
        digest: vr.digest,
        out_dir: out.display().to_string(),
        skipped: false,
        theme: cfg.theme,
        language: cfg.language,
    })
}

pub fn dist_dir(root: &Path) -> PathBuf {
    root.join("dist")
}

pub fn preview_dir(root: &Path) -> PathBuf {
    root.join("preview")
}

/// 清理全部构建产物、暂存/备份目录与增量缓存。
pub fn clean(root: &Path) -> Result<(), String> {
    let mut removed = Vec::new();
    for name in ["dist", "dist.tmp", "dist.old", "preview", "preview.tmp", "preview.old"] {
        let p = root.join(name);
        if p.exists() {
            fs::remove_dir_all(&p).map_err(|e| format!("删除 {} 失败: {}", p.display(), e))?;
            removed.push(name.to_string());
        }
    }
    for f in [".markblog-cache-dist.json", ".markblog-cache-preview.json"] {
        let p = root.join(f);
        if p.exists() {
            fs::remove_file(&p).map_err(|e| format!("删除 {} 失败: {}", p.display(), e))?;
            removed.push(f.to_string());
        }
    }
    if removed.is_empty() {
        println!("没有构建产物需要清理");
    } else {
        println!("已删除: {}", removed.join(", "));
    }
    Ok(())
}
