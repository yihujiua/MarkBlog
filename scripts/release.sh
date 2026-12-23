#!/usr/bin/env bash
# 发布门禁：版本一致性 + 工作区干净 + CI 通过，三者同时满足才允许打 tag。
# 用法：
#   bash scripts/release.sh          仅检查并打印下一步（默认，不改动仓库）
#   bash scripts/release.sh --tag    检查全部通过后创建附注 tag（不 push、不部署）
set -euo pipefail
cd "$(dirname "$0")/.."

fail() { echo "release: FAIL - $*" >&2; exit 1; }

VER=$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -1)
[ -n "$VER" ] || fail "无法从 Cargo.toml 读取 version"
TAG="v$VER"
echo "[1/5] 版本事实来源 Cargo.toml: $VER  -> tag $TAG"

# 1) CHANGELOG 必须有同名小节，否则版本历史断链
grep -q "^## \[$VER\]" CHANGELOG.md || fail "CHANGELOG.md 缺少 ## [$VER] 小节"
echo "[2/5] CHANGELOG.md 存在 [$VER] 小节"

# 2) 工作区必须干净：未提交的改动会让 tag 指向与当前工作树不同的内容
if [ -n "$(git status --porcelain)" ]; then
  echo "     工作区不干净：" >&2
  git status --short >&2
  fail "请先提交或清理上述改动"
fi
echo "[3/5] git 工作区干净"

# 3) tag 不可重复
git rev-parse -q --verify "refs/tags/$TAG" >/dev/null && fail "tag $TAG 已存在，请先递增 Cargo.toml 版本"
echo "[4/5] tag $TAG 未被占用"

# 4) CI 全绿：测试 + 构建候选 + 部署前校验 + 身份断言 + 控制面隔离 + G7 CI 入口身份断言
echo "[5/5] 运行本地 CI 流水线"
bash scripts/ci.sh >/dev/null
echo "      CI OK"

# CI 生成了被 .gitignore 排除的报告文件，检查工作区仍然干净
[ -z "$(git status --porcelain)" ] || fail "CI 产生了未忽略的文件，请补充 .gitignore"

if [ "${1:-}" = "--tag" ]; then
  git tag -a "$TAG" -m "release $VER"
  echo "release: 已创建附注 tag $TAG（未 push，未部署）"
  echo "         下一步：git push origin $TAG && 部署前对目标目录再跑 verify"
else
  echo "release: 检查全部通过。确认无误后执行： bash scripts/release.sh --tag"
fi
