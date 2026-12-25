//! 静态资源/图片管理（纯 CLI，A23）：上传到 `static/uploads/`，构建时随 static/ 进入产物。
//! 目录/扩展名白名单 + 大小上限 + 原子写；拒绝路径穿越与 svg。

use crate::config::Config;
use crate::util::{self, json_str};
use std::fs;
use std::path::{Component, Path, PathBuf};

pub const ASSETS_DIR: &str = "static/uploads";
pub const MAX_BYTES: u64 = 5 * 1024 * 1024;
pub const ALLOWED_EXT: &[&str] = &["png", "jpg", "jpeg", "webp", "gif"];

pub struct AddedAsset {
    pub id: String,
    pub file: String,
    pub size: u64,
    pub markdown: String,
}

impl AddedAsset {
    pub fn to_json(&self) -> String {
        format!(
            "{{\"id\":{},\"file\":{},\"size\":{},\"markdown\":{}}}",
            json_str(&self.id), json_str(&self.file), self.size, json_str(&self.markdown)
        )
    }
}

fn uploads_dir(root: &Path) -> PathBuf {
    root.join(ASSETS_DIR)
}

fn valid_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id.contains('\0') || id.contains('/') || id.contains('\\') {
        return Err(format!("资源 id 非法: {:?}（只允许 static/uploads/ 下的单层文件名）", id));
    }
    let mut comps = Path::new(id).components();
    match (comps.next(), comps.next()) {
        (Some(Component::Normal(_)), None) => {}
        _ => return Err(format!("资源 id 非法: {:?}", id)),
    }
    let ext = Path::new(id).extension().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
    if !ALLOWED_EXT.contains(&ext.as_str()) {
        return Err(format!("资源扩展名不允许: {:?}（允许 {}）", id, ALLOWED_EXT.join("/")));
    }
    Ok(())
}

fn short_slug(s: &str) -> String {
    let slug = util::ascii_slug(s);
    let mut out: String = slug.chars().take(64).collect();
    out = out.trim_matches('-').to_string();
    if out.is_empty() { "image".into() } else { out }
}

/// `assets add <file>`：校验扩展名/大小后原子复制到 `static/uploads/`，返回 id 与 Markdown 引用。
pub fn add(root: &Path, src: &Path) -> Result<AddedAsset, String> {
    if !src.is_file() {
        return Err(format!("文件不存在: {}", src.display()));
    }
    let ext = src.extension().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
    if !ALLOWED_EXT.contains(&ext.as_str()) {
        return Err(format!(
            "不支持的资源类型 {:?}（允许 {}，不允许 svg）",
            ext, ALLOWED_EXT.join("/")
        ));
    }
    let meta = fs::metadata(src).map_err(|e| format!("读取文件信息失败 {:?}: {}", src, e))?;
    if meta.len() > MAX_BYTES {
        return Err(format!(
            "资源过大: {} 字节（上限 {} 字节 / 5MB）: {}",
            meta.len(), MAX_BYTES, src.display()
        ));
    }
    let bytes = fs::read(src).map_err(|e| format!("读取资源失败 {:?}: {}", src, e))?;
    let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("image");
    let base = short_slug(stem);
    let dir = uploads_dir(root);
    fs::create_dir_all(&dir).map_err(|e| format!("创建 {} 失败: {}", ASSETS_DIR, e))?;

    let mut name = format!("{}.{}", base, ext);
    let mut dst = dir.join(&name);
    if dst.exists() {
        let same = fs::read(&dst).map(|b| b == bytes).unwrap_or(false);
        if !same {
            let hash = util::sha256_hex(&bytes);
            name = format!("{}-{}.{}", base, &hash[..8], ext);
            dst = dir.join(&name);
            if dst.exists() && fs::read(&dst).map(|b| b != bytes).unwrap_or(true) {
                return Err(format!("资源已存在且内容不同: {}", dst.display()));
            }
        }
    }
    if !dst.exists() {
        let tmp = dir.join(format!(".{}.tmp", name));
        fs::write(&tmp, &bytes).map_err(|e| format!("写资源暂存失败: {}", e))?;
        if let Err(e) = fs::rename(&tmp, &dst) {
            let _ = fs::remove_file(&tmp);
            return Err(format!("提交资源失败: {}", e));
        }
    }

    let cfg = Config::load(root)?;
    let bp = cfg.base_path();
    let markdown = format!("![{}]({}/static/uploads/{})", stem, bp, name);
    let id = name;
    let file = format!("{}/{}", ASSETS_DIR, id);
    Ok(AddedAsset { id, file, size: bytes.len() as u64, markdown })
}

pub fn list_json(root: &Path) -> Result<String, String> {
    let dir = uploads_dir(root);
    let mut items = Vec::new();
    if dir.is_dir() {
        let mut entries: Vec<_> = fs::read_dir(&dir).map_err(|e| format!("读取 {} 失败: {}", ASSETS_DIR, e))?
            .flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
        entries.sort();
        for p in entries {
            let id = p.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string();
            if id.starts_with('.') { continue; }
            let size = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            items.push(format!(
                "{{\"id\":{},\"file\":{},\"size\":{}}}",
                json_str(&id), json_str(&format!("{}/{}", ASSETS_DIR, id)), size
            ));
        }
    }
    Ok(format!("{{\"assets\":[{}]}}", items.join(",")))
}

pub fn list_human(root: &Path) -> Result<String, String> {
    let dir = uploads_dir(root);
    let mut rows: Vec<(String, u64)> = Vec::new();
    if dir.is_dir() {
        let mut entries: Vec<_> = fs::read_dir(&dir).map_err(|e| format!("读取 {} 失败: {}", ASSETS_DIR, e))?
            .flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
        entries.sort();
        for p in entries {
            let id = p.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string();
            if id.starts_with('.') { continue; }
            rows.push((id, fs::metadata(&p).map(|m| m.len()).unwrap_or(0)));
        }
    }
    if rows.is_empty() {
        return Ok(format!("（没有资源；用 markblog assets add <image> 添加）\n"));
    }
    let mut out = format!("{:<40} {:>10}  {}\n", "ID", "BYTES", "FILE");
    for (id, size) in rows {
        out.push_str(&format!("{:<40} {:>10}  {}/{}\n", id, size, ASSETS_DIR, id));
    }
    Ok(out)
}

/// `assets rm <id> --yes`：只删除 `static/uploads/` 下的白名单资源，先移出再删除。
pub fn remove(root: &Path, id: &str) -> Result<(), String> {
    valid_id(id)?;
    let dir = uploads_dir(root);
    let base = fs::canonicalize(&dir).map_err(|e| format!("资源目录不存在 {}: {}", ASSETS_DIR, e))?;
    let target = dir.join(id);
    let canon = fs::canonicalize(&target)
        .map_err(|_| format!("资源不存在: {}", id))?;
    if !canon.starts_with(&base) || !canon.is_file() {
        return Err(format!("资源路径越界或不存在: {}", id));
    }
    let bak = dir.join(format!(".{}.old", id));
    let _ = fs::remove_file(&bak);
    fs::rename(&canon, &bak).map_err(|e| format!("移出资源失败: {}", e))?;
    fs::remove_file(&bak).map_err(|e| format!("删除资源失败: {}", e))?;
    Ok(())
}
