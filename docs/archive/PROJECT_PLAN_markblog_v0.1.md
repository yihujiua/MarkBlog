# markblog 项目计划书（v0.1.0 代码资产版 · 已归档）

> **归档说明**：本文件描述 `v0.1.0` 已实现的代码资产盘点与当时的治理规则，作为历史基线单独保存，
> **不再作为产品路线依据**。现行产品计划书见 [`../PROJECT_PLAN.md`](../PROJECT_PLAN.md)。
> 归档日期 2026-12-23；归档时的代码基线 tag 仍为 `v0.1.0`，本文件内容未被修改。

> 一份代码资产要成为工程资产，差的不是功能，是**可追溯性**。
> 本计划书回答三个问题：做过什么、凭什么说它做完了、以后改动如何不失控。

---

## 0. 文档控制

| 项 | 值 |
| --- | --- |
| 文档名称 | markblog 项目计划书 |
| 文档版本 | **v1.0** |
| 状态 | 已批准（基线版） |
| 编制日期 | 2026-12-23 |
| 适用代码基线 | `v0.1.0`（tag） |
| 事实来源效力顺序 | `Cargo.toml` > git tag > `CHANGELOG.md` > 本计划书 > `README.md` |
| 维护责任 | 项目维护者（单人） |
| 复核触发 | 版本号递增、架构边界变更、新增/关闭一个里程碑 |

### 修订记录

| 版本 | 日期 | 变更 | 依据 |
| --- | --- | --- | --- |
| v1.0 | 2026-12-23 | 首版。固化架构边界、资产盘点、验收基线、版本控制策略与风险登记册 | 十项修复 + P2 三项完成，`cargo test` 18/18，自用验收通过 |

### 本计划书的效力边界

- 本文件**定义治理规则与验收口径**，不替代 `README.md`（操作手册）、`CHANGELOG.md`（版本历史）或源码（实现事实）。
- 文中所有数字来自 2026-12-23 实测，若与后续实测冲突，以实测为准并触发一次文档修订。
- **不虚构日历排期与人力估算**。里程碑以"触发条件 + 验收条件"定义，而非日期；这是单人项目的诚实做法。

---

## 1. 项目定位与立项依据

### 1.1 问题陈述

个人/小团队写博客时，常规方案（动态 CMS、带后台的静态生成器、重型框架）把大量复杂度投在**本可不存在**的组件上：数据库、会话、认证、缓存失效、模板语言里的业务逻辑。这些组件带来的故障面远大于其内容产出价值。

**核心判断**：博客系统的输出是一组静态字节。既然输出是静态的，状态就不该存在于运行时。

### 1.2 目标（可度量）

| ID | 目标 | 度量口径 | 当前值 |
| --- | --- | --- | --- |
| G1 | 单向数据流，三层无状态 | 服务层不持有跨请求状态；`build` 为相同输入的纯函数 | 达成 |
| G2 | 依赖最小化 | 外部 crate 数 ≤ 3，且全部落在叶子模块 | 3（`pulldown-cmark` / `serde` / `toml`） |
| G3 | 坏输入不污染产物 | fail fast + 原子提交；校验失败时 `dist/` 逐字节不变 | 达成（sha256 清单比对） |
| G4 | 产物身份可判定 | `build` 与 `verify` 输出同一 `digest`，机器可断言 | 达成（跨语言与 Python hashlib 一致） |
| G5 | 可无人值守进 CI | 退出码 + 单行 JSON 报告 + 可复现命令 | 达成（`scripts/ci.sh` 全绿） |
| G6 | 可自用 | 从写文章到上线 ≤ 4 条命令，无隐藏手工步骤 | 达成（见 §9.2） |
| G7 | 改动可追溯、可回滚 | git 历史、语义化版本 tag、崩溃可恢复 | **本轮补齐**（§6） |

### 1.3 非目标 / 架构边界（明确不做）

以下项不是"暂缓"，是**边界**。每加一项，G1 就少一条：

数据库、在线后台、登录/会话、async runtime、SSR 框架、带逻辑的模板引擎、评论区、站内统计、评论托管服务。

判据：任何提案若要求"服务层记住上一次请求"或"模板里写分支循环"，默认拒绝；要接受，必须先修改本计划书 §3 并留一条 ADR。

### 1.4 环境约束（会影响新人和 CI）

- 本机 Windows 11，**无 VS Build Tools / MinGW gcc**，使用 `stable-x86_64-pc-windows-gnu`，其自带 `rust-lld` 与自包含 CRT 即可链接。
- **禁止**用 `~/.cargo/config.toml` 覆盖 linker 或混入 MSYS2 导入库：混 CRT 版本会让所有 build script 启动时 `0xc00000fd` 栈溢出。缺 CRT 反而无事，混 CRT 才危险。
- 标准库无跨平台时区 API，本地日历日由 `blog.toml` 的 `utc_offset`（默认 `+08:00`）固定。
- `pulldown-cmark` 默认放行原始 HTML，单人博客可接受；多作者场景需重新评估 XSS 面。

---

## 2. 交付范围与资产盘点

### 2.1 代码资产（2,110 行 Rust，10 个模块）

| 模块 | 行数 | 职责 | 层 | 外部依赖 |
| --- | ---: | --- | --- | --- |
| `src/build.rs` | 587 | 主编排：读输入 → 计算 artifacts → 写 staging → 门禁 → 原子提交 → 报告 | 构建层 | — |
| `src/util.rs` | 302 | 叶子工具：ASCII slug、`json_str`、日期/校验、RFC 822、手写 SHA-256、`digest_dir` | 叶子 | — |
| `src/post.rs` | 242 | frontmatter 解析、Markdown→HTML、纯文本提取、校验、URL | 叶子 | `pulldown-cmark`, `serde`, `toml` |
| `src/verify.rs` | 226 | 发布门禁：必需文件、站内链接、本地地址残留、manifest/digest 一致性 | 构建层 | — |
| `src/serve.rs` | 177 | `std::net` 静态服务、路径白名单、请求锁、预览重建 | 服务层 | — |
| `src/tests.rs` | 166 | 纯函数单测（11 项） | 测试 | — |
| `src/main.rs` | 153 | CLI 解析、命令分发、`new`、报告输出 | 入口 | — |
| `src/config.rs` | 94 | `blog.toml` 加载、校验、`base_path()`、`is_local_base()` | 叶子 | `serde`, `toml` |
| `src/i18n.rs` | 89 | `i18n/<lang>.toml` 加载与回退、`tfill` 注入 | 叶子 | `toml` |
| `src/template.rs` | 74 | 严格 `{{key}}` 插值（缺 key 报错）、模板/主题逐文件回退、内容指纹 | 叶子 | — |

依赖方向单向向下；叶子模块不知道 `build.rs` 存在。唯一回边 `serve → build` 只在开发预览态存在，生产部署时消失。

### 2.2 内容与配置资产

- `posts/` 3 篇（2 正式 + 1 草稿），`templates/` 5 个，`static/` 2 个（含 `search.js`）。
- `themes/compact/` 示例主题（覆盖 `base.html` 与 `style.css`，其余逐文件回退根目录）。
- `i18n/zh-CN.toml` / `i18n/en.toml`。
- `blog.toml`、`Cargo.toml`、`Cargo.lock`（**必须入库**，可复现依赖的锚点）。

### 2.3 工程资产

| 文件 | 作用 |
| --- | --- |
| `.github/workflows/ci.yml` | test → build 候选 → verify 目标目录 → digest 身份断言 → 上传 artifact |
| `scripts/ci.sh` | CI 的本地等价流水线（`BASE_URL` 可覆盖） |
| `scripts/release.sh` | **本轮新增**：版本一致性 + 工作区干净 + CI 通过的 tag 门禁 |
| `tests/cli.rs` | 7 个 CLI 集成测试 |
| `README.md` | 操作手册、配置、onboarding、已知约束 |
| `CHANGELOG.md` | **本轮新增**：版本历史与验证基线 |
| `.gitignore` / `.gitattributes` | **本轮新增**：入库边界与换行一致性 |
| `docs/PROJECT_PLAN.md` | 本文件 |

### 2.4 产物（生成物，永不入库）

`dist/`（上线态）、`preview/`（预览态，含草稿）、`*.tmp` / `*.old`（提交中间态）、`.markblog-cache-*.json`、`build-report.json` / `verify-report.json`。

---

## 3. 架构设计

### 3.1 三层无状态

```
posts/*.md + templates/ + static/ + themes/ + i18n/ + blog.toml   (内容层：纯文本)
                    ↓ build（纯函数，计算 / 提交分离）
dist/ 或 preview/   (产物层：HTML / RSS / sitemap / 搜索索引 / manifest)
                    ↓ serve 或任意静态托管（服务层：只读文件）
```

三层均不持有跨请求状态，认证、会话、连接池、缓存失效整类问题不是被解决的，是从架构里删掉的。代价只有一个：发布必须跑一次 `build`——而这恰好让产物可扔到任意静态托管。

### 3.2 关键决定（ADR 摘要）

| # | 决定 | 为什么 | 若推翻的代价 |
| --- | --- | --- | --- |
| A1 | 内容即接口：Markdown + TOML frontmatter | 可 diff / grep / 换语言重新解析 | 引入后台即引入状态 |
| A2 | 模板无逻辑，只做 `{{key}}` 严格插值 | 逻辑与表现的边界是硬的；缺 key 直接报错而非静默忽略 | 模板里写业务，测试不可覆盖 |
| A3 | 边界处转义：`esc()` 与 `Component::Normal` 白名单 | 安全在层边界解决，不是散落补丁 | XSS 与路径穿越 |
| A4 | 计算/提交分离 + staging + 崩溃恢复 | 渲染期报错也不留半截站点 | 发布中途失败 → 站点归零 |
| A5 | `digest` = 除 manifest 外全部产物按相对路径排序的 SHA-256 | 机器可判定"部署的就是验过的那份" | 身份断链无法检出 |
| A6 | 增量缓存粒度是**整次构建**，非单篇文章 | 构建是纯函数，所有产物依赖全量文章集 | 缓存失效逻辑爆炸 |
| A7 | `preview/` 与 `dist/` 目录隔离 | 预览含草稿且为本地 base_url，不能混用 | 草稿误上线、观测被污染 |
| A8 | 校验前移到产生问题的那一层 | 在产物上做启发式扫描分不清"模板残留"和"合法内容" | `{{key}}` / `localhost` 误报已各踩一次 |

### 3.3 数据契约（改动即需递增版本）

| 契约 | 定义 | 消费者 |
| --- | --- | --- |
| frontmatter | `title` 必填；`date` 为真实 `YYYY-MM-DD`；`tags` 非空；`draft` 布尔；slug/tag 走 `ascii_slug` | `post.rs` |
| `blog.toml` | `title`/`description`/`author`/`base_url`/`language`/`page_size`/`theme`/`utc_offset` | `config.rs` |
| 构建报告 | 单行 JSON，含 `digest`、`posts`、`tags`、`files`、`base_url` | CI / 人 |
| 校验报告 | 单行 JSON：`ok`/`files`/`links`/`digest`/`issues`/`warnings` | CI / 人 |
| `digest` | 除 `manifest.json` 外全部产物按相对路径排序，依次写入 `路径\0长度(8字节大端)\0内容\0` 的 SHA-256 | `verify` / CI 断言 |
| 退出码 | 成功 0；任何校验/校验失败 1 | CI |

---

## 4. 已完成迭代与验收基线

| 阶段 | 内容 | 验收口径（实测） |
| --- | --- | --- |
| 基础 | 三层架构、Markdown 渲染、标签页、RSS/sitemap、serve | 编译零警告；HTTP 200/404 与路径穿越拦截通过 |
| P0 | 原子构建、`--base-url`、frontmatter fail fast、ASCII slug | 坏输入 `exit=1`，`dist/` sha256 逐字节不变；四类坏输入报错带完整路径 |
| P1 | 构建期搜索索引、`verify` 门禁、归档与分页 | 15 文件/106 链接；`{{key}}` 误报修正为严格 `fill` |
| P2 + 十项修复 | 崩溃恢复、严格校验、RFC 822、SHA-256 指纹、serve 解耦、增量构建、主题/i18n、18 个测试、CI、README | `cargo test` 18/18；跨语言 digest 一致；`scripts/ci.sh` 全绿 |
| 自用验收 | `utc_offset` 修复、`base_path` 子路径部署修复 | 根域名与 `https://example.com/blog` 两种产物均 `ok:true`，无前缀站内链接 0 条 |
| **版本治理（本轮）** | git 仓库、`.gitignore`/`.gitattributes`、`CHANGELOG`、`release.sh`、本计划书 | §7.4 与 §6.8 的机器判定 |

**当前基线（`v0.1.0`）**：`cargo test` 18/18（11 单测 + 7 CLI）；上线态 `dist` 16 文件 / 106 站内链接 / `digest d06d4ef239722d21bcd99c931e82f8cc8f76a34025e6cd00f129b218397294c2`（`--base-url https://example.com`）；18 条 HTTP 路由全绿，`/nope.html` 与 `/../blog.toml` 仍 404。

---

## 5. WBS 与里程碑

### 5.1 工作分解：已完成 vs 候选池

**已完成（不再排期）**：内容/构建/服务三层、命令集、门禁、指纹、增量、主题/i18n、测试、CI、文档、版本控制。

**候选池（按层归属，未承诺）**：

| ID | 候选 | 层 | 判据 |
| --- | --- | --- | --- |
| W1 | 部署自动化（把 `build + verify` 接进托管商流程） | 交付层 | 仅当"改错别字再上线"的回路被认为麻烦时启动 |
| W2 | 文章质量检查（摘要长度、标签数、外链） | 独立质量层 | 见 §7.3，不得塞进 `verify` |
| W3 | 关闭原始 HTML 放行 | `post.rs` | 仅当出现多作者 |
| W4 | 预览进程常驻与否的取舍 | 服务层 | 目录隔离后已无正确性影响，纯体验问题 |
| W5 | 主题/i18n 扩充 | 内容层 | 按需，无需排期 |

**明确不排期**：数据库、后台、async runtime、带逻辑模板、增量构建的单篇化、评论与统计（§1.3）。

### 5.2 里程碑定义（条件驱动）

| 里程碑 | 触发条件 | 验收条件 |
| --- | --- | --- |
| M0 可自用（**已达成**） | 三层 + 门禁 + CI + 文档就绪 | §9.2 四步回路可走通，`verify` `ok:true` |
| M1 可追溯（**本轮达成**） | 决定纳入版本控制 | `git log` 有基线 commit、`v0.1.0` 附注 tag、`git status` 干净、三处版本一致 |
| M2 升级回路 | 判定"改稿再上线"过于繁琐 | W1 完成且部署前 verify 仍是最后一道门 |
| M3 v1.0.0 | 满足 §6.1 晋升条件 | `release.sh --tag` 通过，CHANGELOG 有 `[1.0.0]` |

### 5.3 下一迭代的优先级判据

排序不用"技术趣味"，用两项：**是否消除一类静默错误** × **是否守住 §1.3 边界**。W1 不消除静默错误（只省手工步骤），W2 消除一类静默错误但归属需先想清（§7.3）。若只做一件，做 W2 的**分层设计**，而非直接实现。

---

## 6. 版本控制策略

> 版本控制不是"把文件放进 git"，是**让任何一次交付都能回答：这是哪份内容、由哪次改动产生、能不能退回去**。

### 6.1 版本号与事实来源

- 遵循语义化版本 2.0.0。唯一事实来源是 `Cargo.toml` 的 `version`，tag 必须为 `v<version>` 的**附注 tag**，`CHANGELOG.md` 必须有 `## [<version>]` 小节。
- 当前 `0.1.0`。`0.x` 的含义写死在契约里：CLI 参数、`blog.toml` 字段、产物结构仍可能调整；调整时递增次版本号并在 `Changed`/`Removed` 显式记录。
- **晋升 `1.0.0` 的条件**（全部满足）：CLI 与配置字段冻结一个完整迭代无破坏性变更；产物 digest 契约稳定；CI 至少连续覆盖一次真实线上部署；`CHANGELOG` 无未闭环的 `Known limitations` 高危项。
- 递增规则：新增/修正功能 → 次版本或修订号；改动 §3.3 数据契约 → 次版本；破坏 CLI/配置/产物结构 → 次版本（0.x）或主版本（1.x 后）。

### 6.2 分支模型

单人维护，采用 **trunk-based**：`main` 始终可发布。改动直接提交到 `main`；仅当改动跨模块、需要中途验收时，开短生命周期分支 `feat/<slug>` 或 `fix/<slug>`，合并后删除。不设长期 `develop`，不设 release 分支——发布用 tag 标识，不用分支。

### 6.3 提交规范

Conventional Commits 子集：`<type>: <简短祈使句>`，`type` ∈ `feat` / `fix` / `refactor` / `test` / `docs` / `chore` / `ci`。

粒度要求：**一次提交 = 一个可独立回滚的决定**；校验失败时的修复不单独成提交（并入触发它的改动）。提交前必须 `cargo test` 通过。禁止把 `dist/`、`preview/`、缓存、CI 报告带进提交（由 `.gitignore` 兜底）。

### 6.4 tag 与发布流程

`scripts/release.sh` 把四道门做成机器判定，任一不过即 `exit 1`：

1. 从 `Cargo.toml` 读版本，确认 `CHANGELOG.md` 有同名小节（防版本历史断链）。
2. `git status --porcelain` 为空（防 tag 指向与工作树不同的内容）。
3. 目标 tag 未被占用（防重复发布）。
4. `bash scripts/ci.sh` 全绿（测试 + 构建候选 + 部署前校验 + digest 身份断言）。

通过后默认只打印下一步；`--tag` 才创建附注 tag，**不 push、不部署**。push 与部署是显式的外部动作，由人决定。

**关键顺序**：CI 里的 `verify` 必须在上传动作**之前**对"即将上传的那份目录"再跑一次。门禁管"造得对不对"，部署前 verify 管"传的是不是它"——前者校验内容，后者校验身份，不重复。

### 6.5 入库边界

| 必须入库 | 永不入库 |
| --- | --- |
| `src/`、`tests/`、`templates/`、`static/`、`themes/`、`i18n/`、`posts/`、`docs/` | `target/`、`dist*/`、`preview*/` |
| `Cargo.toml`、**`Cargo.lock`**、`blog.toml` | `.markblog-cache-*.json`、`build-report.json`、`verify-report.json` |
| `.gitignore`、`.gitattributes`、`CHANGELOG.md`、`README.md` | 编辑器/系统文件、二进制临时产物 |
| `.github/`、`scripts/`、本计划书 | 任何含凭据或本机绝对路径的文件 |

`Cargo.lock` 入库是 G4「可复现」的前提；`.gitattributes` 统一 LF 是必要条件而非洁癖——换行漂移会让 `digest` 在无内容改动时变化，直接破坏可复现性。

### 6.6 回滚与恢复（双层）

- **代码层**：`git revert <commit>` 或切到 `v<version>` tag 重新构建；tag 是附注 tag，含发布说明与版本依据。
- **产物层**：原子提交序列 `out → out.old → staging → out`，失败回滚；进程在中间态被杀时，下次 `commit` 检测到"目标不存在但备份存在"会**先恢复备份再继续**，不会删掉唯一旧产物。
- 两层不可互相替代：代码回滚解决"逻辑错了"，产物恢复解决"发布过程断了"。

### 6.7 本机提交身份

全局 git 未设置 `user.name` / `user.email`，因此在本仓库设置**仓库级**身份，不污染用户全局配置。若需改为真实身份，用 `git config --local user.name/user.email` 覆盖即可（历史提交不受影响）。

---

## 7. 质量与验收体系

### 7.1 测试现状（18/18）

| 类型 | 数量 | 覆盖 |
| --- | ---: | --- |
| 纯函数单测 `src/tests.rs` | 11 | `is_valid_date` / `ascii_slug` / `json_str` / `sha256_hex`（含 55/56/64 字节 padding 边界）/ `rfc822_date` / `fill` / `resolve` / `digest_dir` / `base_path` |
| CLI 集成 `tests/cli.rs` | 7 | digest 一致、增量命中/失效、坏输入不动 `dist`、崩溃恢复、主题/i18n 切换、严格模式、子路径前缀 |

### 7.2 三道门禁（写时 / 构建时 / 部署时）

| 时机 | 机制 | 防什么 |
| --- | --- | --- |
| 写时 | `Post::validate` fail fast、`template::fill` 严格模式、`Config` 字段校验 | 坏内容与模板漏填进入管线 |
| 构建时 | 产物写 staging 后 `verify::check`，不过不 commit | 造出不合格产物并覆盖好产物 |
| 部署时 | `verify` 对目标目录 + `digest` 与 `build` 报告一致性断言 | 身份断链：选错目录、草稿误带、传输损坏、"验的是 A 传的是 B" |

### 7.3 三类检查必须分层（回答上一轮遗留问题）

| 类别 | 归属 | 例子 | 为何 |
| --- | --- | --- | --- |
| **身份** | `verify`（产物字节） | digest、manifest、本地地址残留、链接存在性 | 只能对最终字节判定 |
| **内容合规** | `Post::validate`（写入时） | title 缺失、日期非法、slug 冲突、标签冲突 | 在产生处判定，报错可带文件路径 |
| **内容质量** | **独立质量层**（W2） | 摘要长度、标签数量、外链死链 | 是策略/偏好，不是正确性 |

若把"摘要长度"塞进 `verify`，会重演 `{{key}}` 与 `localhost` 两次误报的病根：**在产物上做启发式扫描，分不清规则违反与合法内容**。质量规则应作用于结构化输入（`Post`），输出为独立报告，且允许 `--no-strict` 之外单独的豁免机制。

### 7.4 验收口径清单（可复现命令）

```bash
export PATH="/c/Users/binglinli/.cargo/bin:$PATH"
cd markblog
cargo +stable-x86_64-pc-windows-gnu build        # 零警告
cargo +stable-x86_64-pc-windows-gnu test         # 18/18
bash scripts/ci.sh                               # CI 全绿
cargo +stable-x86_64-pc-windows-gnu run -- build --base-url https://example.com --json
cargo +stable-x86_64-pc-windows-gnu run -- verify --base-url https://example.com
bash scripts/release.sh                          # 版本一致性 + 工作区干净 + CI
```

附加判定：坏输入后 `dist/` sha256 清单逐字节不变；`grep -r localhost dist/` 为 0；子路径构建时无前缀站内链接为 0 条；SHA-256 与 Python `hashlib` 交叉验证一致。

### 7.5 CI 编排

`push` / `pull_request` / `workflow_dispatch` 触发 → `cargo test` → `build --base-url https://example.com --json` → 对 `dist/` 跑 `verify` → Python 断言 `build.digest == verify.digest` → 上传 `dist/` artifact。`scripts/ci.sh` 是本地等价实现，保证"CI 里能过的，本机也能过"。

---

## 8. 风险登记册

| ID | 风险 | 概率 | 影响 | 缓解 | 触发信号 |
| --- | --- | --- | --- | --- | --- |
| R1 | GNU 工具链/CRT 混用坑，新人第一天卡住 | 中 | 高 | README onboarding 写明；禁止覆盖 linker；`Cargo.lock` 入库 | build script `0xc00000fd` |
| R2 | 忘记 `--base-url`，上线全是死链 | 中 | 高 | `verify` 默认严格，本地地址残留 `exit=1`；CI 用真实域名构建 | `issues` 出现本地地址 |
| R3 | `preview/` 被误当发布产物 | 中 | 高 | 目录隔离 + `.gitignore` + README 显式警告 | 草稿页出现在上线目录 |
| R4 | 换行/工具链差异导致 digest 漂移 | 低 | 中 | `.gitattributes` 统一 LF；缓存指纹含二进制 mtime；跨语言交叉验证 | 无内容改动但 digest 变化 |
| R5 | 原始 HTML 放行带来 XSS（多作者时） | 低（单人） | 高 | 登记为已知约束；多作者时启动 W3 | 作者数 > 1 |
| R6 | 产物被手动改动/传输损坏 | 低 | 中 | `manifest.json` 记 digest，`verify` 比对 | issues 出现 manifest 不符 |
| R7 | 版本号、tag、CHANGELOG 三者漂移 | 中 | 中 | `scripts/release.sh` 一致性门禁 | release 检查 FAIL |
| R8 | 启发式扫描造成误报，反过来削弱门禁可信度 | 中 | 中 | §7.3 分层；校验前移到产生处；检查收窄到生成产物 | 合法内容被判 issue |
| R9 | 架构边界被"顺手加个小功能"侵蚀 | 中 | 高 | §1.3 书面化；改动需改计划书并留 ADR | 服务层出现状态 / 模板出现逻辑 |

**R9 是唯一无法用机器判定的风险**，只能靠治理规则。把它写进计划书而不是留在对话里，正是本轮的目的。

---

## 9. 运维与自用手册

### 9.1 发布 SOP

1. 改完内容 → `cargo test`；提交（§6.3 规范）。
2. `bash scripts/release.sh` 检查版本一致性与工作区；需要发版则递增 `Cargo.toml` 版本、写 `CHANGELOG` 小节、`--tag`。
3. `build --base-url <真实域名>` 生成 `dist/`。
4. **部署前**对即将上传的那份目录再跑一次 `verify --base-url <真实域名>`。
5. 上传整个 `dist/`；`preview/` 不上传。

### 9.2 日常写作回路（G6 达标）

```bash
./target/debug/markblog.exe new my-post        # 1. 新建草稿（把 draft 改 false 即发布）
./target/debug/markblog.exe serve --port 8099  # 2. 预览，改完刷新
./target/debug/markblog.exe build --base-url https://你的地址   # 3. 生成 dist/
./target/debug/markblog.exe verify --base-url https://你的地址  # 4. 上线前校验
# 把 dist/ 交给任意静态托管
```

`serve` 只是把第 2 步自动化：增量构建在输入未变时近零成本短路，且产物写入 `preview/`，不干扰 `dist/`。不常驻进程也能工作（构建一次后用任何静态服务器打开 `dist/`）。

### 9.3 故障处置

| 现象 | 处置 |
| --- | --- |
| `build` 失败且 `dist/` 完好 | 按报错路径修 frontmatter/模板；产物未被动过，无需回滚 |
| 出现 `dist.old` / `dist.tmp` 残留 | 跑一次成功构建会自动清理；或 `markblog clean` |
| digest 与 CI 报告不符 | 停掉可能写产物的进程 → 重新 `build --base-url` → `verify`；仍不符查 `manifest.json` |
| 需要退回上一版内容 | `git checkout v0.1.0` 后重新构建，或 `git revert` 后走 §9.1 |

---

## 10. 决策记录（ADR 摘要）

完整决策表见 §3.2。三条最容易被后来人推翻、因此在此重申：

- **A5 digest 用标准库手写 SHA-256，不引 `sha2`**：要可信身份就得是确定性加密哈希；`DefaultHasher` 跨版本不稳定，引依赖会破 G2。手写 60 行是同时满足两者的唯一解。
- **A6 增量缓存粒度是整次构建**：按单篇文章跳过收益有限，却会让缓存失效逻辑炸开。
- **A8 校验前移**：`{{key}}` 误报与 `localhost` 误报共同证明，在产物上做启发式扫描必然失败。检查归属由"问题在哪一层产生"决定，而非"在哪一层最容易扫到"。

---

## 附录 A · 命令速查

| 命令 | 说明 |
| --- | --- |
| `new <slug>` | 新建草稿；文件名 ASCII 化，标题保留原文 |
| `build` | 构建到 `dist/`，默认增量；`--drafts` 含草稿、`--no-incremental` 强制全量 |
| `build --base-url <url>` | 覆盖站点地址（上线必传，可带子路径） |
| `build --out-dir <name>` / `--json` | 产物目录名 / 单行结构化报告 |
| `serve --port <n>` | 本地预览，写 `preview/`，不覆盖 `dist/` |
| `verify [--base-url <url>] [--dir <name>]` | 默认严格，输出单行 JSON；`--no-strict` 允许本地地址 |
| `clean` | 删除产物、暂存/备份目录与增量缓存 |
| `bash scripts/ci.sh` / `scripts/release.sh` | 本地 CI / 发布门禁 |

## 附录 B · 实测基线速查（2026-12-23）

- Rust 源码 2,110 行 / 10 模块；外部依赖 3 个；测试 18/18；入库文件 36 个（主分支 `main`，基线 tag `v0.1.0` 为附注 tag）。
- 上线态 `dist`：16 文件 / 106 站内链接 / `digest d06d4ef2…`。
- 18 条 HTTP 路由全绿，`/nope.html`、`/../blog.toml` 404。
- 工具链 `stable-x86_64-pc-windows-gnu`；git 2.55.0.windows.3；基线 tag `v0.1.0`。
