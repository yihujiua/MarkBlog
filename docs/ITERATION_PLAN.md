# markblog P0/P1 迭代执行计划（v2.1 · 纯 CLI + Docker 零安装 + Emacs 适配）

> 范围重定（用户拍板）：**去掉控制面后端与网页 UI，产品回归纯 CLI**。所有操作只用控制台命令完成；
> **宿主机唯一前置依赖是 Docker Engine + Compose v2（全部 CLI 命令，不依赖 Docker Desktop 界面、不提供按钮/菜单/网页）**。
> 容器用完即删（`run --rm` / `down`），只保留命名缓存卷；需要时一条命令再启用。
> **编辑器适配：Emacs 是主要编辑工具** —— 提供单文件、零外部包依赖的 `markblog.el`，在 Emacs 内通过同一套 CLI 完成常见工作流。
>
> 本文件替换 v1.1 的 P0/P1 排期。与 `docs/PROJECT_PLAN.md` 冲突时，以本文件的新方向为准，执行 P0 时同步改写计划书并登记 ADR（A23）。

| 项 | 值 |
| --- | --- |
| 文档版本 | v2.1（执行稿 · 纯 CLI + Docker Engine / Compose v2 + Emacs 适配） |
| 状态 | **P0 `v0.6.0` 已发布；P1-A/P1-B 合并收口为 `v0.7.0` 已发布**（发布配方先于原排期并入；余下 P2 见 §6） |
| 起始基线 | `v0.5.0`（`Cargo.toml` 0.5.0；默认输入 `dist` digest `d06d4ef2…`；当前 52 测试 / 7 门禁，其中 API 与 UI 资产测试将在 P0-0 移除或替换） |
| 环境前提 | 宿主机仅需 Docker Engine + Compose v2（CLI）；Rust/Python3/git 只在 `dev` 镜像里，`runtime` 镜像只含 `markblog` 二进制 |
| 依据 | 产品复盘结论；用户环境约束（干净宿主机 / 用完即删 / 只留缓存 / 纯 CLI） |
| 约束 | 不虚构日历排期；里程碑以「范围 + 验收 + 退出条件」定义；沿用 DoD（§8.3）与 A16 门禁注册 |

---

## 0. 一页总览

| 迭代 | 版本 | 主题 | 核心结果 | 退出条件 |
| --- | --- | --- | --- | --- |
| P0 | `v0.6.0` | 纯 CLI 收口 + Docker 零安装 + 上手分发 | 删掉 API/网页 UI；`markblog` 命令行覆盖初始化、创作、配置、构建、校验、预览、发布、诊断；只装 Docker Engine + Compose v2 即可 10 分钟上线 | `G-CLI-SURFACE` / `G-DOCS` 四方一致；Docker 生命周期冒烟通过；onboarding 脚本通过；`release.sh --tag` 创建 `v0.6.0` |
| P1-A | `v0.7.0` | CLI 创作与发布闭环（M4 重定义）+ Emacs 适配 | 命令行内完成「草稿 → 预览 → 构建 → verify → dry-run → 发布」全链路；图片/资源管理、配置命令、发布预检齐全；Emacs 内可完成新建/列表/构建/预览/发布/配置 | CLI 端到端用例 + 人工清单通过；Emacs ERT 通过；`release.sh --tag` 创建 `v0.7.0` |
| P1-B | `v0.8.0` | 发布目标可用性（E7 产品化） | 按文档配置即可命令行发布到 GitHub Pages / Netlify / 对象存储，失败前可预检 | ≥3 份发布配方 + 沙盒假 CLI 验证通过；`release.sh --tag` 创建 `v0.8.0` |
| 后续 | `v0.9.0+` | 原 M3 余下扩展点（E3–E6/E8） | 由真实需求触发，不按清单铺开 | 见 §6 非本计划范围 |

### 0.1 方向决议（A23 提案，执行 P0 时写入计划书 ADR 表）

> **A23：产品只保留 CLI 入口。** 撤回 v0.2.0–v0.5.0 的控制面（`api` 长驻服务、`control/` 网页 UI、`ui-overrides.json` 覆盖层、任务队列与轮询日志）。
> 控制面职责收敛为 CLI 子命令：内容/配置写路径直接操作文件层（原子写 + 同一套 schema/Post 校验），发布走 CLI 编排。
> 保留全部构建内核资产：`build` 纯函数、`verify` 严格门禁、`digest` 身份链、原子提交、增量缓存、主题/i18n 逐文件回退、E1/E2 trait 接缝、E7 `publish-targets.toml` + `Publisher` 接缝、`serve` 本地预览（CLI 静态服务）。
> 不再保留的旧决策（A2/A3/A5/A11/A12/A13/A18/A20 等 UI/服务相关条款）在计划书中标注「已被 A23 取代」。

| 规则 | 约定 |
| --- | --- |
| 唯一入口 | 控制台命令；无 API 端口、无网页、无菜单脚本、无 GUI 依赖 |
| 宿主机零安装 | 只需 Docker Engine + Compose v2（CLI）；不装 rustup/cargo/python3/node/make |
| 运行时镜像最小化 | 多阶段：`dev`（固定小版本 Rust + python3 + git + bash）→ `builder`（`cargo build --release --locked`）→ `runtime`（debian slim / distroless，非 root，仅 `markblog` 二进制；`init` 资产编译期内嵌） |
| 用完即删 | 所有 `markblog` 调用走一次性容器 `docker compose run --rm`；预览 `serve` 前台运行、Ctrl+C 即退出并删除容器；`clean` 删镜像留缓存卷，`purge` 才删缓存卷 |
| 只留缓存 | 具名卷 `cargo-registry`、`cargo-git`、`cargo-target`（仅 dev/test 使用）；工作区内 `dist/`、`preview/`、`.markblog-cache-*.json` 属内容层状态，按既有 `.gitignore` 处理 |
| 再启用低摩擦 | 一条 `docker compose run --rm cli ...` / 薄封装 `scripts/markblog.sh ...`；镜像缺失自动构建或拉取 |
| 隔离边界不破 | 产物面仍是 `dist/` 纯静态字节；默认输入 digest 必须仍为 `d06d4ef2…`（G-CI-IDENTITY） |
| 工具链边界 | 外部 crate 仍为 3 个；无 node/npm、无 CDN、无 tokio/数据库；`serve` 仍用标准库最小静态服务 |
| Emacs 适配边界 | Emacs 包是仓库内单文件 `editors/emacs/markblog.el`，只用 Emacs 内置功能（建议 Emacs 28+，零外部包、无需 MELPA）；Emacs 运行在宿主机，通过 `markblog` 命令/容器封装调用 CLI，不把 Emacs 装进 runtime 镜像，不新增服务或端口 |

---

## 1. 成功度量（P0/P1 期间）

| ID | 指标 | 口径 | 目标 | 测量方式 |
| --- | --- | --- | --- | --- |
| M1 | 首次发布耗时 | 只装 Docker Engine + Compose v2 的机器上，按 `docs/user/QUICKSTART.md` 从 `init` 到 `verify ok:true` 的人工耗时 | ≤ 10 分钟 | 3 位未接触过项目的人实测，记录中位数于 `docs/metrics/onboarding.md` |
| M2 | 脚本化上手耗时 | 容器内空目录跑完 `init → new → build → verify`（热缓存） | 建立冷/热基线且热缓存 ≤ 60 秒 | `scripts/onboarding_measure.sh` 输出 JSON |
| M3 | 文档漂移 | README/用户文档与事实不符项 | 0 | 新门禁 `G-DOCS`（`scripts/check_docs.py`） |
| M4 | CLI 全链路完成度 | 草稿 → 预览 → 构建 → verify → dry-run → 发布 六步均可用 CLI 完成 | 6/6 | 容器内 CLI 端到端用例 + 人工清单 |
| M5 | 发布配方可用性 | 提供配置样例并有沙盒验证的远程发布配方 | ≥ 3 份 | `examples/publish-targets.toml` + 假 CLI 测试 + 人工步骤 |
| M6 | 产物身份不回退 | 默认输入 digest | `d06d4ef2…` | 既有 `G-CI-IDENTITY` |
| M7 | 宿主机零依赖 | 仅安装 Docker Engine + Compose v2 的干净主机/VM 完成 quickstart | 不安装任何其他工具/不使用 GUI | 验收清单逐项打勾（`docs/metrics/onboarding.md`） |
| M8 | 用完即删 / 再启用 | `test`/`build` 后 `docker ps -a` 无残留容器；`clean` 后无 markblog 镜像、仅剩缓存卷与工作区；再次运行自动恢复 | 残留容器 0；再启用一条命令成功 | `scripts/env_smoke.sh`（Docker 宿主机执行） |
| M9 | 控制面清除 | 产品命令/路由/产物中无 API/网页 UI 残留 | 0 | `G-CLI-SURFACE`（`scripts/check_cli_surface.py`） |
| M10 | Emacs 闭环 | `markblog.el` 在 `emacs -Q`（零外部包）下通过 ERT；6 个核心动作（新建/列表/构建/预览/发布/配置）可从 Emacs 触发 | 6/6；ERT 全绿 | `editors/emacs/test/markblog-test.el` + 人工清单（`docs/user/EMACS.md`） |

---

## 2. P0 迭代 · `v0.6.0`「纯 CLI 收口 + Docker 零安装 + 10 分钟上线」

**用户剧本**：宿主机只装 Docker Engine + Compose v2 → `docker compose run --rm cli init myblog`（或 `scripts/markblog.sh init`）→ 编辑 Markdown → `markblog build --base-url ...` → `markblog verify --base-url ...` → `markblog serve` 本地预览 → 把 `dist/` 交给静态托管 → `scripts/env.sh clean` 用完只留缓存；下次直接再运行命令。

**目标 CLI 表面（v0.6.0）**

```
markblog init [dir]
markblog new <slug> [--draft]
markblog list [--json]
markblog show <id> [--json]
markblog delete <id> --yes
markblog config list [--json]
markblog config get <key>
markblog config set <key> <value> [--dry-run]
markblog build [--base-url URL] [--drafts] [--out-dir DIR] [--no-incremental] [--json]
markblog verify [--base-url URL] [--dir DIR] [--no-strict]
markblog serve [--port N]
markblog publish [--target NAME] [--dry-run] [--base-url URL] [--json]
markblog doctor [--json]
markblog clean
markblog --version | help
```

| ID | 任务 | 涉及文件 | 验收条件 |
| --- | --- | --- | --- |
| P0-0 | 纯 CLI 收口（删除控制面 + 补齐 CLI 命令） | 删除 `src/api.rs`、`control/`、`scripts/check_control_plane.py`；调整 `src/main.rs`、`src/content.rs`、`src/config.rs`、`src/publish.rs`、`src/target.rs`、`src/tests.rs`、`tests/cli.rs`、`.gitignore`、`scripts/gates.json`、`scripts/ci.sh`、`.github/workflows/ci.yml`、`docs/PROJECT_PLAN.md` | 删除 `api` 子命令与全部 `/api/*` 路由/服务；`ui-overrides.json` 覆盖层与 `.markblog-tasks/` 任务模型移除，配置层级收敛为 `default → blog.toml → CLI 参数`；`config set` 经同一 schema 校验后原子写 `blog.toml`（`--dry-run` 只打印 diff）；`list/show/delete` 复用 `Post::read`/`validate` 与稳定 id；`publish` 保留 E7 注册表/`Publisher` 接缝，按「发现→目标解析→部署地址→严格 verify→dry-run 或适配器」执行并定义退出码（0 成功；2 输入/校验错误；3 前置条件/verify/契约冲突；4 未注册目标；1 适配器/运行时失败）；`doctor` 输出配置生效值、主题/i18n、发布目标就绪与版本；`G-CONTROL-ISOLATION` 替换为 `G-CLI-SURFACE`（新增 `scripts/check_cli_surface.py`：断言 `control/`、`api` 路由无残留，`usage()` 与文档命令表一致），按 A16 同步注册表/两个 CI 入口/回归测试/计划书锚点；计划书写入 A23 并标注被取代的旧 ADR，修订记录 r10；默认 digest 仍 `d06d4ef2…` |
| P0-1 | Docker 运行时骨架（纯 CLI） | `Dockerfile`、`.dockerignore`、`compose.yaml` | 三阶段 `dev`/`builder`/`runtime`（固定 Rust 小版本；runtime 非 root、仅二进制、无 cargo/python/node）；`.dockerignore` 排除 `target/ dist/ preview/ .git/ .markblog-*/ publish/ build-report.json verify-report.json`；`compose.yaml` 为唯一事实来源：`cli`（`run --rm`，挂载 `${MARKBLOG_WORKSPACE:-.}:/workspace`，工作目录 `/workspace`）、`serve`（端口 `127.0.0.1:${PORT:-8080}:8080`，`command: serve --port 8080`，前台运行便于 Ctrl+C 清理）、`test`（`dev` 阶段 + 具名卷 `cargo-registry:/cargo/registry`、`cargo-git:/cargo/git`、`cargo-target:/workspace/target`）；**无 `app`/API 长驻服务**；Linux 下处理 UID/GID 避免 root 属主；`env.sh` 只透传白名单 `MARKBLOG_*` 环境变量 |
| P0-2 | 几条 CLI 命令的环境封装（无菜单/无按钮） | `scripts/markblog.sh`、`scripts/env.sh`、`docs/user/DOCKER.md`、`.gitignore` | `scripts/markblog.sh <args...>` = `docker compose run --rm cli ...`（`serve` 走 `--service-ports --rm serve`），镜像不存在时自动 `build` 或按 `MARKBLOG_IMAGE` 拉取；`scripts/env.sh` 仅提供：`test`（`run --rm test`）、`ci`（容器内跑 `scripts/ci.sh`）、`clean`（删容器+镜像，只留缓存卷与工作区）、`purge`（删缓存卷）、`status`（容器/镜像/卷占用）；全程无交互菜单、无 Python 依赖；`scripts/env_smoke.sh` 自动断言：`test` 后无残留容器、`clean` 后无 markblog 镜像但卷仍在、再次 `markblog.sh --version` 自动重建成功、`ci` 全绿；Windows 侧可用 WSL2/Linux 或直接手敲等价的 `docker compose` 命令（文档给出逐条命令，不依赖 PowerShell 菜单） |
| P0-3 | `init` 脚手架 + `--version` | `src/main.rs`、`src/scaffold.rs`（新增）、`tests/cli.rs`、`src/tests.rs` | 空目录 `init` 生成完整可构建站点：`blog.toml`、`posts/` 示例已发布文章、`templates/`、`static/`、`i18n/{zh-CN,en}.toml`、`themes/compact/`；非空或已有 `blog.toml` 拒绝并给可行动提示；随后 `build --base-url` + `verify` 通过；`--version` 输出 `Cargo.toml` 版本；模板/静态资源 `include_str!`/`include_bytes!` 编译期嵌入，单测断言与仓库文件逐字节一致 |
| P0-4 | 官方主题与演示站 | `themes/paper/`（新增）、`examples/demo/`、`scripts/demo.sh`、`.gitignore` | 新增 1 套主题并保证 `themes/compact/` 可用；`scripts/demo.sh` 在 `demo/` 构建含 3 篇文章的演示站并通过严格 verify；README 使用终端输出截图/文本演示（存 `docs/user/images/`，无外链） |
| P0-5 | 分发：二进制 + OCI 镜像 + 安装文档 | `.github/workflows/release.yml`（新增）、`docs/user/INSTALL.md`、`docs/user/QUICKSTART.md` | 推送 tag `v*` 时在 ubuntu/macos/windows 原生 runner 产出 `markblog-<version>-<target>.tar.gz/.zip` + `SHA256SUMS`；用 buildx 推送多架构（`linux/amd64`、`linux/arm64`）镜像 `ghcr.io/<owner>/markblog:<version>`（及 `latest`），根 `Dockerfile` 为唯一构建源；`compose.yaml` 支持 `MARKBLOG_IMAGE` 指向发布镜像；文档把「仅 Docker Engine + Compose v2」路径排第一，给出等效原生 `docker compose` 命令；不引入第三方 action；`release.yml` 不写 `# GATE:` 标记 |
| P0-6 | README 刷新 + 用户文档 + `G-DOCS` | `README.md`、`docs/README.md`、`docs/user/{INSTALL,QUICKSTART,CONTENT,CONFIG,DEPLOY,DOCKER}.md`、`scripts/check_docs.py`、`scripts/gates.json`、`scripts/ci.sh`、`.github/workflows/ci.yml`、`src/tests.rs` | 删除 README 中所有控制面/UI/API/端口 8090/令牌等过期内容；快速开始以 Docker CLI 为默认路径；命令表与 `usage()` 一致；`docs/README.md` 作索引；`G-DOCS` 校验必需文档存在、命令清单覆盖、无过期声明（如 `api` 子命令、`control/`、`ui-overrides`、`501` 控制面描述）、相对链接有效；两个 CI 入口调用同一脚本且 A16 四方一致 |
| P0-7 | 上手度量脚本（容器内） | `scripts/onboarding_measure.sh`、`docs/metrics/onboarding.md` | 在一次性容器内对临时目录执行 `init → new → build → verify`，输出单行 JSON（各步耗时、冷/热标记、总耗时、digest、ok），阈值不达标退出非 0；宿主机无需本地工具链；首次结果作为基线 |
| P0-8 | 发布收口 `v0.6.0` | `Cargo.toml`、`CHANGELOG.md`、`docs/PROJECT_PLAN.md`、`README.md` | 版本 0.6.0；CHANGELOG 同名小节（含 Removed：控制面 API/网页/覆盖层/任务模型）；计划书修订 r10（A23 + 路线 + 门禁与测试统计刷新）；`scripts/env.sh ci` 全绿；`release.sh --tag` 创建附注 tag `v0.6.0`（不 push、不部署）；默认 digest 仍 `d06d4ef2…` |

**P0 退出条件（可执行）**
1. 在仅安装 Docker Engine + Compose v2 的宿主机（或干净 VM）上按 `docs/user/QUICKSTART.md` 完成：`init` → `new` → `build --base-url` → `verify ok:true` → `serve` 本地预览，M1 ≤ 10 分钟，M7 无其他安装、无 GUI。
2. `scripts/env.sh ci` 全绿（容器内跑），`G-CLI-SURFACE` / `G-DOCS` 已登记且四方一致。
3. `scripts/env.sh test` 后无残留容器；`scripts/env.sh clean` 后仅剩缓存卷与工作区；任意 `markblog` 命令一条命令自动恢复；`scripts/env_smoke.sh` 通过。
4. `scripts/onboarding_measure.sh` 通过并写入冷/热缓存基线。
5. `bash scripts/release.sh --tag` 通过并创建 `v0.6.0`（在 dev 容器内运行）。

---

## 3. P1-A 迭代 · `v0.7.0`「CLI 创作与发布闭环」

**用户剧本**：`markblog new draft --draft` → 编辑正文 → `markblog serve` 预览含草稿 → `markblog config set` 调站点配置（`--dry-run` 看 diff）→ `markblog assets add` 上传图片并得到 Markdown 引用 → `markblog build` → `markblog verify` → `markblog publish --dry-run` 看变更摘要 → `markblog publish --target dist` 发布到本地目标 → 输出 digest。

| ID | 任务 | 涉及文件 | 验收条件 |
| --- | --- | --- | --- |
| P1-1 | 内容命令完善与编辑器工作流 | `src/main.rs`、`src/content.rs`、`src/post.rs`、`tests/cli.rs` | `new` 支持 `--draft`；`edit <id>` 用 `$EDITOR`（未设置时给出可行动提示并列出现有命令）；`show --json` 输出字段与文件事实一致；`delete` 必须 `--yes` 或交互确认；新增 `validate <file> [--json]`（复用 `Post::read` + `Post::validate`，不构建站点，校验失败退出码 2 并带文件路径，供保存钩子/编辑器调用）；坏输入 fail fast 带文件路径；新增 CLI 测试覆盖新建/读取/删除/非法 id/缺少确认不删除/validate 通过与被拒 |
| P1-2 | 配置命令完善 | `src/config.rs`、`src/main.rs`、`tests/cli.rs` | `config set` 原子写 `blog.toml`（暂存→备份→rename→回滚），校验失败不落盘且退出码 2；`--dry-run` 打印 `key: old → new` 且不改文件；`config list [--json]` 标注每项来源（default/blog.toml/CLI 生效值）与 `affects_cache`；`config get` 支持全部 schema 字段；测试覆盖回写生效、非法值拒绝、改回基线后产物 digest 复原 |
| P1-3 | 静态资源/图片管理（CLI） | `src/assets.rs`（新增）或 `src/content.rs`、`src/main.rs`、`tests/cli.rs` | `assets add <file>` 复制到 `static/uploads/<slug>.<ext>`，扩展名白名单（png/jpg/jpeg/webp/gif，禁 svg）、大小上限（5MB，超限可行动错误）、拒绝路径穿越（`Component::Normal`）、原子写，成功后打印可粘贴的 Markdown 引用；`assets list [--json]`；`assets rm <id>`；测试覆盖非法扩展名/超限/穿越/上传后构建进入 `dist/`/删除后构建消失 |
| P1-4 | 发布 dry-run 摘要 + 预检 | `src/publish.rs`、`src/target.rs`、`src/main.rs`、`tests/cli.rs`、`src/tests.rs` | `publish --dry-run [--json]` 执行发现→目标解析→部署地址生效值→严格 verify，不调用适配器，输出 digest、files、links、与现有 `publish/<target>/` 的 added/changed/removed 数量与样例，退出码与真实发布一致；预检只报告缺失环境变量**名**（`MARKBLOG_PUBLISH_<TARGET>_TOKEN` 等）与 `ready` 布尔，永不回显值；测试断言 dry-run 不写文件/不调用适配器、verify 失败 409 等价退出码 3 且适配器未调用、篡改产物被拦、适配器非零退出为 1 |
| P1-5 | Emacs 适配（单文件零依赖包） | `editors/emacs/markblog.el`（新增）、`editors/emacs/test/markblog-test.el`（新增）、`docs/user/EMACS.md`（新增）、`scripts/test_emacs.sh`（可选薄封装） | 单文件 `markblog.el`，只用 Emacs 内置能力（建议 Emacs 28+，`json-parse-buffer`、`make-process`/`compile`、`browse-url`；零外部包依赖，不要求 MELPA）：① `markblog-mode`（基于 markdown-mode 若可用否则退回 text-mode，识别 `+++` TOML frontmatter 并高亮/校验；提供 minor mode 以便叠加在用户现有 Markdown 配置上）；② `markblog-project-root` 向上定位 `blog.toml`，所有命令在该目录调用可配置的 `markblog-command`（默认优先 `scripts/markblog.sh`，否则 `markblog` 可执行文件，兼容容器封装）；③ 命令集：`markblog-new`、`markblog-list`（`tabulated-list-mode`，来自 `markblog list --json`，可打开/删除）、`markblog-build`（前缀参数含 `--drafts`/`--base-url`）、`markblog-verify`、`markblog-preview-start/stop`（构建 preview 并启动 `serve` 进程，`browse-url` 打开，停止时清理进程）、`markblog-publish`（先 `--dry-run` 在 buffer 展示摘要并确认，再真正发布；目标列表来自 `doctor --json`，不硬编码）、`markblog-config-get/set`（候选键来自 `config list --json`，set 前显示 `--dry-run` diff）、`markblog-assets-add`（插入 Markdown 图片引用）、`markblog-validate-buffer`、`markblog-doctor`、`markblog-menu`（内置 `transient` 若可用，否则 `completing-read` 菜单）；④ 异步命令用进程/编译缓冲区，不阻塞 Emacs；退出码与错误以可行动消息展示，JSON 解析失败不崩；⑤ `scripts/test_emacs.sh` 用 `emacs --batch -Q -L editors/emacs -l editors/emacs/test/markblog-test.el -f ert-run-tests-batch-and-exit` 运行 ERT（无 Emacs 环境则明确跳过并提示）；ERT 覆盖 frontmatter 高亮/解析、项目根定位、JSON 列表/目标解析、fake command 调用参数与退出码处理；⑥ `docs/user/EMACS.md` 给出 `use-package`/`load-path` 安装片段、`auto-mode-alist` 绑定、建议键位、容器命令配置与 6 个核心动作的人工验收清单；不把 Emacs 装进 runtime/dev 镜像、不新增端口/服务 |
| P1-6 | CLI 全链路验收 + 文档/计划书校正 | `tests/cli.rs`、`src/tests.rs`、`docs/user/{QUICKSTART,CONTENT,CONFIG,DEPLOY,EMACS}.md`、`docs/PROJECT_PLAN.md`、`CHANGELOG.md` | 新增容器内 CLI 端到端用例：草稿创建 → `serve` 预览（HTTP 请求含草稿）→ `build` 发布产物不含草稿 → 改 `draft=false` → `build` → `verify` → `publish --dry-run` → `publish`（local-copy）→ 发布目录与 `dist/` 逐字节一致、digest 相同 → 篡改后发布失败且已发布目录不动；人工验收清单写入用户文档（含 Emacs 6 个核心动作）；计划书继续清理 UI 相关历史措辞（A11/SSE 等已被 A23 取代的条目归入历史/删除）；CHANGELOG 记入 `v0.7.0` 且默认 digest 不变 |

**P1-A 退出条件**：`scripts/env.sh test` 全绿（新增用例）；`scripts/env.sh ci` 全绿；人工 CLI 清单 6/6；`scripts/test_emacs.sh` / ERT 全绿（`emacs -Q`，零外部包）且 Emacs 6 个核心动作人工验收通过；默认 digest 不变；`release.sh --tag` 创建 `v0.7.0`。

---

## 4. P1-B 迭代 · `v0.8.0`「发布目标可用性（E7 产品化）」

**用户剧本**：复制 `examples/publish-targets.toml` 为 `publish-targets.toml` → 按配方配置目标命令 → 用环境变量提供凭据（只透传白名单）→ `markblog publish --target github-pages --dry-run` 看预检与摘要 → `markblog publish --target github-pages` 完成发布或得到可行动失败原因。

| ID | 任务 | 涉及文件 | 验收条件 |
| --- | --- | --- | --- |
| P1-7 | 示例注册表 + 3 份发布配方 | `examples/publish-targets.toml`、`examples/publishers/{github-pages,netlify,s3}.sh`、`docs/user/PUBLISH.md` | 覆盖 GitHub Pages（git 推送 `{dir}` 到 gh-pages 分支）、Netlify（`netlify deploy --prod --dir {dir}`）、S3 兼容存储（`aws s3 sync {dir} ...`）；只用现有 `command` 适配器与占位符；脚本支持无网络 dry-run；凭据只读环境变量；文档说明注册表不入库、环境变量命名与在容器命令行透传方式；测试断言示例注册表复制到临时工作区可过发现校验、脚本过 `bash -n` |
| P1-8 | 环境透传白名单与配方沙盒验收 | `scripts/markblog.sh`、`scripts/env.sh`、`tests/cli.rs`、`docs/user/PUBLISH.md` | `markblog` 封装只把 `MARKBLOG_*` 传入容器（不整包透传宿主机环境，测试用哨兵变量断言未被传入）；假 CLI 端到端测试断言占位符替换后的参数、`{dir}` 指向 verify 通过的候选目录、凭据只在子进程环境变量、响应/日志不含凭据、适配器失败退出码 1、verify 失败退出码 3 且适配器未调用；文档给出 GitHub Pages 测试仓库人工验收步骤（不要求 CI 联网/凭据） |
| P1-9 | P1 复盘与收口 `v0.8.0` | `Cargo.toml`、`CHANGELOG.md`、`docs/PROJECT_PLAN.md`、`docs/metrics/onboarding.md` | M1–M10 复测记录；更新计划书状态与修订 r11+；CHANGELOG 同名小节；`scripts/env.sh ci` 全绿；默认 digest 不变；`release.sh --tag` 创建 `v0.8.0`；基于真实需求证据给出 P2（E3–E6/E8）是否启动的建议 |

**P1-B 退出条件**：3 份配方与示例注册表可校验、假 CLI 端到端通过、白名单透传测试通过、文档完成、`v0.8.0` tag 创建。

---

## 5. 执行顺序与依赖

```
P0-0 ─▶ P0-1 ─▶ P0-2 ─▶ P0-3 ─▶ P0-4 ─▶ P0-6 ─▶ P0-7 ─▶ P0-8(v0.6.0)
          └────▶ P0-5（发布二进制 + OCI 镜像）──▶ P0-6
P0-8 ──▶ P1-1 ─▶ P1-2 ─▶ P1-3 ─▶ P1-4 ─▶ P1-5(Emacs) ─▶ P1-6 ─▶ v0.7.0
v0.7.0 ─▶ P1-7 ─▶ P1-8 ─▶ P1-9(v0.8.0)
```

- P0-0 是关键路径：先把控制面删干净、CLI 表面补齐、门禁重登记，再 Docker 化与分发。
- P0-5 发布工作流可在本地用容器先验，tag 推送后做一次真实触发验证。
- P1-2 与 P1-3 可并行；P1-4 依赖 `publish` 现状，可与 P1-3 并行；P1-5 依赖 P1-1 的 `validate`、P1-2 的 `config --json`、P1-4 的 `publish --dry-run`/`doctor --json`，可与 P1-3 后半并行；P1-6 依赖全部完成。

---

## 6. 非本计划范围（P2 / 不承诺）

- 控制面后端 API、网页 UI、浏览器界面、Docker Desktop/菜单/按钮类 GUI 入口（A23 明确移除）。
- E3–E6/E8 扩展点契约、扩展版本化、配置影响范围驱动缓存（原 M3 余项）——等 P1 复盘后有真实需求再做。
- 小团队协作能力：多用户、角色权限、审计日志、并发编辑（CRDT）。
- 第三方插件市场 / WASM 插件 / 云厂商 SDK / tokio / 数据库 / 前端 node 构建链 / 在线评论统计。
- SSE/WebSocket 日志（日志流/轮询随控制面一并移除）。
- Emacs 外部包生态/MELPA 发布、LSP、Emacs 内嵌浏览器或把 Emacs 装进运行时镜像（只提供仓库内单文件零依赖包）。

---

## 7. 风险与应对（本计划新增）

| 风险 | 影响 | 应对 |
| --- | --- | --- |
| 删除控制面后功能缺口/回归 | 旧 API 测试失效、配置/内容写路径丢失 | P0-0 以 CLI 等价命令逐项补齐（`config set`/`list`/`show`/`delete`/`publish`/`doctor`），复用同一 schema/`Post::validate`/原子提交；默认 digest 断言不放宽；CHANGELOG 的 `Removed` 明示破坏性变更（0.x 允许） |
| 移除 `ui-overrides.json` 与任务模型引发测试/文档大面积改动 | 门禁计数、计划书漂移 | 按 A16 同步注册表/两入口/测试/计划书；`G-CLI-SURFACE` 断言无控制面残留；`G-DOCS` 防文档漂移 |
| 用户未装 Docker / Compose 版本过旧 | 无法运行 | 前置条件唯一写为「Docker Engine + Compose v2」；QUICKSTART 首步 `docker compose version` 自检；Quickstart 全部命令可直接用 `docker compose run --rm cli ...`，薄封装仅作便利 |
| 容器内文件属 root，宿主机无法编辑 | 内容工作区权限错误 | 镜像内非 root；Linux 下 compose 支持 UID/GID 映射；验收在 Linux 专门检查文件归属 |
| 缓存卷越积越大 / 残留容器 | 磁盘占用 | `env.sh status` 显示占用；`test`/`build` 一律 `--rm`；`clean` 删镜像保留缓存卷，`purge` 清卷；`env_smoke.sh` 断言无残留容器 |
| 凭据被灌进容器环境或镜像层 | 泄露 | 封装脚本只透传 `MARKBLOG_*` 白名单（P1-8 用哨兵变量测试）；镜像不 COPY 宿主凭据；不写 ARG；响应/错误脱敏 |
| 发布工作流凭据/权限处理不当 | 供应链或泄露风险 | 仅用 GitHub 官方 runner 与 `GITHUB_TOKEN`，不引入第三方 action；产物带 SHA256；凭据永不进仓库/日志 |
| 图片上传安全面 | 路径穿越、超大文件、XSS | 目录与扩展名白名单（禁 svg）、大小上限、原子写；测试覆盖 |
| CLI 可发现性差 | 用户不会用/记不住命令 | `help` 按场景分组、每个命令带示例；`doctor` 诊断；`--json` 统一单行结构化输出；文档命令表由 `G-CLI-SURFACE`/`G-DOCS` 守住与 `usage()` 一致 |
| Emacs 命令阻塞编辑器 / 容器输出干扰 | 编辑体验变差 | 长任务用异步进程/`compile` 缓冲区，预览服务单独进程可停止；JSON 解析与退出码统一封装；`emacs -Q -Q` 下 ERT 回归；兼容在原有 markdown-mode 配置上叠加（minor mode） |
| Emacs 依赖外部包或不同版本行为差异 | 无法做到零安装适配 | 单文件只用内置功能并声明最低版本（建议 28+）；`transient` 不可用时退回 `completing-read`；测试在 `emacs -Q` 跑；不用 `json-read` 之外的非内置库 |
| 范围膨胀（顺手做 E3–E8/恢复 UI） | 拖慢核心闭环 | 每轮开工对照 §6；新增范围必须改本计划并留修订记录 |
| 文档再次漂移 | 上手与信任受损 | `G-DOCS` 进 CI 门禁注册表（A16 四方一致） |

---

## 8. 变更控制

- 本文件随每个版本发布更新状态与验收读数；版本路线调整写回 `docs/PROJECT_PLAN.md` 修订记录与 §7；A23 在 P0 执行时写入 ADR 表并标注被取代条款。
- 每个迭代开工前：确认上一迭代退出条件全部满足；把本迭代任务拆成待办并逐项勾选。
- 每个迭代收口：在容器内执行 `scripts/env.sh ci`、更新 `CHANGELOG.md`、刷新 `docs/PROJECT_PLAN.md` §8.1 测试/门禁统计、执行 `scripts/release.sh --tag`。
- **统一入口**：`scripts/env.sh test`（单测）、`scripts/env.sh ci`（全流水线）、`scripts/env.sh clean`（用完只留缓存）；`scripts/ci.sh` 在容器内运行，保持既有门禁链与 A16 四方一致；`markblog` 产品命令一律通过一次性容器或发布二进制执行。

---

## 9. 大数据量 Backlog（暂不实施，按数据触发）

已实施（v0.7.x 后续）：
- 标签云按篇数排序（`tag_page_size > 0` 时）、标签分页（`/tags/<tag>.html` + `/tags/<tag>/page/N.html`）、
  按年归档（`/archive/` 索引 + `/archive/YYYY/`，年内超过 `page_size` 再分页），sitemap 同步；
- 搜索索引每篇摘录字符数可配（`search_excerpt_chars`，推荐 200；默认 600 保持旧 digest 兼容）。

暂不实施、以后文章量庞大时再处理（记录在案）：
- 内容组织：frontmatter 可选 `series`、系列索引页与上一篇/下一篇导航；
- 内容检索：`markblog list --tag/--year/--draft/--limit/--offset` 过滤，`markblog search <query>` CLI；
- 搜索索引分片（按年/标签拆分、按需加载正文），当前单文件精简索引可支撑数百到上千篇；
- 500/1000 篇基准测试（`build` / `verify` / 单篇增量耗时），根据数据决定是否做文章级增量缓存；
- 大站点静态资源复制优化（未变化 `static/` 文件复用旧产物硬链接/跳过复制，保持 staging→原子提交）；
- 图片处理：压缩/响应式/懒加载提示与 GitHub Pages 1GB 站点/100GB 流量限制说明；
- sitemap 达到 50k URL 上限时的分片方案（`sitemap-index.xml`）；
- 标签/归档导航仅在数据规模需要时再考虑进一步交互增强（如按年份+标签组合筛选）。
