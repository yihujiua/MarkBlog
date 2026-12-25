+++
title = "构建、校验与发布：digest 门禁与 GitHub Pages"
date = "2026-12-23"
description = "build 的原子提交、verify 的严格检查、publish 的 dry-run 与预检，以及 GitHub Pages 自动部署链路。"
tags = ["markblog", "发布", "github-pages"]
draft = false
+++

# 构建、校验与发布

markblog 的发布链路围绕一个核心概念：**产物身份（digest）**。

## digest 是什么

`digest` 是除 `manifest.json` 之外全部产物按相对路径排序后的 SHA-256。`markblog build` 与 `markblog verify` 输出同一个值；`manifest.json` 也记录它。只要内容、模板、主题、配置或静态资源变化，digest 就会变化。

## build：计算与提交分离

1. 在内存里算完全部产物；
2. 写入 staging 目录并复制静态资源；
3. 计算 digest、写 `manifest.json`；
4. 在 staging 上执行 `verify` 门禁，不通过直接失败，旧 `dist/` 一个字节不动；
5. 通过后用 rename 序列原子提交，并保留备份用于崩溃恢复。

增量构建：输入指纹、目标目录 digest 与门禁结果都一致时跳过重建，缓存写在 `.markblog-cache-<out>.json`。因为构建是纯函数、所有产物都依赖全量文章集，缓存粒度是“整次构建”。

## verify：部署前再检查一遍

默认严格模式会检查：

- 必需产物是否齐全（首页、404、RSS、sitemap、robots、搜索索引、标签页、归档页等）；
- `manifest.json` 记录的 digest 与实际内容是否一致；
- HTML 中的站内根相对链接是否有对应产物，子路径部署时是否带 `base_path` 前缀；
- RSS / sitemap / robots 是否残留 localhost / 127.0.0.1，是否与 `--base-url` 匹配。

```bash
./scripts/markblog.sh build --base-url https://yihujiua.github.io/MarkBlog
./scripts/markblog.sh verify --base-url https://yihujiua.github.io/MarkBlog
```

## publish：门禁之后才调用适配器

`publish` 的顺序是固定的：

```text
注册表发现 → 目标解析 → 确定部署地址 → 严格 verify → dry-run / 调用适配器
```

- 默认目标 `dist` / `local` 使用内置 `local-copy`，原子复制到 `publish/<target>/`；
- 远程目标在站点根目录的 `publish-targets.toml` 注册（该文件不入库），只支持 `command` 适配器，把候选产物目录交给外部 CLI；
- 可用占位符：`{dir}`、`{base_url}`、`{digest}`、`{files}`、`{links}`、`{target}`；
- 凭据只从环境变量 `MARKBLOG_PUBLISH_<TARGET>_TOKEN` 读取，不写注册表、不进输出与日志；
- 适配器带 120s 超时与失败隔离；verify 不通过绝不调用适配器。

先预演，再发布：

```bash
./scripts/markblog.sh publish --target dist --dry-run --json
./scripts/markblog.sh publish --target dist --json
```

`--dry-run` 会输出与现有 `publish/<target>/` 的 added / changed / removed 摘要，以及 `preflight`（`required_env`、`missing_env`、`ready`，只返回变量名，不回显值），不会调用适配器、不会写文件。

仓库 `examples/publish-targets.toml` 提供了 GitHub Pages、Netlify、S3 三份配方，脚本在 `examples/publishers/`，均支持 `MARKBLOG_PUBLISH_DRY_RUN=1` 无网络干跑。

## GitHub Pages 自动部署

`.github/workflows/pages.yml` 在 push `main` 或手动触发时：

1. 自动计算 Pages 地址：项目页为 `https://<owner>.github.io/<repo>/`，用户主页仓库 `<owner>.github.io` 为根路径；
2. 以该地址作为 `BASE_URL` 运行 `scripts/ci.sh`（8 道门禁 + 严格 verify）；
3. 把 `dist/` 上传为 Pages artifact 并部署到 `github-pages` 环境。

首次启用需要在仓库 **Settings → Pages** 把 Source 设为 **GitHub Actions**。

- 自定义域名：把 `CNAME` 放到 `static/CNAME`，构建时会复制到 `dist/CNAME`，并用 `config set base_url https://your.domain` 固化地址；
- Actions artifact 部署不经过 Jekyll，不需要 `.nojekyll`；如果改为推送 `gh-pages` 分支，请在 `dist/` 根放空 `.nojekyll`；
- 部署完成后可访问：`https://yihujiua.github.io/MarkBlog/`。

## 发布相关退出码

| 退出码 | 场景 |
| --- | --- |
| `0` | 成功 |
| `1` | 适配器自身失败（非零退出/超时） |
| `2` | 参数或输入错误 |
| `3` | verify 不通过、本地地址产物、注册表契约版本不兼容 |
| `4` | 未在注册表中声明的发布目标 |

## 继续读

- [markblog 如何工作：纯 CLI 静态博客的三层架构](/posts/how-markblog-works.html)
- [配置与命令：把 blog.toml 和退出码用明白](/posts/config-and-cli.html)
- [Docker 零安装环境：镜像阶段、一次性容器与缓存卷](/posts/docker-zero-install.html)
