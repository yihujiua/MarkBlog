# 构建、校验与发布


## GitHub Pages 自动部署

仓库自带 `.github/workflows/pages.yml`：push `main`（或手动 `workflow_dispatch`）时，自动计算 Pages 地址并运行全部 8 道门禁，然后把 `dist/` 作为 Pages artifact 部署。

- 项目页地址：`https://<owner>.github.io/<repo>/`（用户主页仓库 `<owner>.github.io` 则是根路径）；工作流会按仓库名自动计算 `--base-url`，不需要把 Pages 地址写死进 `blog.toml`
- 首次使用需在仓库 **Settings → Pages** 把 **Source** 设为 **GitHub Actions**（或通过 Pages API 设置 `build_type=workflow`）
- 子路径下的 Markdown / 图片链接：构建期会自动给正文里的站内根相对链接（`/posts/x.html`、`/static/uploads/x.png`）补上 `base_path` 前缀；已带前缀的不重复添加，外链不改写；默认 `base_path` 为空时产物字节不变
- 自定义域名：把 `CNAME` 文件放到 `static/CNAME`（构建时复制到 `dist/CNAME`），并用 `markblog config set base_url https://your.domain` 固化部署地址
- 通过 Actions artifact 部署不会经过 Jekyll，不需要额外放 `.nojekyll`；若改为推送 `gh-pages` 分支，请在 `dist/` 根放空 `.nojekyll`

## 标准流程

```bash
./scripts/markblog.sh build --base-url https://your.domain
./scripts/markblog.sh verify --base-url https://your.domain
# verify 通过后上传 dist/ 到任意静态托管
```

- `build`：在内存算完所有产物 → 写 staging → 门禁 `verify::check` → 原子提交到 `dist/`；校验不过 `dist/` 一个字节不动。
- `verify`：默认严格模式（拦住 localhost/127.0.0.1、base_url 不匹配、manifest 与内容不符）；输出单行 JSON，`"ok":true` 才算通过。
- `--dir <name>` 可校验其它产物目录，例如 `--dir preview --no-strict`。
- 子路径部署（如 GitHub Pages 项目页）直接传完整地址：`--base-url https://user.github.io/blog`。
- `digest` 是除 `manifest.json` 外全部产物的 SHA-256，`build` 与 `verify` 输出同一个值。

## 发布

```bash
# 1) 预演：不调用适配器，给出 verify、变更摘要与预检
./scripts/markblog.sh publish --target dist --dry-run --json

# 2) 真正发布（默认目标 dist = local-copy，原子复制到 publish/dist/）
./scripts/markblog.sh publish --target dist --json
```

发布顺序：注册表发现 → 目标解析 → 部署地址生效值（`--base-url` > 产物 manifest > `blog.toml`）→ 严格 verify → 适配器执行。
verify 不通过绝不调用适配器，也绝不复制任何文件。

### 退出码

| 退出码 | 含义 |
| --- | --- |
| `0` | 成功 |
| `1` | 适配器/运行时失败 |
| `2` | 输入或校验错误（未知参数、非法配置等） |
| `3` | 前置条件/verify/契约冲突（含本地地址产物、注册表版本不兼容） |
| `4` | 未注册的发布目标（系统尚未注册的适配器） |

## 远程发布目标（E7）

三份可参考配方（GitHub Pages / Netlify / S3）与环境变量说明见 [PUBLISH.md](PUBLISH.md)。

在站点根目录创建 `publish-targets.toml`（不入库）：

```toml
contract_version = "1"

[targets.github-pages]
adapter = "command"
command = "sh"
args = ["examples/publishers/github-pages.sh", "{dir}", "{base_url}", "{digest}", "{target}"]
```

- 适配器只允许 `local-copy` 或 `command`；`command` 直接执行（不经 shell 展开），带 120s 超时与失败隔离。
- 可用占位符：`{dir}` `{base_url}` `{digest}` `{files}` `{links}` `{target}`。
- 凭据只通过环境变量 `MARKBLOG_PUBLISH_<TARGET>_TOKEN`（目标名大写、`-` 变 `_`）注入子进程，不写注册表、不进输出与日志。
- 容器封装只透传 `MARKBLOG_*` 环境变量白名单；发布预检只返回缺失变量**名**与 `ready` 布尔。
- `markblog doctor --json` 可查看目标列表、`required_env` 与就绪状态。
