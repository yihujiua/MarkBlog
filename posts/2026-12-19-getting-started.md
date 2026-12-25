+++
title = "零安装开始写博客：Docker + 几个命令"
date = "2026-12-19"
description = "只装 Docker Engine + Compose v2，从空目录到上线 GitHub Pages 的最短路径。"
tags = ["markblog", "入门", "docker"]
draft = false
+++

# 零安装开始写博客

markblog 的目标是：**宿主机保持干净**。不需要安装 Rust、Cargo、Python、Node 或 `make`，唯一的前置条件是 Docker Engine + Compose v2（全部是 CLI 命令）。

如果你更习惯本机直接运行，编译出的 `markblog` 二进制或发布镜像也能完成同样的命令。

## 准备站点

在 MarkBlog 仓库根目录执行（`MARKBLOG_WORKSPACE` 指向你的站点目录）：

```bash
export MARKBLOG_WORKSPACE="$HOME/myblog"
mkdir -p "$MARKBLOG_WORKSPACE"

# 1) 初始化：写出 blog.toml、示例文章、模板、主题与 i18n
./scripts/markblog.sh init .

# 2) 新建文章（默认 draft = true）
./scripts/markblog.sh new hello-world

# 3) 编辑文章，把 frontmatter 里的 draft 改成 false
./scripts/markblog.sh edit hello-world
```

`init` 会生成一套可以直接构建的完整站点：

- `blog.toml`：站点配置
- `posts/2026-01-01-hello-markblog.md`：示例文章
- `templates/`、`static/`、`i18n/`：默认模板、样式、搜索脚本与中英文文案
- `themes/compact/`、`themes/paper/`：两套内置主题

## 预览与构建

```bash
# 本地预览（会包含草稿，产物写 preview/，不覆盖 dist/）
./scripts/markblog.sh serve
# 打开 http://127.0.0.1:8080/ ，Ctrl+C 停止

# 构建上线产物并校验（上线必传 base-url）
./scripts/markblog.sh build --base-url https://yihujiua.github.io/MarkBlog
./scripts/markblog.sh verify --base-url https://yihujiua.github.io/MarkBlog
```

`verify` 输出单行 JSON，看到 `"ok":true` 才算通过。`preview/` 里是本地地址且包含草稿，永远不要把它当成发布产物。

不想用封装脚本时，等价命令是：

```bash
MARKBLOG_WORKSPACE="$HOME/myblog" docker compose run --rm cli build --base-url https://yihujiua.github.io/MarkBlog
MARKBLOG_WORKSPACE="$HOME/myblog" docker compose run --rm -p 127.0.0.1:8080:8080 serve
```

## 发布到 GitHub Pages

仓库自带 `.github/workflows/pages.yml`：push `main` 或手动触发时，会自动计算 Pages 地址（项目页是 `https://<owner>.github.io/<repo>/`），运行全部 8 道门禁，然后把 `dist/` 部署为 Pages artifact。

首次使用只需在 GitHub 仓库 **Settings → Pages** 把 Source 设为 **GitHub Actions**。

## 常用命令速查

| 命令 | 作用 |
| --- | --- |
| `markblog init [dir]` | 初始化空目录为新站点 |
| `markblog new <slug>` | 新建草稿 |
| `markblog list [--json]` | 列出文章（含草稿） |
| `markblog show <id> [--json]` | 查看文章元数据与正文 |
| `markblog edit <id>` | 用 `$EDITOR` / `$VISUAL` 打开 |
| `markblog validate <file>` | 只校验 frontmatter，不构建 |
| `markblog assets add <file>` | 上传图片并得到 Markdown 引用 |
| `markblog config list/get/set` | 查看或修改配置 |
| `markblog build` / `verify` | 构建 / 校验产物 |
| `markblog serve` | 本地预览 |
| `markblog publish` | 严格 verify 后发布（支持 dry-run） |
| `markblog doctor` | 诊断版本、配置、主题、i18n、发布目标 |
| `markblog clean` | 清理产物、暂存目录与增量缓存 |

## 用完清理

```bash
./scripts/env.sh clean   # 删除容器与 markblog 镜像，只保留缓存卷与工作区
./scripts/env.sh purge   # 连缓存卷一起清空
./scripts/env.sh status  # 查看容器 / 镜像 / 卷占用
```

容器都是一次性的（`docker compose run --rm`），命令结束即删除。需要再说一句命令就会自动恢复。

## 继续读

- [写文章：frontmatter、草稿、图片与 Markdown](/posts/writing-and-assets.html)
- [配置与命令：把 blog.toml 和退出码用明白](/posts/config-and-cli.html)
- [换主题与多语言](/posts/themes-and-i18n.html)
- [构建、校验与发布：digest 门禁与 GitHub Pages](/posts/build-verify-publish.html)
- [Docker 零安装环境](/posts/docker-zero-install.html)
