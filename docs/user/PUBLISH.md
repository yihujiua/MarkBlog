# 远程发布配方（E7 产品化）

`examples/publish-targets.toml` 提供三份可直接参考的 `command` 适配器配方：GitHub Pages、Netlify、S3 兼容存储。
注册表文件 `publish-targets.toml` 不入库（`.gitignore` 忽略），凭据只从环境变量读取。

## 快速开始

```bash
# 1) 复制示例注册表到站点根目录（在仓库根目录即当前目录）
cp examples/publish-targets.toml publish-targets.toml

# 2) 确认目标发现成功（不会回显 command/args 与凭据）
./scripts/markblog.sh doctor --json

# 3) 先预检 + 看变更摘要（不调用适配器）
./scripts/markblog.sh publish --target github-pages --dry-run --json
```

> 配方脚本按站点相对路径 `examples/publishers/*.sh` 调用；若站点不是本仓库，请把 `examples/publishers/` 复制进站点并调整注册表 `args` 中的路径。

## 环境变量

| 目标 | 必填（非 dry-run） | 可选 | 说明 |
| --- | --- | --- | --- |
| 通用 | `MARKBLOG_PUBLISH_DRY_RUN=1` 时只打印计划 | — | 干跑：不联网、不调用外部 CLI |
| github-pages | `MARKBLOG_PUBLISH_GITHUB_PAGES_REMOTE` | `MARKBLOG_PUBLISH_GITHUB_PAGES_TOKEN`、`MARKBLOG_PUBLISH_GITHUB_PAGES_BRANCH`（默认 `gh-pages`）、`MARKBLOG_PUBLISH_GITHUB_PAGES_GIT_NAME`、`MARKBLOG_PUBLISH_GITHUB_PAGES_GIT_EMAIL` | 把 `{dir}` 单次提交并推送到 Pages 分支 |
| netlify | `MARKBLOG_PUBLISH_NETLIFY_TOKEN`、`MARKBLOG_PUBLISH_NETLIFY_SITE` | — | 调用 `netlify deploy --prod --dir {dir} --site ...` |
| s3 | `MARKBLOG_PUBLISH_S3_BUCKET`、`MARKBLOG_PUBLISH_S3_ACCESS_KEY`、`MARKBLOG_PUBLISH_S3_TOKEN` | `MARKBLOG_PUBLISH_S3_REGION`（默认 `us-east-1`）、`MARKBLOG_PUBLISH_S3_ENDPOINT` | 调用 `aws s3 sync {dir} s3://<bucket>/ --delete` |

- 封装脚本 `scripts/markblog.sh` 只透传 `MARKBLOG_*` 白名单变量；
- 发布预检（`publish --dry-run` 的 `preflight.required_env` / `missing_env` / `ready`，以及 `doctor --json` 的 `targets[].required_env`）只报告**变量名**，绝不回显值；
- 配方内部会把通用变量映射为对应 CLI 自己的变量（如 `NETLIFY_AUTH_TOKEN`、`AWS_SECRET_ACCESS_KEY`），不会打印凭据。

## 执行环境前置条件

`command` 适配器在 `markblog publish` 所在环境执行：

- 本地二进制/宿主环境：需要提前安装对应 CLI（`git` / `netlify` / `aws`）；
- Docker 运行时镜像只含 `markblog` 二进制（最小化）；若在容器里执行远程配方，请使用包含所需 CLI 的派生镜像（以 `Dockerfile` 的 `runtime` 阶段为基础加装工具），或通过 `MARKBLOG_IMAGE` 指向自定义镜像。
- 脚本缺少外部 CLI 或必填环境变量时会给出可行动错误并以非零退出，适配器失败最终映射为退出码 `1`。

## 状态码 / 退出码

- `publish --dry-run` 只做注册表发现 → 目标解析 → 严格 verify → 摘要/预检，**不调用适配器、不写文件**；
- verify 不通过 → 退出码 `3`，适配器不会被调用，已发布目录不动；
- 注册表 `contract_version` 不兼容 → 退出码 `3`；
- 未注册目标 → 退出码 `4`（系统欠账，不是输入错误）；
- 适配器非零退出 → 退出码 `1`；
- 输入/参数错误 → 退出码 `2`。

相关命令：`markblog doctor --json`、`markblog publish --target <name> --dry-run --json`、`markblog publish --target <name>`。
详细字段与 E7 接缝说明见 [DEPLOY.md](DEPLOY.md)。
