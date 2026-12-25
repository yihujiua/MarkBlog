#!/usr/bin/env bash
# Docker 生命周期冒烟测试（在装有 Docker Engine + Compose v2 的宿主机执行）。
# 断言：test 后无残留容器；clean 后无 markblog 镜像但缓存卷仍在；再次运行可自动恢复；ci 全绿。
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"

command -v docker >/dev/null 2>&1 || { echo "env_smoke: 需要 docker"; exit 1; }
docker compose version >/dev/null 2>&1 || { echo "env_smoke: 需要 Compose v2"; exit 1; }

fail() { echo "ENV SMOKE FAIL: $*" >&2; exit 1; }

echo "[1/5] env.sh test"
bash scripts/env.sh test

echo "[2/5] assert no residual containers"
if [ -n "$(docker compose ps -aq)" ]; then
  docker compose ps -a >&2
  fail "test 后仍有残留容器"
fi

echo "[3/5] env.sh clean keeps cache volumes only"
bash scripts/env.sh clean >/dev/null
if docker image inspect markblog:local >/dev/null 2>&1; then
  fail "clean 后 markblog:local 镜像仍存在"
fi
vols=$(docker volume ls --format '{{.Name}}' | grep -E '(^|_)(cargo-registry|cargo-git|cargo-target)$' || true)
[ -n "$vols" ] || fail "clean 后缓存卷不应被删除"

echo "[4/5] re-enable with one command"
ver=$(bash scripts/markblog.sh --version)
echo "$ver" | grep -q '^markblog ' || fail "再启用失败: $ver"
if [ -n "$(docker compose ps -aq)" ]; then
  fail "一次性 markblog 命令后仍有残留容器"
fi

echo "[5/5] env.sh ci"
bash scripts/env.sh ci >/dev/null
echo "ENV SMOKE OK"
