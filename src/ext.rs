//! 扩展接缝 E1（内容源）与 E2（渲染器），见计划书 §3.1 / §6.2。
//!
//! 这是「接缝抽象」而不是「插件系统」：默认实现必须与 `v0.1.0` 逐字节一致，
//! 由 digest 兼容断言（tests/cli.rs::v010_digest_is_preserved）守住这条线。
//! 新增一类扩展只允许在接缝处注册实现，不得改动 build.rs 的主流程。

use crate::post::{load_posts, markdown_to_html, Post};
use crate::template::fill;
use std::collections::HashMap;
use std::path::Path;

/// 扩展契约版本（A10）：破坏性变更递增次版本，注册时按此校验。
pub const CONTRACT_VERSION: &str = "1";

pub trait ContentSource {
    fn id(&self) -> &str;
    fn contract_version(&self) -> &str {
        CONTRACT_VERSION
    }
    fn load(&self, root: &Path, include_drafts: bool) -> Result<Vec<Post>, String>;
}

/// E1 默认实现：posts/ 目录扫描，行为等同于 v0.1.0 的 load_posts。
pub struct DirContentSource;

impl ContentSource for DirContentSource {
    fn id(&self) -> &str {
        "posts-dir"
    }
    fn load(&self, root: &Path, include_drafts: bool) -> Result<Vec<Post>, String> {
        load_posts(root, include_drafts)
    }
}

pub trait Renderer {
    fn id(&self) -> &str;
    fn contract_version(&self) -> &str {
        CONTRACT_VERSION
    }
    fn markdown(&self, md: &str) -> String;
    fn fill(&self, tpl: &str, vars: &HashMap<&str, &str>) -> Result<String, String>;
}

/// E2 默认实现：pulldown-cmark + 严格插值，行为等同于 v0.1.0。
pub struct DefaultRenderer;

impl Renderer for DefaultRenderer {
    fn id(&self) -> &str {
        "pulldown-cmark+strict-fill"
    }
    fn markdown(&self, md: &str) -> String {
        markdown_to_html(md)
    }
    fn fill(&self, tpl: &str, vars: &HashMap<&str, &str>) -> Result<String, String> {
        fill(tpl, vars)
    }
}

/// 已注册的扩展实现集合。控制面后端启动时构建一次，构建内核只读它。
pub struct Extensions {
    pub content: Box<dyn ContentSource>,
    pub renderer: Box<dyn Renderer>,
}

impl Extensions {
    pub fn builtin() -> Self {
        Self {
            content: Box::new(DirContentSource),
            renderer: Box::new(DefaultRenderer),
        }
    }

    /// 供 GET /api/extensions 展示：ID / 版本 / 健康状态。
    pub fn registry(&self) -> Vec<(&str, &str, &str)> {
        vec![
            ("E1", self.content.id(), self.content.contract_version()),
            ("E2", self.renderer.id(), self.renderer.contract_version()),
        ]
    }
}
