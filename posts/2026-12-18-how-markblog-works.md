+++
title = "markblog 如何工作：纯 CLI 静态博客的三层架构"
date = "2026-12-18"
description = "从 Markdown 到纯静态字节：内容层、构建内核、产物面，以及一条可验证的 digest 身份链。"
tags = ["markblog", "架构", "rust"]
draft = false
+++

# markblog 如何工作

markblog 是一个用 Rust 写的纯命令行静态博客引擎。它不依赖数据库、不启动后台服务、不维护会话，只做一件事：**把纯文本内容确定性地转换成可托管的静态产物**。

宿主机唯一的前置依赖是 Docker Engine + Compose v2（也可以用编译好的 `markblog` 二进制）；Rust、Python 等工具链只在容器里出现。

## 三层，一条单向数据流

| 层 | 组成 | 职责 | 是否有状态 |
| --- | --- | --- | --- |
| 内容层 | `posts/*.md`、`blog.toml`、`templates/`、`static/`、`themes/`、`i18n/` | 纯文本事实来源，可 diff、可 grep、可 git 管理 | 否 |
| 构建内核 | `build` / `verify` / `post` / `template` / `util` 等模块 | 读入内容，在内存计算产物，门禁通过后原子提交 | 否（纯函数） |
| 产物面 | `dist/`（或预览用 `preview/`） | 任意静态托管 / GitHub Pages 直接读取的字节 | 否 |

依赖方向永远是 `内容 → 构建内核 → 产物`。没有反向依赖，也没有线上动态请求处理。

## 一次 `build` 发生了什么

1. 读取 `blog.toml` 并校验（`CONFIG_SCHEMA` 统一声明字段）；
2. 扫描并解析 `posts/*.md` 的 `+++` TOML frontmatter，坏输入 fail fast，报错带完整文件路径；
3. 在内存里渲染文章页、首页分页、归档、标签、RSS、sitemap、`404.html`、搜索索引；
4. 把产物写入 staging 目录，再按主题逐文件回退规则复制静态资源；
5. 计算 **digest**：除 `manifest.json` 外全部产物按相对路径排序后的 SHA-256，并写入 `manifest.json`；
6. 在 staging 上运行 `verify::check`，不通过就中止，旧产物一个字节不动；
7. 通过后执行 `out → out.old → staging → out` 的原子提交，失败可回滚，中途被终止下次构建会自动恢复备份。

对应的命令：

```bash
./scripts/markblog.sh build --base-url https://yihujiua.github.io/MarkBlog
./scripts/markblog.sh verify --base-url https://yihujiua.github.io/MarkBlog
```

`build` 和 `verify` 会输出同一个 digest。部署前对同一份目录再校验一次，就能确认“要上传的就是已经验证过的那份字节”。

## 增量构建与身份链

- **增量缓存**：输入指纹（posts / templates / static / themes / i18n / `blog.toml` 的内容与元数据）加上产物 digest 和门禁结果；完全一致时直接跳过重建。缓存文件是 `.markblog-cache-<out>.json`。
- **内容自动补前缀**：部署在子路径（如 GitHub Pages 项目页 `/MarkBlog/`）时，构建期会给 Markdown 正文里的站内根相对链接和图片补上 `base_path`，外链不改写。
- **严格 verify**：检查必需产物、manifest 与内容是否一致、站内链接是否有对应产物且带子路径前缀、本地地址是否残留、`base_url` 是否匹配。

## 为什么是纯 CLI

早期版本曾有过浏览器控制面与后端 API；从 v0.6.0 起项目按 ADR A23 收回为纯 CLI：

- 状态只存在于文件层（`blog.toml`、`posts/*.md`），没有 API 服务、数据库、会话或网页 UI；
- 所有操作都是 `markblog <命令>`，既能手敲，也能被 Emacs、脚本和 CI 直接调用；
- 外部 crate 只有 3 个：`pulldown-cmark`、`serde`、`toml`；HTTP 预览、日期、SHA-256、JSON 编码都用标准库实现；
- 角色只保留：内容层、构建内核、产物面。

## 目录地图

```text
posts/            文章（Markdown + TOML frontmatter）
templates/        默认模板
themes/           主题包（compact、paper）
i18n/             界面文案（zh-CN、en）
static/           静态资源（含 uploads/ 图片）
src/              Rust 源码（build、verify、post、config、assets、publish 等）
scripts/          容器封装、CI 门禁与发布脚本
editors/emacs/    单文件 Emacs 集成
docs/             用户文档与产品/迭代计划
```

扩展接缝目前有三处：E1 内容源（`ContentSource`）、E2 渲染器（`Renderer`）和 E7 发布目标（`publish-targets.toml` + `Publisher`）。

## 继续读

- 想马上写一篇：看 [零安装开始写博客](/posts/getting-started.html)
- 想知道内容怎么写、图片怎么放：看 [写文章：frontmatter、草稿、图片与 Markdown](/posts/writing-and-assets.html)
- 想上线：看 [构建、校验与发布：digest 门禁与 GitHub Pages](/posts/build-verify-publish.html)
- 想理解容器环境：看 [Docker 零安装环境](/posts/docker-zero-install.html)
- 想在自己的主编辑器里写：看 [在 Emacs 里写 markblog](/posts/emacs-workflow.html)
