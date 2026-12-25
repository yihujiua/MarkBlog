#!/usr/bin/env bash
# Docker 开发/测试环境管理（无菜单/无按钮，纯 CLI）。
# 用法: scripts/env.sh {test|ci|status|clean|purge|build}
#   test   一次性 dev 容器跑 cargo test（--rm，缓存卷保留）
#   ci     一次性 dev 容器跑 scripts/ci.sh 全部门禁
#   status 查看 compose 容器/镜像/缓存卷
#   clean  删除容器与 markblog 镜像，只保留缓存卷与工作区
#   purge  连缓存卷一起清空（彻底清空）
#   build  构建本地 runtime/dev 镜像
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"

if ! command -v docker >/dev/null 2>&1 || ! docker compose version >/dev/null 2>&1; then
  echo "env.sh: 需要 Docker Engine + Compose v2" >&2
  exit 1
fi

cache_volumes() {
  docker volume ls --format '{{.Name}}' 2>/dev/null | grep -E '(^|_)(cargo-registry|cargo-git|cargo-target)$' || true
}

case "${1:-}" in
  test)
    exec docker compose run --rm test
    ;;
  ci)
    exec docker compose run --rm test bash scripts/ci.sh
    ;;
  build)
    exec docker compose build cli serve test
    ;;
  status)
    echo "== containers =="
    docker compose ps -a || true
    echo "== images =="
    docker image ls --format '{{.Repository}}:{{.Tag}}' | grep -E '^(markblog|markblog-dev)(:|$)' || true
    echo "== cache volumes =="
    cache_volumes
    ;;
  clean)
    docker compose down --remove-orphans || true
    docker image rm -f markblog:local markblog-dev:local >/dev/null 2>&1 || true
    echo "已删除容器与 markblog 镜像；保留缓存卷与工作区："
    cache_volumes
    ;;
  purge)
    docker compose down --remove-orphans -v || true
    docker image rm -f markblog:local markblog-dev:local >/dev/null 2>&1 || true
    echo "已删除容器、markblog 镜像与缓存卷（彻底清空）"
    ;;
  *)
    echo "用法: scripts/env.sh {test|ci|status|clean|purge|build}" >&2
    exit 2
    ;;
esac
