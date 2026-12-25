//! 发布编排（纯 CLI，A23）：注册表发现 → 目标解析 → 部署地址生效值 →
//! 严格 verify → 可选 dry-run 摘要 → 适配器执行。
//!
//! 身份链：verify 报告的 digest 就是 build-report / manifest 的 digest，发布不重算身份（A14）；
//! 部署地址取"调用方显式覆盖 > 产物 manifest 记录的 base_url > 当前生效配置"。
//! 未注册目标 = 501（系统欠账），输入错误 = 400，前置条件/verify/契约冲突 = 409，
//! 适配器失败 = 502；CLI 在 `main.rs` 映射为退出码 2/3/4/1。

use crate::config::Config;
use crate::ext::CONTRACT_VERSION;
use crate::target;
use crate::util::json_str;
use crate::verify;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

pub type PResult = Result<String, (u16, String)>;

pub struct PublishOptions<'a> {
    pub target: &'a str,
    pub base_url: Option<&'a str>,
    pub dry_run: bool,
}

fn rel_files(dir: &Path) -> Result<BTreeSet<String>, String> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeSet<String>) -> Result<(), String> {
        if !dir.exists() { return Ok(()) }
        let rd = fs::read_dir(dir).map_err(|e| format!("读取 {:?} 失败: {}", dir, e))?;
        for e in rd {
            let e = e.map_err(|e| e.to_string())?;
            let p = e.path();
            if p.is_dir() {
                walk(base, &p, out)?;
            } else if p.is_file() {
                let rel = p.strip_prefix(base).unwrap_or(&p);
                out.insert(rel.to_string_lossy().replace('\\', "/"));
            }
        }
        Ok(())
    }
    let mut out = BTreeSet::new();
    walk(dir, dir, &mut out)?;
    Ok(out)
}

fn file_bytes(path: &Path) -> Vec<u8> {
    fs::read(path).unwrap_or_default()
}

/// 相对 `publish/<target>/` 的变更摘要：added / changed / removed 与样例路径。
fn diff_summary(root: &Path, target_name: &str, candidate: &Path) -> Result<String, String> {
    let published = root.join("publish").join(target_name);
    let old = rel_files(&published)?;
    let new = rel_files(candidate)?;
    let mut added = 0usize;
    let mut changed = 0usize;
    let mut removed = 0usize;
    let mut samples: Vec<String> = Vec::new();
    for f in &new {
        if !old.contains(f) {
            added += 1;
            if samples.len() < 5 { samples.push(format!("+{}", f)); }
        } else {
            let a = file_bytes(&published.join(f));
            let b = file_bytes(&candidate.join(f));
            if a != b {
                changed += 1;
                if samples.len() < 5 { samples.push(format!("~{}", f)); }
            }
        }
    }
    for f in &old {
        if !new.contains(f) {
            removed += 1;
            if samples.len() < 5 { samples.push(format!("-{}", f)); }
        }
    }
    let sample_json: Vec<String> = samples.iter().map(|s| json_str(s)).collect();
    Ok(format!(
        "\"added\":{},\"changed\":{},\"removed\":{},\"diff_samples\":[{}]",
        added, changed, removed, sample_json.join(",")
    ))
}

/// `publish` 主流程。返回 JSON 对象（单行），错误为 (状态码, 可行动消息)。
pub fn publish(root: &Path, opts: PublishOptions<'_>) -> PResult {
    let name = opts.target;

    // 发现阶段：注册表不兼容是配置错误（409 可行动），不是"还没做"（501）
    let registry = target::load(root).map_err(|e| (409, e))?;
    let Some(spec) = registry.resolve(name) else {
        return Err((501, format!(
            "发布目标 {:?} 的适配器待落地（E7 目标注册表 {} 未注册该目标）；当前已注册: {}。501 = 系统欠账，非输入错误（A18/A21）",
            name, target::TARGETS_FILE, registry.names().join("|"))));
    };

    let dist = target::candidate_dir(root);
    // 部署地址的最终生效值：显式覆盖 > 产物身份 > 当前配置（A19 的优先级语义）
    let mut cfg = Config::load(root).map_err(|e| (500, e))?;
    let recorded = fs::read_to_string(dist.join("manifest.json")).ok()
        .and_then(|t| verify::manifest_base(&t).map(|s| s.to_string()));
    if let Some(u) = opts.base_url.or(recorded.as_deref()) {
        cfg.set_base_url(Some(u)).map_err(|e| (400, e))?;
    }
    let base = cfg.base().to_string();
    if base.contains("localhost") || base.contains("127.0.0.1") {
        return Err((409, format!(
            "发布态产物仍是本地地址 {}：请先配置线上 base_url 并重建，或用 --base-url 显式覆盖", base)));
    }

    // 部署前再校验一次（G-VERIFY 语义）；不通过绝不调用适配器，不给半份发布目录
    let vr = verify::check(&dist, &base, true).map_err(|e| (500, e))?;
    if !vr.ok() {
        return Err((409, format!("发布前 verify 未通过（{} 个问题，未调用任何适配器）: {}",
            vr.issues.len(), vr.issues.join("；"))));
    }

    let publisher = target::publisher_for(&spec.adapter)
        .ok_or_else(|| (409, format!("适配器 {:?} 未实现（发现阶段应已拦截）", spec.adapter)))?;
    if publisher.id() != spec.adapter || publisher.contract_version() != CONTRACT_VERSION {
        return Err((409, format!("发布目标 {:?} 的适配器实现与注册声明不自洽（{} / v{}）",
            name, publisher.id(), publisher.contract_version())));
    }

    let diff = diff_summary(root, name, &dist).map_err(|e| (500, e))?;
    let token_env = target::token_env(name);
    let missing_env: Vec<String> = if spec.adapter == "command"
        && std::env::var(&token_env).map(|v| v.is_empty()).unwrap_or(true)
    {
        vec![token_env.clone()]
    } else { Vec::new() };
    let preflight = format!(
        "\"preflight\":{{\"required_env\":[{}],\"missing_env\":[{}],\"ready\":{}}}",
        if spec.adapter == "command" { json_str(&token_env) } else { String::new() },
        missing_env.iter().map(|s| json_str(s)).collect::<Vec<_>>().join(","),
        missing_env.is_empty()
    );

    if opts.dry_run {
        return Ok(format!(
            "{{\"dry_run\":true,\"target\":{},\"adapter\":{},\"contract_version\":{},\"base_url\":{},\"digest\":{},\"files\":{},\"links\":{},{},{}}}",
            json_str(name), json_str(publisher.id()), json_str(publisher.contract_version()),
            json_str(&base), json_str(&vr.digest), vr.files, vr.links, diff, preflight
        ));
    }

    let extra = publisher.deploy(&spec, &target::PublishContext {
        root, dir: &dist, base_url: &base, digest: &vr.digest,
        files: vr.files, links: vr.links,
    }).map_err(|e| (502, e))?;

    let mut parts = vec![
        "\"dry_run\":false".to_string(),
        format!("\"target\":{}", json_str(name)),
        format!("\"adapter\":{}", json_str(publisher.id())),
        format!("\"contract_version\":{}", json_str(publisher.contract_version())),
        format!("\"base_url\":{}", json_str(&base)),
        format!("\"digest\":{}", json_str(&vr.digest)),
        format!("\"files\":{}", vr.files),
        format!("\"links\":{}", vr.links),
        diff,
        preflight,
    ];
    for (k, v) in &extra {
        parts.push(format!("{}:{}", json_str(k), json_str(v)));
    }
    Ok(format!("{{{}}}", parts.join(",")))
}

/// 供 `doctor` 展示的目标信息（只回显目标名/适配器/所需环境变量名，绝不回显值）。
pub struct TargetInfo {
    pub name: String,
    pub adapter: String,
    pub required_env: Vec<String>,
    pub ready: bool,
}

pub fn targets_info(root: &Path) -> Result<Vec<TargetInfo>, String> {
    let registry = target::load(root)?;
    let mut out = Vec::new();
    for name in registry.names() {
        let Some(spec) = registry.resolve(&name) else { continue };
        let mut required_env = Vec::new();
        if spec.adapter == "command" {
            required_env.push(target::token_env(&name));
        }
        let ready = required_env.iter().all(|k| std::env::var(k).map(|v| !v.is_empty()).unwrap_or(false));
        out.push(TargetInfo { name, adapter: spec.adapter, required_env, ready });
    }
    Ok(out)
}
