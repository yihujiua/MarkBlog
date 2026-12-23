//! E7 发布目标接缝与注册表（§3.1 / §5.3 / A21）。
//!
//! 契约四段（§3.2）：`注册` = `publish-targets.toml` 声明目标与适配器；
//! `发现` = 启动时按 `CONTRACT_VERSION` 校验版本兼容、适配器白名单、占位符与目标名；
//! `执行` = 严格 verify 之后才调用 `Publisher::deploy`，带超时；
//! `失败隔离` = 适配器失败只影响本次发布，不重算身份、不改 `dist/`（A6/A14）。
//!
//! 硬边界：不引入 HTTP 客户端、async runtime 或插件运行时。远程上传委托给运维在本机
//! 配置的**单一 CLI 适配器**（§3.1 E7 的"部分开放"形态）；凭据只从环境变量注入，
//! 不进 UI 表单、不进注册表、不进响应与日志（A13 / §5.6 / A21）。

use crate::build;
use crate::ext::CONTRACT_VERSION;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

pub const TARGETS_FILE: &str = "publish-targets.toml";
/// 内置目标恒注册为 local-copy；注册表不得覆盖（避免同一名字两套规则）。
pub const LOCAL_TARGETS: &[&str] = &["dist", "local"];
pub const ADAPTERS: &[&str] = &["local-copy", "command"];
pub const PLACEHOLDERS: &[&str] = &[
    "{dir}", "{base_url}", "{digest}", "{files}", "{links}", "{target}",
];
pub const PUBLISH_TIMEOUT_SECS: u64 = 120;

#[derive(Deserialize, Default)]
struct Root {
    #[serde(default)]
    contract_version: Option<String>,
    #[serde(default)]
    targets: BTreeMap<String, RawTarget>,
}

#[derive(Deserialize, Default)]
struct RawTarget {
    #[serde(default)]
    adapter: String,
    #[serde(default)]
    command: Option<String>,
    #[serde(default)]
    args: Option<Vec<String>>,
}

#[derive(Clone)]
pub struct TargetSpec {
    pub name: String,
    pub adapter: String,
    pub command: String,
    pub args: Vec<String>,
}

pub struct Registry {
    pub targets: Vec<TargetSpec>,
}

impl Registry {
    /// 目标解析：内置优先，其次注册表。找不到 = 未注册适配器（501 待落地）。
    pub fn resolve(&self, name: &str) -> Option<TargetSpec> {
        if LOCAL_TARGETS.contains(&name) {
            return Some(TargetSpec {
                name: name.into(), adapter: "local-copy".into(),
                command: String::new(), args: Vec::new(),
            });
        }
        self.targets.iter().find(|t| t.name == name).cloned()
    }

    pub fn names(&self) -> Vec<String> {
        let mut v: Vec<String> = LOCAL_TARGETS.iter().map(|s| s.to_string()).collect();
        v.extend(self.targets.iter().map(|t| t.name.clone()));
        v
    }

    /// 供 `/api/extensions` 展示：只给目标名与适配器，不回显 command/args（A13 / A21）。
    pub fn public_json(&self) -> String {
        let items: Vec<String> = self.names().iter().map(|n| {
            let adapter = self.resolve(n).map(|s| s.adapter).unwrap_or_default();
            format!("{{\"name\":{},\"adapter\":{},\"contract_version\":{},\"healthy\":true}}",
                crate::util::json_str(n), crate::util::json_str(&adapter),
                crate::util::json_str(CONTRACT_VERSION))
        }).collect();
        format!("[{}]", items.join(","))
    }
}

fn valid_name(n: &str) -> bool {
    !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn check_placeholders(arg: &str) -> Result<(), String> {
    let mut rest = arg;
    while let Some(i) = rest.find('{') {
        let tail = &rest[i..];
        let Some(j) = tail.find('}') else {
            return Err(format!("参数 {:?} 含未闭合的占位符", arg));
        };
        let token = &tail[..=j];
        if !PLACEHOLDERS.contains(&token) {
            return Err(format!("参数 {:?} 含未登记占位符 {}（可用 {}）",
                arg, token, PLACEHOLDERS.join(" ")));
        }
        rest = &tail[j + 1..];
    }
    Ok(())
}

/// 发现阶段：读取注册表并校验契约版本、目标名、适配器与占位符。
/// 文件不存在 = 只有内置目标；任何不兼容都返回可行动错误（409），不伪装成 501。
pub fn load(root: &Path) -> Result<Registry, String> {
    let path = root.join(TARGETS_FILE);
    if !path.is_file() {
        return Ok(Registry { targets: Vec::new() });
    }
    let text = fs::read_to_string(&path)
        .map_err(|e| format!("发布目标注册表 {} 读取失败: {}", TARGETS_FILE, e))?;
    let raw: Root = toml::from_str(&text)
        .map_err(|e| format!("发布目标注册表 {} 解析失败: {}", TARGETS_FILE, e))?;
    let declared = raw.contract_version.unwrap_or_else(|| CONTRACT_VERSION.into());
    if declared != CONTRACT_VERSION {
        return Err(format!("发布目标注册表契约版本不兼容：声明 {}，当前实现 {}（{}）",
            declared, CONTRACT_VERSION, TARGETS_FILE));
    }
    let mut targets = Vec::new();
    for (name, t) in raw.targets {
        if !valid_name(&name) {
            return Err(format!("发布目标名 {:?} 非法：只允许字母/数字/-/_", name));
        }
        if LOCAL_TARGETS.contains(&name.as_str()) {
            return Err(format!("发布目标 {:?} 是内置 local-copy 目标，注册表不得覆盖", name));
        }
        if !ADAPTERS.contains(&t.adapter.as_str()) {
            return Err(format!("发布目标 {:?} 的适配器 {:?} 未注册（可用 {}）",
                name, t.adapter, ADAPTERS.join("|")));
        }
        let command = t.command.unwrap_or_default();
        if t.adapter == "command" && command.trim().is_empty() {
            return Err(format!("发布目标 {:?} 的 command 适配器必须声明 command", name));
        }
        let args = t.args.unwrap_or_default();
        for a in &args {
            check_placeholders(a).map_err(|e| format!("发布目标 {:?}: {}", name, e))?;
        }
        targets.push(TargetSpec { name, adapter: t.adapter, command, args });
    }
    Ok(Registry { targets })
}

/// 执行阶段上下文：全部来自已通过 verify 的候选产物，适配器不得自行重算身份（A14）。
pub struct PublishContext<'a> {
    pub root: &'a Path,
    pub dir: &'a Path,
    pub base_url: &'a str,
    pub digest: &'a str,
    pub files: usize,
    pub links: usize,
}

pub trait Publisher {
    fn id(&self) -> &'static str;
    fn contract_version(&self) -> &str {
        CONTRACT_VERSION
    }
    /// 返回附加入响应 data 的字段（原始值，由调用方统一 JSON 编码）。
    fn deploy(&self, spec: &TargetSpec, ctx: &PublishContext<'_>) -> Result<Vec<(String, String)>, String>;
}

pub struct LocalCopy;

impl Publisher for LocalCopy {
    fn id(&self) -> &'static str { "local-copy" }

    fn deploy(&self, spec: &TargetSpec, ctx: &PublishContext<'_>) -> Result<Vec<(String, String)>, String> {
        let parent = ctx.root.join("publish");
        fs::create_dir_all(&parent).map_err(|e| format!("创建发布目录失败: {}", e))?;
        let out = parent.join(&spec.name);
        let staging = parent.join(format!(".{}.tmp", spec.name));
        let backup = parent.join(format!(".{}.old", spec.name));
        if staging.exists() {
            fs::remove_dir_all(&staging).map_err(|e| format!("清理发布暂存失败: {}", e))?;
        }
        build::copy_dir(ctx.dir, &staging).map_err(|e| format!("复制候选产物失败: {}", e))?;
        build::commit(&backup, &staging, &out).map_err(|e| format!("提交发布目录失败: {}", e))?;
        Ok(vec![("dir".into(), out.display().to_string())])
    }
}

pub struct CommandPublisher;

/// 凭据环境变量名：目标名大写、'-' → '_'。值只在此注入子进程，绝不写进任何持久化层。
pub fn token_env(target: &str) -> String {
    format!("MARKBLOG_PUBLISH_{}_TOKEN", target.to_uppercase().replace('-', "_"))
}

pub fn redact(text: &str, secret: &str) -> String {
    if secret.is_empty() { return text.to_string() }
    text.replace(secret, "***")
}

fn expand(arg: &str, spec: &TargetSpec, ctx: &PublishContext<'_>) -> String {
    arg.replace("{dir}", &ctx.dir.display().to_string())
        .replace("{base_url}", ctx.base_url)
        .replace("{digest}", ctx.digest)
        .replace("{files}", &ctx.files.to_string())
        .replace("{links}", &ctx.links.to_string())
        .replace("{target}", &spec.name)
}

impl Publisher for CommandPublisher {
    fn id(&self) -> &'static str { "command" }

    fn deploy(&self, spec: &TargetSpec, ctx: &PublishContext<'_>) -> Result<Vec<(String, String)>, String> {
        let mut cmd = Command::new(&spec.command);
        for a in &spec.args {
            cmd.arg(expand(a, spec, ctx));
        }
        let env_key = token_env(&spec.name);
        let secret = std::env::var(&env_key).unwrap_or_default();
        if !secret.is_empty() {
            cmd.env(&env_key, &secret);
        }
        cmd.current_dir(ctx.root).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = cmd.spawn().map_err(|e| format!(
            "远程适配器 {:?} 启动失败（{}）: {}", spec.command, env_key, e))?;

        // 契约四段之"执行带超时"：不让外部命令无限期挂住控制面请求。
        let start = Instant::now();
        let limit = Duration::from_secs(PUBLISH_TIMEOUT_SECS);
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) => {
                    if start.elapsed() > limit {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err(format!("远程适配器 {:?} 超过 {}s 超时，已终止（未改动产物）",
                            spec.command, PUBLISH_TIMEOUT_SECS));
                    }
                    thread::sleep(Duration::from_millis(50));
                }
                Err(e) => return Err(format!("远程适配器 {:?} 状态查询失败: {}", spec.command, e)),
            }
        }
        let out = child.wait_with_output().map_err(|e| format!(
            "远程适配器 {:?} 输出读取失败: {}", spec.command, e))?;
        if !out.status.success() {
            let stderr = redact(&String::from_utf8_lossy(&out.stderr), &secret);
            let brief: String = stderr.chars().take(300).collect();
            return Err(format!("远程适配器 {:?} 退出码 {:?}（{}）: {}",
                spec.command, out.status.code(), env_key, brief));
        }
        Ok(vec![("exec".into(), spec.command.clone())])
    }
}

pub fn publisher_for(adapter: &str) -> Option<Box<dyn Publisher>> {
    match adapter {
        "local-copy" => Some(Box::new(LocalCopy)),
        "command" => Some(Box::new(CommandPublisher)),
        _ => None,
    }
}

/// 供门禁与文档核对的单一事实：临时上传目录的绝对路径由 {dir} 给出。
pub fn candidate_dir(root: &Path) -> PathBuf {
    build::dist_dir(root)
}
