+++
title = "草稿：项目治理、8 道门禁与后续路线"
date = "2026-12-25"
description = "这是一篇 draft：演示草稿只在 serve 预览中出现，同时记录项目的门禁体系与后续路线。"
tags = ["markblog", "治理", "路线图"]
draft = true
+++

# 草稿：项目治理、8 道门禁与后续路线

你正在看到一篇草稿：`draft = true` 的文章会被 `markblog build` 跳过，但 `markblog serve` 预览时会显示。把 frontmatter 的 `draft` 改成 `false` 再重新构建，它就会正式发布。

## 8 道 CI 门禁

`scripts/ci.sh` 与 `.github/workflows/ci.yml` 等价，包含：

| 门禁 | 检查内容 |
| --- | --- |
| `G-TEST` | `cargo test`：单元测试 + CLI 集成测试 |
| `G-BUILD` | 构建部署候选到 `dist/`，产出 `build-report.json` |
| `G-VERIFY` | 对即将上传的目录跑严格 `verify` |
| `G-IDENTITY` | `build` 与 `verify` 的 digest 必须一致 |
| `G-CLI-SURFACE` | 纯 CLI 表面：无控制面残留、`help` 覆盖全部命令、无 node/CDN |
| `G-CI-IDENTITY` | 三处 digest 一致、manifest 的 `base_url` 对齐 |
| `G-DOCS` | 必需用户文档齐备、README 命令面完整、无过期声明、相对链接有效 |
| `G-META` | 元门禁：入口标记 ↔ 注册表 ↔ 回归测试 ↔ 文档锚点四方一致 |

新增或重命名门禁时，必须按 A16 同步：`scripts/ci.sh` 与 `.github/workflows/ci.yml` 两个入口都打 `# GATE: <id>`、登记到 `scripts/gates.json`、测试名真实存在、`docs/PROJECT_PLAN.md` 留有文档锚点。

## 测试与基线

- `cargo test`：34 个测试（15 个单元测试 + 19 个 CLI 集成测试，真实二进制在临时沙盒里跑）；
- Emacs ERT：8 个测试（`emacs -Q`，零外部包）；
- v0.1.0 产物 digest 兼容基线：`d06d4ef2…`，由 `tests/fixtures/v010-site` 固定夹具锁定，与真实博客文章解耦；
- 发布门禁 `bash scripts/release.sh --tag`：要求工作区干净、`Cargo.toml` 版本与 `CHANGELOG.md` 同名小节一致、tag 未占用、CI 全绿，然后创建附注 tag（不 push、不部署）。

## 后续路线

已交付：纯 CLI 收口、Docker 零安装、Emacs 集成、资源管理、发布配方与 GitHub Pages 自动部署（v0.7.0）。

后续 P2 只剩扩展体系相关项，且都由真实需求触发，不按清单铺开：

- E3 主题包 schema（主题声明可配置项）
- E4 i18n 包契约
- E5 内容质量校验器（摘要长度、标签数、外链等）
- E6 本地构建钩子（白名单命令、退出码传播）
- E8 UI 面板（除非重新评估 A23 纯 CLI 边界，否则保持搁置）

想了解整体架构可以先看 [markblog 如何工作](/posts/how-markblog-works.html)，想了解发布链路可以看 [构建、校验与发布](/posts/build-verify-publish.html)。
