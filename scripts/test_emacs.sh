#!/usr/bin/env bash
# Emacs ERT 回归测试（零外部包，emacs -Q 运行）。
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
EMACS_BIN="${EMACS:-emacs}"
if ! command -v "$EMACS_BIN" >/dev/null 2>&1; then
  echo "SKIP: 未找到 emacs（安装 Emacs 后重跑 scripts/test_emacs.sh）"
  exit 0
fi
exec "$EMACS_BIN" --batch -Q -L "$ROOT/editors/emacs" \
  -l "$ROOT/editors/emacs/test/markblog-test.el" \
  -f ert-run-tests-batch-and-exit
