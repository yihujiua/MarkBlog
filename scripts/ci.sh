#!/usr/bin/env bash
# 与 .github/workflows/ci.yml 等价的本地流水线：测试 -> 构建候选 -> 部署前校验 -> 身份断言
set -euo pipefail
cd "$(dirname "$0")/.."
BASE="${BASE_URL:-https://example.com}"

# 本机 Rust 装在 ~/.cargo/bin 且未加入 PATH；发布门禁由 release.sh 间接调用时
# 不会带上交互式 shell 的 PATH，因此在此自举，保证"CI 能过的本机也能过"。
if ! command -v cargo >/dev/null 2>&1 && [ -x "$HOME/.cargo/bin/cargo" ]; then
  export PATH="$HOME/.cargo/bin:$PATH"
fi
command -v cargo >/dev/null 2>&1 || { echo "ci: cargo 不在 PATH" >&2; exit 1; }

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
