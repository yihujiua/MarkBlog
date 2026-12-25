# 安装与环境前提

markblog 是纯 CLI 工具，**宿主机唯一前置依赖是 Docker Engine + Compose v2**。不需要安装 Rust、Cargo、Python、Node 或 `make`。

## 1. 检查 Docker

```bash
docker --version
docker compose version
```

`docker compose version` 必须输出 v2（Compose 插件形式）。

## 2. 获取 markblog

三种方式，任选其一：

### 方式 A：使用本仓库的 `compose.yaml`（推荐，配合封装脚本）

```bash
cd /path/to/MarkBlog
./scripts/markblog.sh --version
```

首次运行会自动构建本地镜像 `markblog:local`（构建阶段在容器内完成，产物只落在缓存卷与镜像层）。

### 方式 B：拉取发布镜像（GHCR）

```bash
export MARKBLOG_IMAGE="ghcr.io/<owner>/markblog:<version>"
```

`scripts/markblog.sh` 与 `compose.yaml` 都识别 `MARKBLOG_IMAGE`；如果不使用封装脚本，可直接：

```bash
docker run --rm -v "$PWD:/workspace" -w /workspace "$MARKBLOG_IMAGE" --version
```

### 方式 C：自行编译（仅开发者）

```bash
./scripts/env.sh ci          # 容器内跑完整测试与门禁
./scripts/env.sh test        # 容器内只跑 cargo test
```

## 3. 工作区约定

- 所有命令把 `MARKBLOG_WORKSPACE`（默认当前目录 `.`）挂载到容器内 `/workspace`，并在其中读写 `posts/`、`blog.toml`、`dist/`、`preview/`。
- 容器是一次性的：`docker compose run --rm` 退出即删除；缓存只保留在具名卷 `cargo-registry`、`cargo-git`、`cargo-target`。
- 下一步：按 [QUICKSTART.md](QUICKSTART.md) 初始化站点。
