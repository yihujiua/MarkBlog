# markblog

Rust + Markdown 静态博客引擎，**纯 CLI、零本地依赖**。宿主机只需 Docker Engine + Compose v2（全部控制台命令，无网页 UI / 无 API 服务），
容器用完即删，只保留缓存卷；需要时一条命令再启用。

外部 crate 只有 3 个（`pulldown-cmark` / `serde` / `toml`）；HTTP 预览、日期、SHA-256、JSON 编码均由标准库自实现。

## 快速开始（只需 Docker Engine + Compose v2）

```bash
# 在仓库根目录执行；MARKBLOG_WORKSPACE 指向你的站点目录（空目录）
export MARKBLOG_WORKSPACE="$HOME/myblog"
mkdir -p "$MARKBLOG_WORKSPACE"

./scripts/markblog.sh init .
./scripts/markblog.sh new hello-world
# 编辑 "$MARKBLOG_WORKSPACE/posts/" 下生成的 Markdown
./scripts/markblog.sh build --base-url https://your.domain
./scripts/markblog.sh verify --base-url https://your.domain
./scripts/markblog.sh serve            # http://127.0.0.1:8080 本地预览（含草稿）
```

等价的原生 Docker 命令（不依赖封装脚本）：

```bash
MARKBLOG_WORKSPACE="$HOME/myblog" docker compose run --rm cli build --base-url https://your.domain
MARKBLOG_WORKSPACE="$HOME/myblog" docker compose run --rm -p 127.0.0.1:8080:8080 serve
```

用完清理：

```bash
./scripts/env.sh clean    # 删除容器与镜像，只保留具名缓存卷与工作区
./scripts/env.sh purge    # 连缓存卷一起清空
```

详细文档见 [docs/README.md](docs/README.md) 与 [docs/user/QUICKSTART.md](docs/user/QUICKSTART.md)；Emacs 用户见 [docs/user/EMACS.md](docs/user/EMACS.md)（单文件零外部包）。

## 命令

| 命令 | 说明 |
| --- | --- |
| `markblog init [dir]` | 在空目录初始化站点（内嵌模板 / 静态资源 / i18n / 示例主题与文章） |
| `markblog new <slug> [--draft]` | 新建文章 `posts/YYYY-MM-DD-<slug>.md`（默认 `draft = true`） |
| `markblog list [--json]` | 列出文章（含草稿）；`--json` 单行结构化输出 |
| `markblog show <id> [--json]` | 查看文章元数据与正文 |
| `markblog edit <id>` | 用 `$EDITOR` / `$VISUAL` 打开文章 |
| `markblog delete <id> --yes` | 删除文章（必须显式 `--yes`） |
| `markblog validate <file> [--json]` | 只校验 frontmatter / 内容，不构建（保存钩子/编辑器用） |
| `markblog assets add <file> [--json]` | 复制图片到 `static/uploads/` 并打印 Markdown 引用（白名单扩展名、5MB 上限） |
| `markblog assets list [--json]` | 列出 `static/uploads/` 资源 |
| `markblog assets rm <id> --yes` | 删除资源（必须显式 `--yes`） |
| `markblog config list [--json]` | 列出配置生效值、类型与来源层 |
| `markblog config get <key>` | 读取单个配置生效值 |
| `markblog config set <key> <value> [--dry-run]` | 校验后原子写 `blog.toml`；`--dry-run` 只打印 diff |
| `markblog build [--base-url URL] [--drafts] [--out-dir NAME] [--no-incremental] [--json]` | 构建到 `dist/`（默认增量，严格门禁 + digest 身份链） |
| `markblog verify [--base-url URL] [--dir NAME] [--no-strict]` | 校验产物，默认严格模式，输出单行 JSON |
| `markblog serve [--port N]` | 本地预览：构建到 `preview/`（含草稿），只读静态服务，不覆盖 `dist/` |
| `markblog publish [--target NAME] [--base-url URL] [--dry-run] [--json]` | 严格 verify 后发布（默认 `dist` 本地复制；注册表可加远程 CLI 适配器） |
| `markblog doctor [--json]` | 版本 / 配置 / 主题 / i18n / 发布目标就绪诊断 |
| `markblog clean` | 清理产物、暂存目录与增量缓存 |
| `markblog --version` | 显示版本 |

退出码约定：`0` 成功；`1` 运行时/适配器失败；`2` 输入或配置校验错误；`3` 前置条件/verify/契约冲突；`4` 未注册发布目标。

## 架构：纯 CLI + 三个无状态层

```
posts/*.md + templates/ + static/ + themes/ + i18n/   (内容层，纯文本)
                 ↓ markblog build（纯函数）
dist/ 或 preview/  (产物层：HTML / RSS / sitemap / 搜索索引 / manifest)
                 ↓ 任意静态托管 / markblog serve（只读预览）
```

- **发布门禁**：所有产物先在内存算完 → 写 `*.tmp` → 复制静态资源 → 写 `manifest.json` → `verify::check` → 原子提交；校验不过产物目录一个字节不动。
- **原子提交**：`out → out.old → staging → out` 的 rename 序列，失败回滚；中途被杀下次构建先恢复备份。
- **构建指纹**：`digest` 是除 `manifest.json` 外全部产物按相对路径排序的 SHA-256；`build` 与 `verify` 输出同一个值。CI 默认输入保持 `d06d4ef2…` 基线。
- **增量构建**：输入指纹一致且产物 digest 一致且门禁通过时跳过重建；缓存 `.markblog-cache-<name>.json`。
- **状态只在文件层**：配置写 `blog.toml`（`config set`），内容写 `posts/*.md`；无后台服务、无数据库、无会话、无网页控制面。

## 内容格式

```markdown
+++
title = "标题"
date = "2026-12-22"
description = "一句话摘要"
tags = ["rust", "架构"]
draft = true
+++

# 正文
```

文章代码块由内置 `static/code.js` 做纯前端渐进增强：轻量语法高亮（bash/rust/toml/elisp/markdown 等）+ 右上角一键复制按钮，零 CDN、零外部库。更多细节见 [docs/user/CONTENT.md](docs/user/CONTENT.md)。

双语文章可用文件名 `*-zh.md` / `*-en.md` 自动配对，文章页右上角提供 `中文 / English` 切换，默认只展示站点 `language` 对应版本（详见 [docs/user/CONTENT.md](docs/user/CONTENT.md)）。

`+++` TOML frontmatter；`title` 必填，`date` 必须是真实存在的 `YYYY-MM-DD`，标签不能为空。slug 与标签名走 `util::ascii_slug`，全站唯一入口、可逆无碰撞。坏输入 fail fast，报错带完整文件路径。支持表格、脚注、任务列表、删除线、标题属性、代码块。

## 配置（blog.toml）

`title` / `description` / `author` / `base_url` / `language` / `page_size` / `theme` / `utc_offset` / `tag_page_size` / `archive_layout` / `search_excerpt_chars` / `toc`，由 `CONFIG_SCHEMA` 统一声明、校验并驱动增量缓存键。新增项默认保持旧行为（`0` / `single` / `600` / `off`），`init` 生成的站点默认启用推荐值（标签分页、按年归档、精简搜索索引、文章 TOC）。
用 `markblog config list/get/set` 查看或修改；优先级：`默认值 < blog.toml < CLI --base-url`。
`theme` 指向 `themes/<name>/`，逐文件回退到根目录模板/静态资源（内置 `default`、`compact`、`paper`、`console`；`console` 是工业控制台风格首页（Hero 双栏 + 构建管线终端卡片 + 核心能力图标卡 + 文章卡片网格），带品牌 Logo/Favicon 与统一图标 sprite `static/icons.svg`，自托管 SIL OFL 字体 Syne（Latin 子集，中文继续系统字体），支持按本地时间自动的昼/夜主题与手动三态切换）；所有主题导航与搜索框带内联 SVG 图标，文章页支持右侧滚动高亮 TOC；`language` 决定加载 `i18n/<language>.toml`。
更多说明见 [docs/user/CONFIG.md](docs/user/CONFIG.md)；远程发布配方见 [docs/user/PUBLISH.md](docs/user/PUBLISH.md)；GitHub Pages 自动部署（含项目页子路径与 Markdown 站内链接自动补前缀）见 [docs/user/DEPLOY.md](docs/user/DEPLOY.md)。

## 环境与工具链（Docker-only）

- `Dockerfile` 多阶段：`dev`（Rust + python3 + git + bash）→ `builder` → `runtime`（debian slim，非 root，仅二进制，`init` 资产内嵌）。
- `compose.yaml` 服务：`cli`（`run --rm` 一次性执行）、`serve`（预览端口）、`test`（dev 镜像 + 缓存卷）。
- `scripts/env.sh`：`test` / `ci` / `clean` / `purge` / `status`；`scripts/markblog.sh <args...>` 是 `docker compose run --rm cli` 的薄封装。
- 宿主机不需要安装 rustup / cargo / python / node；缓存只放在具名卷 `cargo-registry`、`cargo-git`、`cargo-target`。
- 覆盖白名单环境变量透传 `MARKBLOG_*`。详见 [docs/user/DOCKER.md](docs/user/DOCKER.md)。

## 开发与治理

- [docs/ITERATION_PLAN.md](docs/ITERATION_PLAN.md)：现行 P0/P1 迭代执行计划（纯 CLI + Docker 零安装）。
- [docs/PROJECT_PLAN.md](docs/PROJECT_PLAN.md)：产品计划书与 ADR（A23 起产品只保留 CLI 入口）。
- [CHANGELOG.md](CHANGELOG.md)：版本历史与每版本验证基线；版本号以 `Cargo.toml` 为唯一事实来源。
- `scripts/ci.sh` 与 `.github/workflows/ci.yml` 等价，门禁注册表见 [scripts/gates.json](scripts/gates.json)；`scripts/release.sh` 为发布门禁。

## 已知约束

- `pulldown-cmark` 默认放行原始 HTML，多作者场景有 XSS 面；单人博客可接受。
- 预览产物 `preview/` 含草稿且是本地 base_url，**不要把它当发布产物**；发布用 `build --base-url <域名>` 再 `verify`（或 `publish` 自动做严格 verify）。
- 不做数据库、在线后台、网页 UI、登录、async runtime、带逻辑的模板引擎。
