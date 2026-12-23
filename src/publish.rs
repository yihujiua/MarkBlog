//! 发布目标适配（E7，§5.3）：对"即将上传的目录"跑严格 verify 后，
//! 按 A21 的注册表分派 `Publisher` 接缝：local-copy 原子落到 `publish/<target>/`，
//! command 适配器把产物目录交给运维配置的单一 CLI（远程目标）。
//!
//! 身份链：verify 报告的 digest 就是 build-report / manifest 的 digest，发布不重算身份（A14）；
//! 部署地址取"调用方显式覆盖 > 产物 manifest 记录的 base_url > 当前生效配置"，
//! 与 A19 锁住的优先级同构。未注册目标返回结构化 501（待落地），与 400 输入错误分开（A18）。

use crate::config::{self, Config};
use crate::ext::CONTRACT_VERSION;
use crate::target;
use crate::util::json_str;
use crate::verify;
use std::fs;
use std::path::Path;

pub type PResult = Result<String, (u16, String)>;

fn pairs(body: &str) -> Result<Vec<(String, String)>, (u16, String)> {
    if body.trim().is_empty() { return Ok(Vec::new()) }
    config::parse_override_json(body)
        .map_err(|e| (400, format!("发布请求体格式非法（扁平字符串 JSON 对象）: {}", e)))
}

/// POST /api/publish：注册表发现 → 目标解析 → 地址生效值 → verify 门禁 → 适配器执行。
/// 顺序即契约：任何适配器调用都发生在 verify 通过之后（A6/A14/A21）。
pub fn publish(root: &Path, body: &str) -> PResult {
    let p = pairs(body)?;
    for (k, _) in &p {
        if !matches!(k.as_str(), "target" | "base_url") {
            return Err((400, format!("发布字段不在白名单内: {}（可用 target, base_url）", k)));
        }
    }
    let get = |k: &str| p.iter().find(|(x, _)| x == k).map(|(_, v)| v.clone());
    let name = get("target").unwrap_or_else(|| "dist".into());

    // 发现阶段：注册表不兼容是配置错误（409 可行动），不是"还没做"（501）
    let registry = target::load(root).map_err(|e| (409, e))?;
    let Some(spec) = registry.resolve(&name) else {
        return Err((501, format!(
            "发布目标 {:?} 的适配器待落地（E7 目标注册表 {} 未注册该目标）；当前已注册: {}。501 = 系统欠账，非输入错误（A18/A21）",
            name, target::TARGETS_FILE, registry.names().join("|"))));
    };

    let dist = target::candidate_dir(root);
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

    // 部署前再校验一次（G-VERIFY 语义）；不通过绝不调用适配器，不给半份发布目录
    let vr = verify::check(&dist, &base, true).map_err(|e| (500, e))?;
    if !vr.ok() {
        return Err((409, format!("发布前 verify 未通过（{} 个问题，未调用任何适配器）: {}",
            vr.issues.len(), vr.issues.join("；"))));
    }

    let publisher = target::publisher_for(&spec.adapter)
        .ok_or_else(|| (409, format!("适配器 {:?} 未实现（发现阶段应已拦截）", spec.adapter)))?;
    // 展示值取实现自报：注册表声明、接缝 id 与契约版本必须自洽，否则不给半份发布。
    if publisher.id() != spec.adapter || publisher.contract_version() != CONTRACT_VERSION {
        return Err((409, format!("发布目标 {:?} 的适配器实现与注册声明不自洽（{} / v{}）",
            name, publisher.id(), publisher.contract_version())));
    }
    let extra = publisher.deploy(&spec, &target::PublishContext {
        root, dir: &dist, base_url: &base, digest: &vr.digest,
        files: vr.files, links: vr.links,
    }).map_err(|e| (502, e))?;

    let mut parts = vec![
        format!("\"target\":{}", json_str(&name)),
        format!("\"adapter\":{}", json_str(publisher.id())),
        format!("\"contract_version\":{}", json_str(publisher.contract_version())),
        format!("\"base_url\":{}", json_str(&base)),
        format!("\"digest\":{}", json_str(&vr.digest)),
        format!("\"files\":{}", vr.files),
        format!("\"links\":{}", vr.links),
    ];
    for (k, v) in &extra {
        parts.push(format!("{}:{}", json_str(k), json_str(v)));
    }
    Ok(format!("{{{}}}", parts.join(",")))
}
