#!/usr/bin/env bash
# 上手度量：仅通过容器封装在临时工作区执行 init → new → build → verify，输出单行 JSON。
# 宿主机无需 rust/python；阈值默认 120 秒（可用 ONBOARDING_LIMIT 覆盖），超阈值退出非 0。
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
LIMIT="${ONBOARDING_LIMIT:-120}"

if ! command -v docker >/dev/null 2>&1; then
  echo "onboarding_measure: 需要 Docker Engine + Compose v2" >&2
  exit 1
fi

WORK=$(mktemp -d "${TMPDIR:-/tmp}/markblog-onboarding.XXXXXX")
trap 'rm -rf "$WORK"' EXIT
export MARKBLOG_WORKSPACE="$WORK"
start=$SECONDS

bash "$ROOT/scripts/markblog.sh" init . >/dev/null
t_init=$((SECONDS - start))
t1=$SECONDS
bash "$ROOT/scripts/markblog.sh" new measured-post >/dev/null
t_new=$((SECONDS - t1))
t2=$SECONDS
build_out=$(bash "$ROOT/scripts/markblog.sh" build --base-url https://example.com --json)
t_build=$((SECONDS - t2))
t3=$SECONDS
verify_out=$(bash "$ROOT/scripts/markblog.sh" verify --base-url https://example.com)
t_verify=$((SECONDS - t3))
total=$((SECONDS - start))

ok=false
case "$verify_out" in
  *'"ok":true'*) ok=true ;;
esac
digest=$(printf '%s' "$build_out" | sed -n 's/.*"digest":"\([0-9a-f]*\)".*/\1/p')
printf '{"ok":%s,"init_s":%d,"new_s":%d,"build_s":%d,"verify_s":%d,"total_s":%d,"digest":"%s"}\n' \
  "$ok" "$t_init" "$t_new" "$t_build" "$t_verify" "$total" "$digest"

if [ "$ok" != true ]; then
  echo "onboarding_measure: verify 未通过" >&2
  exit 1
fi
if [ "$total" -gt "$LIMIT" ]; then
  echo "onboarding_measure: 总耗时 ${total}s 超过阈值 ${LIMIT}s" >&2
  exit 1
fi
