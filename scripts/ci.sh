#!/usr/bin/env bash
# 与 .github/workflows/ci.yml 等价的本地流水线：测试 -> 构建候选 -> 部署前校验 -> 身份断言
set -euo pipefail
cd "$(dirname "$0")/.."
BASE="${BASE_URL:-https://example.com}"

CARGO=(cargo)
if command -v rustup >/dev/null 2>&1 && rustup toolchain list 2>/dev/null | grep -q 'stable-x86_64-pc-windows-gnu'; then
  CARGO=(cargo +stable-x86_64-pc-windows-gnu)
fi

echo "[1/4] cargo test"
"${CARGO[@]}" test

echo "[2/4] build -> dist/"
"${CARGO[@]}" run --quiet -- build --base-url "$BASE" --json > build-report.json

echo "[3/4] verify dist/"
"${CARGO[@]}" run --quiet -- verify --base-url "$BASE" > verify-report.json

echo "[4/4] assert identity"
python - <<'PY'
import json
b = json.load(open('build-report.json'))
v = json.load(open('verify-report.json'))
assert v['ok'], v['issues']
assert b['digest'] == v['digest'], (b['digest'], v['digest'])
print('digest:', v['digest'], '| files:', v['files'], '| links:', v['links'])
PY

echo "CI OK"
