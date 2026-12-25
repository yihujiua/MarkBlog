#!/usr/bin/env bash
# 构建示例演示站到 demo/（gitignored），并通过严格 verify。
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"
rm -rf demo
mkdir -p demo
export MARKBLOG_WORKSPACE="$ROOT/demo"
# 先用内嵌脚手架补齐 templates/static/i18n/themes，再覆盖为示例站内容
bash scripts/markblog.sh init . >/dev/null
rm -f demo/posts/*.md
cp examples/demo/blog.toml demo/blog.toml
cp examples/demo/posts/*.md demo/posts/
bash scripts/markblog.sh build --base-url https://example.com --json
bash scripts/markblog.sh verify --base-url https://example.com
echo "演示站产物: $ROOT/demo/dist/"
