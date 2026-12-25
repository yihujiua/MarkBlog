#!/usr/bin/env bash
# 与 .github/workflows/ci.yml 等价的本地流水线：测试 -> 构建候选 -> 部署前校验 -> 身份断言
# 每道门禁以 "# GATE: <id>" 标注，与 scripts/gates.json 双向精确对照（A16 / G-META）。
# 信任根：本文件 + ci.yml + scripts/gates.json + scripts/check_gates.py；元门禁不再向下递归。
set -euo pipefail
cd "$(dirname "$0")/.."
BASE="${BASE_URL:-https://example.com}"

# 本机 Rust 装在 ~/.cargo/bin 且未加入 PATH；发布门禁由 release.sh 间接调用时
# 不会带上交互式 shell 的 PATH，因此在此自举，保证"CI 能过的本机也能过"。
if ! command -v cargo >/dev/null 2>&1 && [ -x "$HOME/.cargo/bin/cargo" ]; then
  export PATH="$HOME/.cargo/bin:$PATH"
fi
command -v cargo >/dev/null 2>&1 || { echo "ci: cargo 不在 PATH" >&2; exit 1; }

PY=python3
command -v python3 >/dev/null 2>&1 || PY=python

CARGO=(cargo)
if command -v rustup >/dev/null 2>&1 && rustup toolchain list 2>/dev/null | grep -q 'stable-x86_64-pc-windows-gnu'; then
  CARGO=(cargo +stable-x86_64-pc-windows-gnu)
fi

# GATE: G-TEST
echo "[1/8] cargo test"
"${CARGO[@]}" test

# GATE: G-BUILD
echo "[2/8] build -> dist/"
"${CARGO[@]}" run --quiet -- build --base-url "$BASE" --json > build-report.json

# GATE: G-VERIFY
echo "[3/8] verify dist/"
"${CARGO[@]}" run --quiet -- verify --base-url "$BASE" > verify-report.json

# GATE: G-IDENTITY
echo "[4/8] assert identity"
"$PY" - <<'PY'
import json
b = json.load(open('build-report.json'))
v = json.load(open('verify-report.json'))
assert v['ok'], v['issues']
assert b['digest'] == v['digest'], (b['digest'], v['digest'])
print('digest:', v['digest'], '| files:', v['files'], '| links:', v['links'])
PY

# GATE: G-CLI-SURFACE
echo "[5/8] assert pure CLI surface (A23)"
"$PY" scripts/check_cli_surface.py

# GATE: G-CI-IDENTITY
echo "[6/8] assert CI entry identity (G7)"
BASE="$BASE" "$PY" scripts/check_ci_identity.py

# GATE: G-DOCS
echo "[7/8] assert docs are current"
"$PY" scripts/check_docs.py

# GATE: G-META
# 元门禁：入口标记、注册表、回归测试、文档锚点四方一致；同时断言两个入口都调用了本脚本。
echo "[8/8] assert gate registry (G-META)"
"$PY" scripts/check_gates.py

echo "CI OK"
