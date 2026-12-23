# markblog

Rust + Markdown 静态博客引擎。依赖仅 3 个（`pulldown-cmark` / `serde` / `toml`），HTTP、日期、SHA-256、JSON 编码均用标准库自实现。

## 快速开始

```bash
cargo build                       # 或见下方"本机工具链"
cargo run -- new hello-world      # 新建草稿 posts/YYYY-MM-DD-hello-world.md
cargo run -- serve --port 8080    # 预览，产物写 preview/，改完刷新即生效
cargo run -- build --base-url https://your.domain
cargo run -- verify --base-url https://your.domain
cargo run -- api --port 8090       # 控制面后端 + 前端 UI，浏览器打开 http://127.0.0.1:8090/
# 把 dist/ 整个目录交给任意静态托管即可；子路径托管（如 GitHub Pages 项目页）直接传完整 base_url：
# cargo run -- build --base-url https://user.github.io/blog
```

## 命令

| 命令 | 说明 |
| --- | --- |
| `new <slug>` | 新建草稿；文件名走 ASCII 规范化，标题保留原文 |
| `build` | 构建到 `dist/`，默认启用增量构建；`--drafts` 含草稿、`--no-incremental` 强制全量 |
| `build --base-url <url>` | 覆盖 RSS / sitemap / robots 的站点地址（上线必传） |
| `build --out-dir <name>` | 产物目录名，默认 `dist`（仅单层目录名） |
| `build --json` | 单行结构化报告，含 `digest`，供 CI 读取 |
| `serve --port <n>` | 本地预览，产物写 `preview/`，**不覆盖 `dist/`** |
| `api [--port <n>] [--bind <addr>]` | 控制面后端 API + 前端 UI（`http://127.0.0.1:8090/`），默认 `127.0.0.1:8090`；`--port 0` 由系统分配 |
| `verify [--base-url <url>] [--dir <name>]` | 默认严格模式，输出单行 JSON；`--no-strict` 允许本地地址 |
| `clean` | 删除产物、暂存/备份目录与增量缓存 |

## 架构：三层无状态

```
posts/*.md + templates/ + static/ + themes/ + i18n/   (内容层，纯文本)
                ↓ build（纯函数，计算/提交分离）
dist/ 或 preview/  (产物层：HTML / RSS / sitemap / 搜索索引 / manifest)
                ↓ serve 或任意静态托管（服务层，只读文件）
```

- **发布门禁**：所有产物先在内存算完 → 写 `*.tmp` → 复制静态资源 → 写 `manifest.json` → `verify::check` → 原子提交。校验不过，产物目录一个字节都不动。
- **原子提交**：`out → out.old → staging → out` 的 rename 序列，失败回滚；进程在中间态被杀时，下次构建先恢复备份。
- **构建指纹**：`digest` 是"除 manifest 外全部产物按相对路径排序后的 SHA-256"，`build` 与 `verify` 输出同一个值。CI 据此判定"部署的就是验证过的那份"。`manifest.json` 记录 digest，产物被改动或传输损坏会被 verify 检出。
- **增量构建**：每次构建算一次输入指纹（posts / templates / static / themes / i18n / blog.toml 的 mtime+len、配置字段、模板与 i18n 内容指纹、二进制 mtime）；指纹一致且目标目录 digest 一致且门禁通过时跳过重建。缓存粒度是**整次构建**——因为构建是纯函数，所有产物都依赖全量文章集。缓存在 `.markblog-cache-<name>.json`。
- **serve 与增量联动**：预览在每次请求前调用 `build`，输入未变时增量短路几乎零成本，所以改文章、模板、主题、i18n、静态资源后刷新都能立即生效。全局锁只包住"重建 + 读文件到内存"，响应写出在锁外。

## 控制面后端（v0.2.0 M1 骨架）

`api` 命令启动 Rust 后端服务（`std::net` 线程池，进程内调用构建内核），默认只绑 `127.0.0.1`。
状态只存在于控制面，`dist/` 里不含任何后端代码；UI 触发的构建最终落到与 `cargo run -- build`
完全相同的 `build()` / `BuildOptions`，不存在私有构建捷径。

```bash
cargo run -- api --port 8090
curl http://127.0.0.1:8090/api/status
curl -X POST http://127.0.0.1:8090/api/builds \
  -d '{"trigger":"ui","base_url":"https://your.domain"}'
curl 'http://127.0.0.1:8090/api/builds/t0001?since=0'
```

统一响应 `{ ok, data, issues[], warnings[] }`，错误为非 2xx + 同一结构 + 可行动消息。
端点：`/api/status`、`/api/config`、`/api/content[/:id]`、`/api/builds[/:id]`、
`/api/reports/:id`、`/api/themes`、`/api/i18n`、`/api/extensions`、`/api/publish`。

- **日志流用轮询**：`GET /api/builds/:id?since=<字节偏移>` 一次返回 `state` + 新增日志行 +
  `log_offset` + `poll`；进入终态后 `poll=false`。选轮询而非 SSE，是因为 SSE 长连接会长期占用
  `std::net` 线程池线程，反而制造"请求饥饿"判据、逼迫引入 `tokio`（与 G6/A8/D3 冲突）。
- **token 不进 UI 表单**：自托管档（非 loopback 绑定）必须设 `MARKBLOG_TOKEN` 环境变量，
  写操作带 `X-Markblog-Token`；不建立用户体系与会话。非 loopback 且无 token 时服务拒绝启动。
- **任务状态机**：`queued → running → succeeded | failed | cancelled`；同一工作区构建串行化，
  取消只作用于排队阶段，运行/原子提交阶段返回 409。任务日志与记录落在 `.markblog-tasks/`（不入库）。
- **扩展接缝**：`ContentSource`(E1) / `Renderer`(E2) Trait，默认实现与 `v0.1.0` 逐字节一致；
  配置 `CONFIG_SCHEMA` 的 `affects_cache` 驱动增量缓存键，新增配置项无需改缓存逻辑。

本里程碑尚为骨架：`PUT /api/config`、内容写操作、`/api/publish` 返回结构化 501，按版本路线后续落地。

## 控制面前端（v0.2.0 M2 · 按 Ardot 正式设计稿实现）

`api` 服务同时提供控制面前端：浏览器打开 `http://127.0.0.1:8090/`。资产在 `control/`
（HTML 骨架 + `style.css` + 3 个原生 ES modules），由 Rust 后端按白名单直出并注入版本/部署档位，
**不复制进 `dist/`**（A9），**不引入 node/npm/Vite 或任何 CDN**（A2 / A3 / G6）。

- **五页导航**：概览 / 内容 / 配置 / 构建与发布 / 报告（`G 1`–`G 5` 快捷键）；设计 token 与
  [Ardot 正式设计稿](https://ardot.tencent.com/file/761182147296064) 的 00 画板一致，改主题只调 CSS 变量。
- **配置页**：表单由 `GET /api/config` 的 `fields` 按 `group` 自动生成，不硬编码字段清单；
  「主题与 i18n / 扩展」为页内分组，六层覆盖链与 diff 预览只在配置页出现（A2 / G2 / G3 / G4）。
- **构建与发布页**：2s 轮询 `GET /api/builds/:id?since=<offset>` 追加日志增量，终态 `poll=false` 停；
  「预览 → `preview/`」与「发布 → `dist/`」是两个独立动作并显示目标目录（R3 缓解）。
- **报告页**：verify 报告与 E1–E8 扩展注册/健康度放在**只读分区**，不混入可写配置表单。
- **凭据**：写凭据不进 UI 表单、不落仓库；自托管档由环境变量注入，必要时用
  `sessionStorage.setItem('markblog_token', ...)` 在会话内提供；401 只给可行动提示。后端对所有写操作做 `Origin`/`Host` 同源校验。

`bash scripts/ci.sh` 的第五道断言守住这条边界：控制面资产齐备、无 CDN/无 node 链、
前端不硬编码 schema 字段、产物目录不含任何控制面代码。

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

`+++` TOML frontmatter；`title` 必填，`date` 必须是真实存在的 `YYYY-MM-DD`，标签不能为空。slug 与标签名都走 `util::ascii_slug`（非 ASCII → `uXXXX`，ASCII 标点 → `xNN`），全站唯一入口，可逆无碰撞。坏输入 fail fast，报错带完整文件路径。支持表格、脚注、任务列表、删除线、标题属性、代码块。

## 配置（blog.toml）

`title` / `description` / `author` / `base_url` / `language` / `page_size` / `theme` / `utc_offset`。

- `utc_offset`（默认 `+08:00`）固定本地时区偏移，决定 `new` 生成的默认日期与页脚年份。标准库没有跨平台时区 API，所以用配置而不是平台调用；东八区 00:00–08:00 写文章不会退回前一天。
- `base_url` 可带子路径（如 `https://user.github.io/blog`）：构建期解析出 `base_path` 注入所有模板、生成的 HTML 片段与搜索脚本；`verify` 会拦住漏了前缀的站内链接。

- `language` 决定加载 `i18n/<language>.toml`，文件缺失时回退内置中文表。键名对应模板里的 `{{i18n_xxx}}`，仓库自带 `zh-CN` 与 `en`。
- `theme` 指向 `themes/<name>/`，**逐文件回退**：主题只需覆盖想改的模板或静态资源，其余沿用根目录。`themes/compact/` 是示例主题。
- `page_size` 控制首页分页；分页导航用窗口渲染，链接数不随页数膨胀。

## CI

`.github/workflows/ci.yml`：`cargo test` → `build --base-url --json` → 对 `dist/` 跑 `verify` → 断言两次 digest 一致 → 上传产物。`scripts/ci.sh` 是本地等价流水线（`BASE_URL` 可覆盖）。

`verify` 默认是严格模式：产物里残留 `localhost` / `127.0.0.1`、产物与 `--base-url` 不匹配、manifest 记录与实际内容不符，都会 `exit=1` 并在 JSON 的 `issues` 里给出原因。

## 本机工具链（Windows onboarding）

这台机器没有 VS Build Tools / MinGW gcc，用的是 **`stable-x86_64-pc-windows-gnu`**，它自带 `rust-lld` 与自包含 CRT，可直接链接：

```bash
export PATH="/c/Users/binglinli/.cargo/bin:$PATH"
cargo +stable-x86_64-pc-windows-gnu build
```

**不要用 `~/.cargo/config.toml` 覆盖 linker 或混入 MSYS2 导入库**：混 CRT 版本会让所有 build script 启动时 `0xc00000fd` 栈溢出。缺 CRT 反而没事，混 CRT 才危险。换 msvc 环境需另装 VS Build Tools。

## 已知约束

- `pulldown-cmark` 默认放行原始 HTML，多作者场景有 XSS 面；单人博客可接受。
- 本地 serve 的 404 是内联响应体，线上静态托管用 `dist/404.html`。
- 预览产物 `preview/` 含草稿且是本地 base_url，**不要把它当发布产物**；发布用 `build --base-url <域名>` 再 `verify`。
- 不做数据库、在线后台、登录、async runtime、带逻辑的模板引擎。

## 项目治理

- [docs/PROJECT_PLAN.md](docs/PROJECT_PLAN.md)：**现行产品计划书**（一等规格立项稿）：控制面/产物面分离的四层架构、可扩展体系 E1–E8、schema 驱动配置 UI、后端 API、版本路线 v0.2.0→v1.0.0、决策点与风险登记册。
- [docs/archive/PROJECT_PLAN_markblog_v0.1.md](docs/archive/PROJECT_PLAN_markblog_v0.1.md)：`v0.1.0` 代码资产盘点与当时治理规则，**已单独归档**，不是产品路线依据。
- [CHANGELOG.md](CHANGELOG.md)：版本历史与每版验证基线；版本号以 `Cargo.toml` 为唯一事实来源，tag 为 `v<version>` 附注 tag。
- `bash scripts/release.sh`：发布门禁（版本一致性 + 工作区干净 + CI 通过）；加 `--tag` 才创建 tag，不 push、不部署。
- 提交规范：`<type>: <祈使句>`，`type` ∈ feat/fix/refactor/test/docs/chore/ci；`main` 始终可发布，发布用 tag 标识。
