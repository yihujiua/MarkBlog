#!/usr/bin/env bash
# markblog 容器封装：等价于 `docker compose run --rm cli <args...>`（一次性容器，退出即删）。
# 只有宿主机 Docker Engine + Compose v2 是前置依赖；只透传 MARKBLOG_* 环境变量。
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"

if ! command -v docker >/dev/null 2>&1; then
  echo "markblog: 需要 Docker Engine + Compose v2（未找到 docker）" >&2
  exit 1
fi
if ! docker compose version >/dev/null 2>&1; then
  echo "markblog: 需要 Docker Compose v2（docker compose version 失败）" >&2
  exit 1
fi

IMG="${MARKBLOG_IMAGE:-markblog:local}"

# 只透传 MARKBLOG_* 白名单（排除仅由 compose 使用的 IMAGE/WORKSPACE）
PASS=()
while IFS='=' read -r name _value; do
  case "$name" in
    MARKBLOG_IMAGE|MARKBLOG_WORKSPACE) ;;
    MARKBLOG_*) PASS+=("-e" "$name") ;;
  esac
done < <(env)

ensure_image() {
  if docker image inspect "$IMG" >/dev/null 2>&1; then
    return 0
  fi
  if [ -n "${MARKBLOG_IMAGE:-}" ]; then
    docker pull "$IMG"
  else
    docker compose build cli serve
  fi
}

if [ "${1:-}" = "serve" ]; then
  ensure_image
  # serve 在容器内监听 8080；compose 映射 127.0.0.1:${PORT:-8080} -> 8080
  exec docker compose run --rm --service-ports "${PASS[@]}" serve
fi

ensure_image
exec docker compose run --rm "${PASS[@]}" cli "$@"
