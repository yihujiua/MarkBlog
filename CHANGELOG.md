# Changelog

本项目遵循 [语义化版本 2.0.0](https://semver.org/lang/zh-CN/) 与 Keep a Changelog 格式。
版本号以 `Cargo.toml` 的 `version` 为唯一事实来源，发布 tag 必须为 `v<version>`（附注 tag），
且 `CHANGELOG.md` 中存在同名小节。三者一致性由 `scripts/release.sh` 强制检查。

当前处于 `0.x`：CLI 参数、`blog.toml` 字段与产物结构仍可能调整，调整时按 SemVer 规则递增次版本号，
并在本文件 `Changed` / `Removed` 中显式记录。晋升 `1.0.0` 的条件见 `docs/PROJECT_PLAN.md` §7.3。

---

## [Unreleased]

### Added

- 字体：console 主题自托管 **Syne**（SIL OFL，Latin 子集可变字重 600–800，`static/fonts/syne-latin-variable.woff2`，
  34KB + `static/fonts/OFL-Syne.txt` 许可）；`@font-face` 限定 Latin `unicode-range` 并使用 `font-display: swap`，
  中文继续回退系统字体（不加载 CJK Web Font）；console base 预加载 woff2；`scaffold` 新增 `BINARY_FILES` 用
  `include_bytes!` 内嵌字体并逐字节校验；新增回归 `syne_font_is_self_hosted_for_console`。
- markblog 图标系统与首页视觉升级：新增 `static/icons.svg` SVG sprite（导航、搜索、昼夜、终端、Docker、
  verify 盾牌、Git 发布、主题、i18n、双语、Emacs 编辑器、文档等 18 个 24×24 线性图标）与 `static/favicon.svg`；
  四个主题统一改用 sprite 图标并挂 favicon；console 首页升级为 Hero 双栏（左侧标题/简介/CTA/统计，右侧纯 HTML/CSS
  构建管线终端卡片）+ 6 张核心能力 Feature Grid + 文章卡片网格（卡片箭头 CTA）；品牌 mark 图形替换 MB 文本；
  `init` 内嵌新图标资源；新增回归 `console_home_visual_icons_and_favicon`。
- 代码块语法高亮与一键复制：新增 `static/code.js`（纯原生 tokenizer + DOM 文本节点渲染，零 CDN/外部库、无 innerHTML 注入），
  支持 bash/sh、rust、toml、elisp、markdown、json/js/python；代码块左上角显示语言名，右上角「复制」按钮
  （`navigator.clipboard` + `execCommand` 回退，已复制/复制失败反馈）；所有主题加入对应 token 配色与按钮样式，
  四个 base 模板加载 `code.js?v={{asset_version}}`，`init` 脚手架内嵌；新增回归 `code_highlight_and_copy_assets_present`。
- 全天候昼夜主题（console 主题）：新增 `static/theme.js`，默认按本地时间自动（06:00–18:00 白天，其余夜晚），
  右上角图标按钮循环 `自动 → 白天 → 夜晚`，选择存 `localStorage`（key `markblog-theme`）；console CSS 提供
  浅色/深色两套 CSS 变量与阅读面板配色；所有主题导航、搜索框加内联 SVG 图标（无外链/CDN）。
- 文章 TOC 与滚动高亮：新增配置 `toc = "off" | "on"`（默认 `off` 保持旧 digest；仓库与 `init` 开启），
  构建期给 `h2`/`h3` 注入稳定 id 并生成 `<aside class="toc">`，新增 `static/toc.js` 根据阅读位置高亮当前章节
  （`active` + `aria-current="location"`，长目录自动滚动可见）；桌面右侧 sticky 侧栏、窄屏折叠置于正文上方；
  所有主题文章模板用 `post-layout` 包装并保留语言切换；新增回归
  `toc_generates_heading_ids_and_scrollspy_assets` 与 `day_night_theme_icons_and_toggle_assets`。
- 可选 `console` 主题：参考「Workshop Console」风格的新首页模板（`themes/console/templates/home.html`，Hero +
  构建期统计 + 卡片网格），文章页保持浅色阅读面板并保留右上角语言切换；当前仓库 `blog.toml` 已切到 `theme = "console"`
  （可随时 `markblog config set theme default` 切回）；`init` 脚手架同步内嵌该主题。
- 模板机制增强：`Templates` 支持可选 `templates/home.html`（主题提供则首页使用它，否则回退 `index.html`，旧主题/夹具输出不变）；
  站点统计变量 `post_count` / `tag_count` / `year_count` / `latest_year` 与缓存版本 `asset_version`（输入指纹前 8 位）注入模板/首页；
  默认/compact/paper/console 主题的 CSS/JS 引用统一加 `?v={{asset_version}}` 刷新 GitHub Pages 缓存。
- 双语文章支持：`posts/*-zh.md` 与 `posts/*-en.md` 自动配对，文章页右上角显示 `中文 / English` 手动切换；
  默认语言跟随 `blog.toml` 的 `language`（默认 `zh-CN` → 中文），默认只把对应语言版本纳入首页、归档、
  标签云、搜索索引与 RSS，另一语言详情页保留并可通过切换访问（sitemap 仍含两种语言 URL）；
  新增回归 `bilingual_posts_have_switch_and_default_chinese`。
- 大规模站点配置项（默认保持旧输出，fixture digest `d06d4ef2…` 不变；`init` 生成新站点默认启用推荐值）：
  - `tag_page_size`（默认 `0`，推荐 `10`）：标签云按文章数倒序，标签页分页（`/tags/<tag>.html` 为第 1 页，
    后续 `/tags/<tag>/page/N.html`，窗口式分页导航）；
  - `archive_layout`（默认 `single`，推荐 `year`）：`/archive/` 年份索引 + `/archive/YYYY/` 每年独立页面，
    年内文章超过 `page_size` 时继续分页；
  - `search_excerpt_chars`（默认 `600`，推荐 `200`）：搜索索引每篇正文摘录上限，显著降低 `search-index.json` 体积；
  - sitemap 同步收录标签分页、年份归档页；新增回归
    `scaled_site_paginates_tags_archives_and_compacts_search`。
- `docs/ITERATION_PLAN.md` 新增 §9 大数据量 backlog（series、列表过滤/CLI 搜索、索引分片、500 篇基准、
  静态资源复用、图片与 Pages 体积限制、sitemap 分片），暂不实施，按数据触发。

### Changed

- 博客文章重写为 markblog 项目系列：8 篇已发布（架构、入门、写作与资源、配置命令、主题/i18n、构建发布与 GitHub Pages、Docker 环境、Emacs 集成）+ 1 篇草稿（治理与路线图）；删除旧示例文章。
- digest 兼容基线迁移到 `tests/fixtures/v010-site/` 固定夹具（旧 posts/blog.toml/templates/static/i18n 快照）；
  `tests/cli.rs::setup()` 从夹具构建沙盒，`G-CI-IDENTITY` 不再硬编码真实博客 digest（`d06d4ef2…` 由 G-TEST 在夹具上回归）。

### Added

- GitHub Pages 自动部署工作流 `.github/workflows/pages.yml`：push `main` / 手动触发，按仓库名自动计算项目页/主页
  `base_url`（`https://<owner>.github.io/<repo>/`），运行全部 8 道门禁后以 Pages artifact 部署；文档补充
  Pages Source 配置、自定义域名 `static/CNAME` 与 `.nojekyll` 说明。
- 子路径部署的 Markdown 链接自动补前缀：构建期对正文中的站内根相对 `href`/`src` 补 `base_path`
  （已带前缀不重复添加、外链不改写、`base_path` 为空时产物字节不变）；新增回归
  `subpath_build_rewrites_markdown_root_links`。`assets add` 在未配置线上 `base_url` 时生成的根相对引用
  也能在 Pages 项目页正确工作。

P1-A/P1-B 已并入 `v0.7.0` 交付；下一阶段待定（原 M3 余下扩展点 E3–E6/E8 需真实需求触发），见 `docs/ITERATION_PLAN.md`。

## [0.7.0] - 2026-12-25

**CLI 创作与发布闭环 + Emacs 资源插入 + 远程发布配方**。**默认输入 digest 与 v0.1.0 逐字节一致**——
`dist` 上线态 16 文件 / 106 链接 / `d06d4ef2…` 未变。

### Added

- `assets add/list/rm` CLI：图片/静态资源落到 `static/uploads/`；白名单扩展名（png/jpg/jpeg/webp/gif，禁 svg）、
  5MB 上限、拒绝路径穿越、暂存→rename 原子写、同名不同内容自动追加内容哈希后缀；`assets add` 按当前
  `base_path` 输出可直接粘贴的 Markdown 引用；`assets rm <id>` 必须 `--yes`。
- Emacs `markblog-assets-add`（绑定 `C-c C-i` / 菜单 `i`）：调用 `assets add --json` 并在光标处插入引用；
  ERT 测试扩充到 8/8。
- E7 发布配方产品化：`examples/publish-targets.toml` 与 `examples/publishers/{github-pages,netlify,s3}.sh`，
  三份配方支持 `MARKBLOG_PUBLISH_DRY_RUN=1` 无网络干跑，凭据只读 `MARKBLOG_*` 环境变量并在脚本内映射到对应 CLI；
  新增 `docs/user/PUBLISH.md`。
- P1-6 全链路回归 `cli_full_chain_draft_to_publish`：草稿 → `serve` 预览 → 正式 build 排除草稿 → 发布态构建 →
  严格 verify → publish dry-run → local-copy 发布 → 发布目录逐字节一致 → 篡改后发布退出码 3 且已发布目录不动。
- 白名单透传回归 `markblog_wrapper_forwards_only_markblog_env`：用假 docker 断言 `scripts/markblog.sh` 只透传
  `MARKBLOG_*`，不透传 `OTHER_SECRET` 与 `MARKBLOG_WORKSPACE`。

### Fixed

- Docker `dev` 阶段改为非 root（UID/GID 1000，预建并 chown `/cargo` 与 `/workspace/target`），
  避免 `env.sh test` / `env.sh ci` 在仓库工作区写出 root 属主的 `dist/` 等产物；旧 root 属主缓存卷需
  `scripts/env.sh purge` 重建一次。
- `scripts/check_docs.py` 忽略行内代码/代码块中的示例链接，避免文档示例被误判为坏链。

### 验收

`cargo test` **33/33**（15 单测 + 18 CLI）、`scripts/ci.sh` **8 步全绿**、零警告、`scripts/test_emacs.sh` **8/8**；
`scripts/env_smoke.sh` 在 Docker 29.10.1 + Compose 5.8.1 上 **ENV SMOKE OK**；默认 digest 仍 `d06d4ef2…`。

## [0.6.0] - 2026-12-25

**纯 CLI 收口 + Docker 零安装 + Emacs 适配**（A23）。**默认输入产物 digest 与 v0.1.0 逐字节一致**——
`dist` 上线态 16 文件 / 106 链接 / `d06d4ef2…` 未变。

### Removed

- 删除控制面：`src/api.rs`（`api` 长驻服务、`/api/*` 路由、任务队列与轮询日志）、`control/` 网页 UI、
  `ui-overrides.json` 覆盖层、`scripts/check_control_plane.py` 与 `scripts/probe_write_path.py`。
- 产品入口只保留 `markblog` 控制台命令；无 API 端口、无网页、无按钮/菜单。

### Added

- 新 CLI 命令：`init [dir]`（编译期内嵌 templates/static/i18n/themes + 示例文章，空目录初始化）、
  `list/show/edit/delete/validate`、`config list/get/set`（schema 校验 + `--dry-run` diff + 行级原子写 `blog.toml`）、
  `publish [--target] [--base-url] [--dry-run] [--json]`（E7 注册表/`Publisher` 接缝保留，dry-run 变更摘要 +
  预检缺失环境变量名）、`doctor [--json]`、`--version`。
- Docker 零安装环境：多阶段 `Dockerfile`（dev/builder/runtime，runtime 非 root 仅二进制）、`compose.yaml`
  （`cli` / `serve` / `test`，一次性 `run --rm`，具名缓存卷 `cargo-registry`/`cargo-git`/`cargo-target`）、
  `scripts/markblog.sh`（只透传 `MARKBLOG_*`）、`scripts/env.sh`（`test/ci/status/clean/purge/build`）、
  `scripts/env_smoke.sh`、`scripts/onboarding_measure.sh`。
- 发布工作流 `.github/workflows/release.yml`：tag `v*` 产出三平台二进制 + SHA256 + GitHub Release，并推送 GHCR 镜像。
- 主题 `themes/paper/`、示例站 `examples/demo/`、`scripts/demo.sh`。
- Emacs 单文件零外部包集成 `editors/emacs/markblog.el`（`markblog-mode`/frontmatter 高亮、new/list/build/verify/
  preview/publish/config/validate/doctor/menu），ERT 测试 `editors/emacs/test/markblog-test.el`（7/7，`emacs -Q`）。
- 用户文档 `docs/user/{INSTALL,QUICKSTART,CONTENT,CONFIG,DEPLOY,DOCKER,EMACS}.md` 与 `docs/README.md`。

### Changed

- 配置层级收敛为 `default → blog.toml → CLI 参数`；`Config::load` 不再读取覆盖层。
- 门禁改为 8 道：`G-TEST` / `G-BUILD` / `G-VERIFY` / `G-IDENTITY` / `G-CLI-SURFACE` / `G-CI-IDENTITY` /
  `G-DOCS` / `G-META`；`G-CONTROL-ISOLATION` 替换为 `G-CLI-SURFACE`（`scripts/check_cli_surface.py`），
  新增 `G-DOCS`（`scripts/check_docs.py`），A16 四方一致保持。
- 退出码约定：0 成功；1 适配器/运行时失败；2 输入/配置校验错误；3 前置条件/verify/契约冲突；4 未注册目标。

### 验收

`cargo test` **29/29**（15 单测 + 14 CLI）、`scripts/ci.sh` **8 步全绿**、零警告、`scripts/test_emacs.sh` 7/7；
默认 digest 仍 `d06d4ef2…`。Docker 生命周期冒烟（`scripts/env_smoke.sh`）与上手度量（`scripts/onboarding_measure.sh`）
需在安装 Docker Engine + Compose v2 的宿主机执行（本开发环境无 docker 命令）。


## [0.5.0] - 2026-12-23

E7 远程发布目标落地。**产物 digest 与 `v0.1.0` 逐字节一致**——`dist` 上线态 16 文件 / 106 链接 /
`d06d4ef2…` 未变。按 A19 确立的顺序**先写测试锁行为、再做实现、最后文档复述**（A21）；
`POST /api/publish` 的最后一个 501 收口，501 只留给未注册目标（A18 不破）。

### Added（E7 注册表与 Publisher 接缝 · A21）

- `src/target.rs`：`publish-targets.toml` 注册表（档一配置驱动，唯一注册入口）、
  `Publisher` trait 与 `PublishContext`，实现 `local-copy` 与 `command` 两个适配器；
  发现阶段校验 `contract_version`、目标名、适配器白名单与 6 个占位符，内置目标不得被覆盖。
- `command` 适配器：把已通过 verify 的候选产物目录交给运维配置的单一 CLI，
  `Command` 直接执行、无 shell 展开，带 120s 超时与失败隔离；不重算产物身份（A14）。
- `/api/extensions` 新增 E7 注册行与 `targets` 数组（只回显目标名/适配器/契约版本，
  不回显 command/args）；`502 Bad Gateway` 状态码。
- 新增 2 个回归测试：`api_publish_remote_target_contract`（单测，版本不兼容 409 /
  已注册目标非 501 / 未注册仍 501）、`remote_publish_adapter_over_wire`
  （真实服务 + 真实产物 + 真实子进程的 HTTP 端到端）。

### Changed

- `src/publish.rs` 改为按注册表分派 `Publisher` 接缝，顺序为
  发现 → 目标解析 → 部署地址生效值（A19 同构）→ 严格 verify → 适配器执行；
  响应新增 `contract_version`，local-copy 回显 `dir`、command 回显 `exec`。
- `control/views.js`：构建页发布目标下拉由 `/api/extensions` 的 `targets` 派生（不硬编码清单），
  发布回显适配器/契约版本/digest；报告页扩展分区按 `point` 对齐注册行，
  标签与 §3.1 一致（修掉 E7 先落地时数组下标错位导致的展示与事实不符）。
- 计划书：A21、§11.6、v1.0-r9、§3.1 E7 行、§7 路线与剩余边界、§8.1 统计刷新；
  `gates.json` 新增 4 处注册（7 门禁 / 22 注册测试名）；`.gitignore` 忽略 `/publish-targets.toml`。

### Security

- 发布凭据只由 `MARKBLOG_PUBLISH_<TARGET>_TOKEN` 环境变量注入子进程，
  不进 UI 表单、注册表、请求体、响应与错误日志；错误信息经 `redact` 脱敏。
  注册表与凭据均不入库，默认上线态仍是零远程目标。

### 验收

`cargo test` **52/52**（35 单测 + 17 CLI）、`ci.sh` **7 步全绿**、零警告、元门禁四方一致；
3 个 ES modules 过 `node --check`。状态码责任实测：已注册远程目标 200（响应带契约版本与
构建 digest、不含凭据）、verify 不过 409 且适配器未被调用、适配器非零退出 502、
契约版本不兼容 409、未注册目标 501「待落地」、坏字段 400。

## [0.4.0] - 2026-12-23

写路径收口。**产物 digest 与 `v0.1.0` 逐字节一致**——`dist` 上线态 16 文件 / 106 链接 /
`d06d4ef2…` 未变。四个结构化 501 全部收口为真实写路径：内容文件层 CRUD 与发布门禁
（local-copy 适配器）。A19 优先级契约按用户决断**先由测试锁住**，文档随后复述。

### Added（内容写路径 · A20）

- `src/content.rs`：`POST /api/content`、`PUT|DELETE /api/content/:id`。请求体复用
  `parse_override_json` 的扁平字符串对象格式 + `CONTENT_FIELDS` 白名单；写前经
  `Post::read` + `Post::validate`（fail fast、报错带路径），提交走暂存 → 备份 → rename → 回滚。
- `post::slug_from_path` / `post::find_path` 公开：id 由文件名派生且稳定，PUT 不改文件名；
  PUT 为**字段级覆盖**（未给字段保留现值），避免漏字段清空正文（A20）。
- 写后响应直接调用读接口 `content_item_data`，展示值等于文件事实（A14）；
  400 校验失败 / 409 slug 冲突 / 404 文章不存在，文案可行动（A18）。

### Added（发布门禁 · E7 第一实现）

- `src/publish.rs`：`POST /api/publish` 对 `dist/` 跑 `verify::check(..., strict=true)`，
  不通过返回 409 且**绝不复制**；通过后由 local-copy 适配器经 `build::commit` 原子落到
  `publish/<target>/`。
- 部署地址优先级 `body.base_url > manifest.base_url > Config::load`（与 A19 同构），
  本地地址直接拒绝；发布身份取 verify digest，不重算（G7）。
- `build::copy_dir` / `build::commit` 公开复用，`verify::manifest_base` 提供产物身份来源；
  新目录不进 `input_key` 指纹、不进产物面。

### Added（前端与测试）

- 内容页：frontmatter 预览 + 编辑器（新建 / 编辑 / 删除 / 搜索过滤），构建页发布后回显
  适配器、目录、digest、files、links；报告页 API 速查同步。
- 新增 3 个单测（CRUD roundtrip / 坏输入可行动 / 501 仅未注册适配器）与 2 个 CLI 集成测试
  （`cli_base_url_wins_over_ui_override_layer`、`content_write_and_publish_over_wire`）。
  `cargo test` **50/50**（34 单测 + 16 CLI）、`ci.sh` **7 步全绿**、零警告。
- `gates.json` 注册 6 个新测试名，元门禁 7 门禁 / 18 回归测试四方一致仍成立（A16）。

### Changed

- `api.rs` 移除 `not_yet` 501 骨架分派；旧 `api_errors_are_non_2xx_with_actionable_issues`
  中 3 处「501 骨架边界」断言更新为写路径新契约（空 `/api/publish` 现为真实门禁判定 409）。
- `Cargo.toml` 0.3.0 → 0.4.0；计划书新增 A19/A20 与 §11.5，版本路线顺延
  （扩展体系 → `v0.5.0`、发布编排 → `v0.6.0`）。

### 已知边界

- 未注册的远程发布目标（E7 远程适配器）仍返回结构化 501「待落地」；E3–E8 扩展点契约、
  报告可视化留 `v0.5.0` / `v0.6.0`。501 与 400 的信任含义不合并（A18）。

## [0.3.0] - 2026-12-23

可配置 UI（`v0.3.0`，M2 退出条件已执行）。**产物 digest 与 `v0.1.0` 逐字节一致**——
`dist` 上线态 16 文件 / 106 链接 / `d06d4ef2…` 未变；UI 覆盖层只作用于控制面取值链，
落 `ui-overrides.json`（L3 状态面，不入库、不进产物目录）。本版本同时归档 `v0.2.0`
之后的元门禁、数据决断、三项事实一致性修复与预览弹出链路。

### Added（配置回写 · M2 退出条件）

- **`PUT /api/config` 落地**：整份期望值（replace 语义），覆盖文件只写"期望值相对
  `blog.toml` 层的差异"，改回基线值即删除覆盖键；`config::write_overrides` 原子写出
  （暂存 → 备份 → rename → 回滚），键按字典序稳定、字节可重放。
- **覆盖链第三层真实生效**：`Config::load` 按 `default → blog.toml → ui-overrides.json`
  应用；`effective_layers` / `winner` 与 `/api/status` 的 `config_layers` 全取真实值，
  空覆盖文件不算一层。A14「展示值 = 事实」在写路径下继续成立。
- **读写格式同源**：`config::parse_override_json` 是覆盖文件与 PUT 请求体共用的格式
  （值一律 `util::json_str` 字符串，拒绝嵌套/数字字面量/重复键），配合
  `validate_override_value` 与 `Config::validate` 一套规则多处消费，避免 API 侧长出第二套校验。
- **覆盖链报告可读**：`GET /api/config` 与 PUT 响应新增 `trace`（每层显式设置值 +
  每字段最终来源层），由 `config::layer_values` 派生；配置页显示字段来源，报告页留痕只读分区。
- **G2 100% 覆盖**：8 个 `CONFIG_SCHEMA` 字段全部可写且真实生效；`build()` 的 `input_key`
  取覆盖链应用后的最终生效值，覆盖层改变产物、删除后回到基线（集成测试断言）。
- **501 / 400 语义区分**：501 明示"待落地（系统还没做）"、400 明示"输入校验失败
  （你的输入有问题）"，不再把系统欠账显示成用户操作失败；`not_yet` 文案去写死版本，
  改由 `API_VERSION` 注入。
- **CI 护栏**：`.gitignore` 忽略 `/ui-overrides.json*`；`check_ci_identity.py` 断言 CI 构建
  不得带本地 UI 覆盖（漂移注入验证可抓并给出可行动错误）。
- **测试**：新增 4 个单测（覆盖层真实加载 / 值校验与 fail fast / JSON roundtrip 稳定 /
  trace 机器可读）与 1 个 CLI 集成测试（覆盖层改变产物 digest、删除后回基线），
  并把 3 处「501 骨架边界」断言更新为写路径新契约（更严格，非放宽）。
  `cargo test` **45/45**（31 单测 + 14 CLI）、`scripts/ci.sh` 7 步全绿、零警告。

### Fixed（配置事实一致性 · A17 三条约束落地）

- **缺口 1 · 表单初值是错的**：`GET /api/config` 新增 `effective` 字段，取 `Config::load(root)`
  的实际生效值；`defaults` 回归"真默认值"语义。配置页表单初值与 diff 基线改用 `effective`。
  实测 `effective.title="顶层视野"`（与产物 `<title>首页 · 顶层视野</title>` 一致）、
  `defaults.title="My Blog"`。新增可选字段属兼容扩展，客户端回退到 `defaults` 仍可用，
  故 `contract_version` 不递增；坏配置不静默回退，返回带路径信息的 500。
- **缺口 2 · 覆盖链展示值 ≠ 事实**：`src/config.rs` 新增 `effective_layers` / `winner`，
  只列真正参与取值的层；`/api/status` 的 `config_layers` 与 `winner`、`/api/config` 的
  `layers` 与 `winner` 全部改为真实值（当前 `["default","blog.toml"]` / `config_layers:2` /
  `winner:"blog.toml"`）；`control/index.html` 的胜出层改由后端注入 `{{winner}}`；
  配置页标题改为动态层数，意图性文案标注「待 v0.3.0 落地」。未实现的 5 层不再当事实展示。
- **缺口 3 · 缓存键两条约束**：`Config::load` 后 `set_base_url` 的顺序本来已是"最终生效值"，
  真凶是 `input_key` 里 `blog.toml` 的冗余文件指纹——已移除（`Cargo.toml` 指纹保留）。
  新增 `config::validate_override_keys` 纯函数，并在 `PUT /api/config` 的 501 边界**之前**
  执行白名单前置校验：非法键 400（可行动错误）、合法键仍 501（不实现写盘）。
  数据探针前后对比：`base_url` 由「失效(检出)」→「命中」、`probe_unknown` 由「失效」→「命中」，
  两类假阳性消失；复验判据 **5/5 产物变化全部触发重建（0 漏检）**，7 次重建中 2 次为
  `affects_cache` 保守失效（`page_size`/`utc_offset`）、1 次正确跳过（`base_url`）。
- **测量工具自身校准**：`scripts/probe_write_path.py` 的汇总判据由「检出率」改为
  「产物变化绝不能缓存命中」并加断言——检出率会把正确跳过误判成漏检。
- **测试**：新增 2 个单测（生效值/真实覆盖链/静态骨架注入、白名单先于 501），
  更新 `api_config_schema_drives_form_and_cache_key` 的 `effective`/`winner` 断言（更严格，非放宽）。
  `cargo test` **40/40**（27 单测 + 13 CLI）。

### Added（数据资产 · 写路径决断依据，A17）

- 新增 `scripts/probe_write_path.py`：临时沙箱跑真实二进制、只读仓库、不改产物，
  输出可重放的实测表——8 个 schema 字段逐个扰动，记录缓存命中 / digest 变化 /
  变化文件数 / 变化字节数，并做 schema 外键盲区探针与覆盖链静态事实核对。
- **决断（§11.3，用数据判断）**：`v0.3.0` 写路径第一道兜底**复用 `CONFIG_SCHEMA`**，
  附两条约束（回写字段落 schema 白名单；缓存键取覆盖链应用后的最终生效值）；
  「先给覆盖链补预期输出」**推迟**。数据：8/8 字段改动被检出、8/8 全 `affects_cache=true`
  （O(8) 线性），仅 5/8 真改变 digest；`config.rs` 引用 `ui-overrides` 0 次、6 层中 5 层
  无加载实现，预期输出需锁 48 个交点且锁的是意图非事实；现有 38 个测试对写路径覆盖 0/38。
- **诚实标注既有不一致**：`/api/status` 的 `config_layers:6` 与 `/api/config` 的
  `winner:"ui-overrides.json"` 为硬编码展示值，与 `config.rs` 只加载 `blog.toml` 不符。
  列为「覆盖链报告可读」的输入规格问题，本轮不修。
- 文档：`docs/PROJECT_PLAN.md` 补 A17、§11.3、v1.0-r5；HTML 版重生成。

### Added（CI 护栏 · 元门禁四方一致，A16）

- **门禁注册表** `scripts/gates.json`：登记 7 道门禁的 `id` / `desc` / `tests` / `doc`，
  并显式声明 `trust_root`。`scripts/check_gates.py` 断言「`ci.sh` 与 `ci.yml` 的 `# GATE:`
  标记集合 ↔ 注册表 id 集合」**精确相等**（双向），且每个门禁的回归测试名真实存在、
  文档锚点真实存在、两个入口都调用本脚本、`ci.sh` 的 `[x/N]` 步数编号自洽。
- **消除入口内联复制**：抽出 `scripts/check_control_plane.py` 与
  `scripts/check_ci_identity.py`，`ci.sh` 与 `ci.yml` 调用同一份实现；
  原先两处内联 Python 断言的复制本身就是漂移源。
- **编译期兜底**：`src/tests.rs` 新增 `gate_registry_is_wired_and_unique`，用 `include_str!`
  把 `ci.sh` / `ci.yml` / `gates.json` 编译期嵌入，删调用或删标记会直接测试失败。
  元门禁到此为**有限深度**，不再向下递归（A16）。
- **顺序决断留痕**：`docs/PROJECT_PLAN.md` 补 A16、§11.2、§8.1「元门禁」行与 v1.0-r4；
  HTML 版由 `scripts/gen_plan_html.py` 重生成。
- **验收**：`cargo test` **38/38**（25 单测 + 13 CLI），`scripts/ci.sh` **7 步全绿**，
  零警告；`dist` digest 仍为 `d06d4ef2…`。故意把 `ci.yml` 的一个 `# GATE:` 标记改成
  未登记 id，G-META 精确报出「缺少 `G-CONTROL-ISOLATION` / 未登记 `G-UNREGISTERED`」并以
  退出码 1 拒绝，还原后通过——元门禁自身经漂移注入验证有效。

### Fixed（CI 入口等价性）

- **修复真实入口漂移**：`scripts/ci.sh` 头注释宣称与 `.github/workflows/ci.yml` 等价，
  但 `ci.yml` 只有 4 个 run step，缺 `G-IDENTITY` 与 `G-CONTROL-ISOLATION` 两道门禁。
  `digest` 只覆盖产物字节，这类"门禁逻辑自身"的漂移既有的身份断言一条也发现不了——
  现由 G-META 四方一致校验兜住。`ci.yml` 补齐 3 个 step，`ci.sh` 增至 7 步。

### Added（构建与发布 · 预览弹出链路）

- **预览可弹出**：点击「预览 → preview/」不再只是触发构建。构建成功后自动弹出 iframe
  预览弹层（内嵌 `/preview/` 真实站点），提供「新窗口打开」与「重新打开预览」入口；
  Esc / 点遮罩 / 关闭按钮均可收起。弹层走 iframe 而非 `window.open`，不受弹窗拦截影响。
- **预览产物只读出口**：`src/api.rs` 新增 `/preview/...` → `preview/...` 只读直出，
  扩展名 MIME 白名单 + `Component::Normal` + canonicalize 前缀三重防穿越；仅 GET/HEAD 分流，
  写方法仍由 `dispatch` 统一处理。启动横幅列出预览入口。
- **子路径一致性**：预览构建把 `base_url` 设为 `<origin>/preview`，令 `base_path=/preview`，
  产物内站内链接自带前缀，直出后不会跳回控制面根（复用子路径部署语义）。
  后端在任务成功后通过 `preview_url` 字段给出入口，前端不重复推导路径。
- **测试**：新增 2 个单测（预览资产白名单/防穿越、`preview_url` 仅成功的预览任务才给出）
  与 2 个 CLI 集成测试（真实 HTTP 直出预览站点、分包 POST 参数不丢且不污染 `dist`）。
  `cargo test` **37/37**（24 单测 + 13 CLI）；`scripts/ci.sh` 6 步全绿。

### Fixed

- **`handle_conn` 单次 `read` 丢 POST body**：header 与 body 分两个 TCP 包到达时参数会静默
  丢失，预览请求退化成"默认参数构建到 dist/"并污染上线态产物。改为按 `Content-Length`
  循环读够再解析（1 MB 上限），并加分包回归测试。
- **stdout 管道关闭导致服务 panic**：启动横幅改为一次性写出并忽略写入错误；日志管道被
  提前关闭（如测试只读取首行）不再让服务进程 panic、reset 正在处理的连接。测试夹具同步
  保留 stdout 句柄到进程结束。

## [0.2.0] - 2026-12-23

控制面骨架（`v0.2.0`，M1 退出条件已执行）。**产物 digest 与 `v0.1.0` 逐字节一致**——
新增控制面不改变 L4 的任何一个字节，这是本版本最重要的兼容承诺（§6.2）。
M2 控制面前端代码已合入本版本，但 M2 的退出条件 `v0.3.0` 未执行（见"已知边界"）。

### Added（后端骨架 · M1）

- **控制面后端**：新增 `api` 命令与 `src/api.rs`。进程内调用构建内核、`std::net` 线程池，
  统一响应 `{ ok, data, issues[], warnings[] }`；端点覆盖 `/api/status`、`/api/config`、
  `/api/content[/:id]`、`/api/builds[/:id]`、`/api/reports/:id`、`/api/themes`、`/api/i18n`、
  `/api/extensions`、`/api/publish`。产物目录不含后端代码（A9）。
- **任务模型**：`queued → running → succeeded | failed | cancelled`，构建串行化，
  任务日志与记录落 `.markblog-tasks/`；日志流采用**轮询** `GET /api/builds/:id?since=<offset>`
  （返回 `state` + 增量日志行 + `log_offset` + `poll`），终态停止轮询。取消只作用于排队阶段。
- **鉴权**：非 loopback 绑定强制 `MARKBLOG_TOKEN` 环境变量 + `X-Markblog-Token` 写操作校验；
  token 不进 UI 表单、不落仓库；单机档绑 `127.0.0.1` 无需鉴权（§5.6 / N7）。
- **扩展接缝**：`src/ext.rs` 提供 `ContentSource`(E1) / `Renderer`(E2) Trait 与注册表；
  `build_with` 接入注册表，`build()` 保持与 CLI/CI/UI 共用的唯一入口。默认实现与 `v0.1.0` 逐字节一致。
- **配置 schema**：`CONFIG_SCHEMA` 一处声明驱动配置表单字段、契约版本与增量缓存键
  （`Config::cache_affecting()` 按"影响范围"生成），取代逐一拼字段的写法。
- **测试**：新增 7 个 API 契约单测（统一响应/错误码/schema/轮询偏移/取消边界/鉴权/请求解析）
  与 2 个 CLI 集成测试（`v0.1.0` digest 兼容断言、真实 HTTP 连线 + UI/CLI digest 一致断言）。

### Added（控制面前端 · M2 代码）

- **控制面前端**：新增 `control/`（`index.html` / `style.css` / `api.js` / `views.js` / `app.js`），
  由 `markblog api` 按白名单直出；`index.html` 由 Rust 后端注入版本与部署档位占位符（§4.5）。
  原生 ES modules + CSS 变量令牌，无 node/npm/Vite、无 CDN、无外部字体（A2 / A3 / G6）。
- **五页 UI**：概览 / 内容 / 配置 / 构建与发布 / 报告，按 Ardot 正式设计稿 `761182147296064`
  的设计 token 实现；「主题与 i18n / 扩展」为配置页内分组，覆盖链仅配置页，E1–E8 健康度落在报告页只读分区。
- **schema 驱动表单**：配置页字段由 `GET /api/config` 的 `fields` 按 `group` 自动生成，
  前端不硬编码字段清单；diff 预览为本地计算，提交覆盖走尚未落地的 `PUT /api/config`（结构化 501）。
- **轮询日志与双动作**：2s 轮询 `?since=<字节偏移>` 追加日志增量、终态 `poll=false` 停止；
  「预览 → `preview/`」与「发布 → `dist/`」为独立动作并显示目标目录（R3 缓解）。
- **同源校验**：后端对写操作校验 `Origin`/`Host`；CSRF token 与授权单 token 不混为一个概念（§4.6）。
- **状态契约增强**：`GET /api/status` 增加 `files` / `links` 运行时字段，供概览与报告页展示实时门禁结果。
- **测试与门禁**：新增 4 个单测（资产白名单/服务端注入/防穿越、status 身份字段、同源校验、
  schema 字段集合与 `CONFIG_SCHEMA` 精确对照）与 2 个 CLI 集成测试（前端 HTTP 连线、
  控制面资产不进 `dist`）；`scripts/ci.sh` 从 4 步增至 5 步，新增防漂移门禁（资产齐备、零 CDN/零 node 链、
  前端不硬编码 schema 字段、产物面零控制面代码）。

### Changed（v0.2.0 收口）

- **G7 第三条入口落地**：`scripts/ci.sh` 增至 6 步、`.github/workflows/ci.yml` 同步，新增 CI 入口
  身份断言——`build-report` / `verify-report` / `dist/manifest.json` 三者 digest 必须一致、
  `manifest.base_url` 必须等于 CI 入口 BASE，且默认 `https://example.com` 下锁定
  `d06d4ef2…`。门禁只断言**产物身份**，不断言长驻预览进程的退出方式：进程生命周期
  与身份链解耦，正常清理不产生红灯（决策 A14）。
- **版本三处漂移根治（R7）**：`API_VERSION` 由字面量 `0.2.0-m1` 改为编译期
  `env!("CARGO_PKG_VERSION")` 注入，`/api/status` 与 UI 注入版本自动等于 `Cargo.toml`；
  对应单测改为断言 `CARGO_PKG_VERSION`。
- 决策点 D1–D5 全部采纳推荐并写入 ADR；追加 A11（日志轮询）、A12（UI 收窄）、
  A13（token 环境变量注入）、A14（设计稿=意图、代码=事实；CI 门禁解耦）。
- 计划书状态由"待批准"改为"已批准"，§4.5 明确轮询为默认、SSE 仅在基准触发条件下评估。

### 已知边界（不构成本版本缺陷）

- `PUT /api/config`、内容写操作、`/api/publish` 仍返回**结构化 501**；分别属于
  `v0.3.0`（M2 退出）与 `v0.4.0`（M3 扩展体系），不在本次发布收口范围内。
- M2 控制面前端代码已合入 `main`，但 M2 验收条件（覆盖链报告可读、G2 100% 覆盖）与
  退出条件 `v0.3.0` 未单独执行；版本身份与里程碑状态在计划书 §7.2 分开记录。

### 验证基线

`cargo test` **33/33**；`scripts/ci.sh` **6 步全绿**；零警告编译；`dist` 上线态
16 文件 / 106 站内链接 / `digest d06d4ef239722d21bcd99c931e82f8cc8f76a34025e6cd00f129b218397294c2`
（`--base-url https://example.com`），与 `v0.1.0` 一致。

## [0.1.0] - 2026-12-23

首个受控基线（tag `v0.1.0`）。此前所有迭代无版本控制，本版本把已验证的资产一次性纳入历史。

### Added

- **三层无状态架构**：内容层（Markdown + `+++` TOML frontmatter）、构建层（纯函数，计算/提交分离）、服务层（`std::net` 只读静态文件）。
- **命令**：`new` / `build` / `serve` / `verify` / `clean`；`build` 支持 `--drafts`、`--base-url`、`--out-dir`、`--no-incremental`、`--json`。
- **发布门禁**：产物先内存计算 → 写 staging → `verify::check` → 原子提交；校验不过目标目录一个字节不动。提交序列含崩溃恢复，进程在中间态被杀时下次先恢复备份。
- **构建指纹**：`util.rs` 手写 SHA-256；`digest` 为除 `manifest.json` 外全部产物按相对路径排序后的哈希，`build` 与 `verify` 输出同值，`manifest.json` 记录该值。
- **增量构建**：整次构建粒度的输入指纹缓存（mtime+len、配置、模板/i18n 内容指纹、二进制 mtime），命中时近零成本短路。
- **内容能力**：表格、脚注、任务列表、删除线、标题属性、代码块；标签聚合页、归档页、首页分页（窗口化导航）、RSS 2.0、sitemap、`404.html`、`robots.txt`、构建期全文搜索索引与纯前端搜索。
- **主题与 i18n**：`themes/<name>/` 逐文件回退（示例 `compact`），`i18n/<lang>.toml`（`zh-CN` / `en`）。
- **工程化**：`.github/workflows/ci.yml`、`scripts/ci.sh`、`README.md`、`src/tests.rs` + `tests/cli.rs` 共 18 个测试。

### Fixed

- `commit()` 崩溃恢复窗口会删掉唯一旧产物的问题。
- `verify` 默认放行本地地址产物，导致 CI 可能放行死链站点；改为默认严格模式。
- RSS `<pubDate>` 不符合 RFC 822；改为 `Tue, 22 Dec 2026 00:00:00 GMT` 形式。
- `template::fill` 静默忽略缺失变量；改为严格报错（避免启发式扫描产物带来的 `{{key}}` 误报）。
- `new` 用 UTC 日历日导致东八区凌晨生成前一天日期；引入 `blog.toml` 的 `utc_offset`。
- 子路径部署（如 `https://user.github.io/blog`）整站链接指向根路径导致 404；引入 `base_path` 注入所有模板、生成片段与搜索脚本，`verify` 拦截漏前缀链接。
- `serve` 覆写 `dist/` 导致预览态与上线态混淆；预览改写入 `preview/`，请求锁收窄，405 判定前移。
- 正文合法出现 `localhost` 被误判为配置残留；检查收窄到 `rss.xml` / `sitemap.xml` / `robots.txt` 三个生成产物。
- `"Untitled"` 哨兵值、robots 控制字符、分页链接数 O(N²) 增长等收尾瑕疵。

### Security / Known limitations

- `pulldown-cmark` 默认放行原始 HTML，多作者场景存在 XSS 面；单人博客可接受。
- 不做数据库、在线后台、登录、async runtime、带逻辑的模板引擎（架构边界）。
- 本地 `serve` 的 404 为内联响应体，线上静态托管使用 `dist/404.html`。
- `preview/` 含草稿且为本地 base_url，不可作为发布产物。

### 验证基线

`cargo test` 18/18；`scripts/ci.sh` 全绿；上线态 `dist`：16 文件 / 106 站内链接 /
`digest d06d4ef239722d21bcd99c931e82f8cc8f76a34025e6cd00f129b218397294c2`（`--base-url https://example.com`）。
