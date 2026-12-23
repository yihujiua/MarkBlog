//! 发布目标适配（E7 的第一实现，§5.3）：对"即将上传的目录"跑严格 verify 后，
//! 经本地目录复制适配器原子落到 `publish/<target>/`。
//!
//! 身份链：verify 报告的 digest 就是 build-report / manifest 的 digest，发布不重算身份（A14）；
//! 部署地址取"调用方显式覆盖 > 产物 manifest 记录的 base_url > 当前生效配置"，
//! 与 A19 锁住的优先级同构。未注册目标返回结构化 501（待落地），与 400 输入错误分开（A18）。

use crate::build;
use crate::config::{self, Config};
use crate::util::json_str;
use crate::verify;
use std::fs;
use std::path::Path;

pub type PResult = Result<String, (u16, String)>;

/// 当前已注册的目标适配器：本地目录复制。远程目标属 M3 的 E7 契约，仍是结构化 501。
pub const LOCAL_TARGETS: &[&str] = &["dist", "local"];

fn pairs(body: &str) -> Result<Vec<(String, String)>, (u16, String)> {
    if body.trim().is_empty() { return Ok(Vec::new()) }
    config::parse_override_json(body)
        .map_err(|e| (400, format!("发布请求体格式非法（扁平字符串 JSON 对象）: {}", e)))
}

/// POST /api/publish：verify 门禁通过才调用适配器；返回发布结果与产物身份。
pub fn publish(root: &Path, body: &str) -> PResult {
    let p = pairs(body)?;
    for (k, _) in &p {
        if !matches!(k.as_str(), "target" | "base_url") {
            return Err((400, format!("发布字段不在白名单内: {}（可用 target, base_url）", k)));
        }
    }
    let get = |k: &str| p.iter().find(|(x, _)| x == k).map(|(_, v)| v.clone());
    let target = get("target").unwrap_or_else(|| "dist".into());
    if !LOCAL_TARGETS.contains(&target.as_str()) {
        return Err((501, format!(
            "发布目标 {:?} 的适配器待落地（E7 远程目标属 M3）；当前仅注册 local-copy: {}",
            target, LOCAL_TARGETS.join("|"))));
    }

    let dist = build::dist_dir(root);
    // 部署地址的最终生效值：显式覆盖 > 产物身份 > 当前配置（A19 的优先级语义）
    let mut cfg = Config::load(root).map_err(|e| (500, e))?;
    let recorded = fs::read_to_string(dist.join("manifest.json")).ok()
        .and_then(|t| verify::manifest_base(&t).map(|s| s.to_string()));
    if let Some(u) = get("base_url").or(recorded) {
        cfg.set_base_url(Some(&u)).map_err(|e| (400, e))?;
    }
    let base = cfg.base().to_string();
    if base.contains("localhost") || base.contains("127.0.0.1") {
        return Err((409, format!(
            "发布态产物仍是本地地址 {}：请先配置线上 base_url 并重建，或用 base_url 参数显式覆盖", base)));
    }

    // 部署前再校验一次（G-VERIFY 语义）；不通过绝不复制，不给半份发布目录
    let vr = verify::check(&dist, &base, true).map_err(|e| (500, e))?;
    if !vr.ok() {
        return Err((409, format!("发布前 verify 未通过（{} 个问题，未复制任何文件）: {}",
            vr.issues.len(), vr.issues.join("；"))));
    }

    let parent = root.join("publish");
    fs::create_dir_all(&parent).map_err(|e| (500, format!("创建发布目录失败: {}", e)))?;
    let out = parent.join(&target);
    let staging = parent.join(format!(".{}.tmp", target));
    let backup = parent.join(format!(".{}.old", target));
    if staging.exists() {
        fs::remove_dir_all(&staging).map_err(|e| (500, format!("清理发布暂存失败: {}", e)))?;
    }
    build::copy_dir(&dist, &staging).map_err(|e| (500, format!("复制候选产物失败: {}", e)))?;
    build::commit(&backup, &staging, &out)
        .map_err(|e| (500, format!("提交发布目录失败: {}", e)))?;

    Ok(format!(
        "{{\"target\":{},\"adapter\":{},\"dir\":{},\"base_url\":{},\"digest\":{},\"files\":{},\"links\":{}}}",
        json_str(&target), json_str("local-copy"), json_str(&out.display().to_string()),
        json_str(&base), json_str(&vr.digest), vr.files, vr.links
    ))
}
