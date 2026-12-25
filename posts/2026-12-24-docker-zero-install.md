+++
title = "Docker 零安装环境：镜像阶段、一次性容器与缓存卷"
date = "2026-12-24"
description = "多阶段镜像、compose 三个服务、用完即删的容器与只保留缓存的清理语义。"
tags = ["markblog", "docker", "环境"]
draft = false
+++

# Docker 零安装环境

markblog 的宿主机前提只有：**Docker Engine + Compose v2**，全部命令都是控制台命令。不需要在宿主机安装 Rust、Python、Node 或 `make`。

## 多阶段 Dockerfile

```text
dev      固定小版本 Rust + python3 + ca-certificates，非 root（UID/GID 1000）
  ↓
builder  cargo build --release --locked
  ↓
runtime  debian slim，非 root，仅 markblog 二进制
```

- `dev` 阶段用于测试与 CI 门禁（有 cargo / python3）；
- `runtime` 阶段只包含 `markblog` 二进制；`init` 所需的模板、静态资源、i18n、主题全部编译期内嵌；
- dev 与 runtime 都使用 UID/GID 1000 的 `markblog` 用户，避免在挂载的工作区里写出 root 属主的产物；
- 如果之前用过旧版 root 属主缓存卷，遇到 `/workspace/target` 权限错误时执行一次 `scripts/env.sh purge` 重建即可。

## compose.yaml：三个服务

| 服务 | 使用方式 | 说明 |
| --- | --- | --- |
| `cli` | `docker compose run --rm cli <args>` | 一次性执行任意 `markblog` 子命令，退出即删容器 |
| `serve` | `docker compose run --rm --service-ports serve` | 本地预览，映射 `127.0.0.1:8080 -> 8080` |
| `test` | `docker compose run --rm test` | dev 镜像跑 `cargo test`，挂载缓存卷 |

工作区挂载：`${MARKBLOG_WORKSPACE:-.}:/workspace`；镜像选择：`MARKBLOG_IMAGE` 可指向发布镜像，默认本地构建 `markblog:local`。

## 封装脚本：几个命令完成全部操作

```bash
./scripts/markblog.sh <args...>   # = docker compose run --rm cli <args...>
./scripts/markblog.sh serve       # 走 serve 服务，Ctrl+C 停止容器
./scripts/env.sh test             # 容器内 cargo test
./scripts/env.sh ci               # 容器内跑 scripts/ci.sh 全部 8 道门禁
./scripts/env.sh status           # 查看容器 / 镜像 / 缓存卷占用
./scripts/env.sh clean            # 删容器与 markblog 镜像，只保留缓存卷与工作区
./scripts/env.sh purge            # 删除缓存卷，彻底清空
./scripts/env.sh build            # 构建本地 cli/serve/test 镜像
```

`scripts/markblog.sh` 只把 `MARKBLOG_*` 白名单环境变量透传进容器（`MARKBLOG_IMAGE` 与 `MARKBLOG_WORKSPACE` 由 compose 自身消费，不作为 `-e` 透传），不会把宿主机全部环境变量灌进容器；发布凭据也走这条白名单。

## 缓存与清理语义

- 具名缓存卷：`cargo-registry`、`cargo-git`、`cargo-target`，只服务于 dev/test 的编译与测试；
- 一次性容器一律 `--rm`，退出后不残留；
- `env.sh clean`：删除容器与 markblog 镜像，保留缓存卷与工作区；下次运行自动重建/拉取；
- `env.sh purge`：删除缓存卷，下次需要重新拉取或编译依赖；
- 工作区里的 `dist/`、`preview/`、`.markblog-cache-*.json` 属于内容层状态，由 `.gitignore` 管理，不入库。

冒烟测试（需要 Docker 守护进程）：

```bash
bash scripts/env_smoke.sh
```

它会断言：`test` 后无残留容器；`clean` 后无 markblog 镜像但缓存卷仍在；再次运行 `markblog --version` 自动恢复；`ci` 全绿。

## 继续读

- [零安装开始写博客：Docker + 几个命令](/posts/getting-started.html)
- [构建、校验与发布：digest 门禁与 GitHub Pages](/posts/build-verify-publish.html)
