# Docker 环境（零本地依赖）

宿主机只需要 **Docker Engine + Compose v2**（全部 CLI 命令，无菜单/按钮/GUI 依赖）。

## 镜像结构（Dockerfile 多阶段）

| 阶段 | 内容 | 用途 |
| --- | --- | --- |
| `dev` | 固定小版本 Rust + python3 + git + bash | 测试 / CI 门禁 |
| `builder` | `cargo build --release --locked` | 生成 release 二进制的阶段 |
| `runtime` | debian slim，非 root，仅 `markblog` 二进制 | `cli` / `serve` 一次性容器 |

`init` 所需的模板、静态资源、i18n、示例主题全部编译期内嵌，runtime 镜像不包含源码或 cargo/python/node。

## compose 服务（`compose.yaml` 是唯一事实来源）

| 服务 | 形式 | 说明 |
| --- | --- | --- |
| `cli` | `docker compose run --rm cli <args>` | 一次性执行任意 `markblog` 子命令，退出即删容器 |
| `serve` | `docker compose run --rm -p 127.0.0.1:8080:8080 serve` | 本地预览服务，Ctrl+C 退出即删容器 |
| `test` | `docker compose run --rm test` | dev 镜像跑 `cargo test` |

工作区挂载：`${MARKBLOG_WORKSPACE:-.}:/workspace`。镜像选择：`MARKBLOG_IMAGE` 可指向 GHCR 发布镜像（默认本地构建 `markblog:local`）。

## 封装命令

```bash
./scripts/markblog.sh <args...>   # = docker compose run --rm cli <args...>；serve 自动使用 serve 服务
./scripts/env.sh test             # 容器内 cargo test
./scripts/env.sh ci               # 容器内跑 scripts/ci.sh 全部 8 道门禁
./scripts/env.sh status           # 容器 / 镜像 / 卷占用
./scripts/env.sh clean            # 删除容器与 markblog 镜像，只保留缓存卷与工作区
./scripts/env.sh purge            # 删除缓存卷，彻底清空
```

等价的原生命令（不依赖脚本）：

```bash
MARKBLOG_WORKSPACE="$HOME/myblog" docker compose run --rm cli build --base-url https://your.domain
MARKBLOG_WORKSPACE="$HOME/myblog" docker compose run --rm -p 127.0.0.1:8080:8080 serve
docker compose run --rm test
docker compose down --remove-orphans
```

## 缓存与清理语义

- 具名缓存卷：`cargo-registry`、`cargo-git`、`cargo-target`（仅 `test`/`ci` 的 dev 容器使用）。
- 一次性容器一律 `--rm`；`markblog` 命令退出后不残留容器。
- `env.sh clean`：删除容器与镜像，保留缓存卷与工作区；下次运行自动重建/拉取。
- `env.sh purge`：删除缓存卷（下次需重新拉取/编译依赖）。
- 站点工作区里的 `dist/`、`preview/`、`.markblog-cache-*.json` 是内容层状态，按 `.gitignore` 管理。

## 环境变量与安全

- 封装脚本只透传 `MARKBLOG_*` 前缀的环境变量（如 `MARKBLOG_IMAGE`、`MARKBLOG_WORKSPACE`、`MARKBLOG_PUBLISH_<TARGET>_TOKEN`），不把宿主机全部环境变量灌进容器。
- 镜像不复制宿主凭据，不写 `ARG`。
- Linux 下按宿主机 UID/GID 运行 dev 容器，避免写出的文件属 root。

## 冒烟测试（需 Docker 宿主机）

```bash
bash scripts/env_smoke.sh
```

断言：`test` 后无残留容器；`clean` 后无 markblog 镜像但缓存卷仍在；再次运行 `markblog --version` 可自动恢复；`ci` 全绿。
