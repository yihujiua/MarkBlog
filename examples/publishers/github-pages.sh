#!/bin/sh
# GitHub Pages 发布配方：把已通过 verify 的候选目录 {dir} 提交并推送到 gh-pages 分支。
# 环境变量：
#   MARKBLOG_PUBLISH_GITHUB_PAGES_TOKEN   可选；GitHub token（经 http.extraheader 传给 git，不落盘/不打印）
#   MARKBLOG_PUBLISH_GITHUB_PAGES_REMOTE  必填（非 dry-run）；git remote，例如 https://github.com/user/repo.git
#   MARKBLOG_PUBLISH_GITHUB_PAGES_BRANCH  可选；默认 gh-pages
#   MARKBLOG_PUBLISH_DRY_RUN=1            干跑：只打印计划，不联网
set -eu

dir=${1:?缺少 {dir}}
target=${2:-github-pages}
dry=${MARKBLOG_PUBLISH_DRY_RUN:-0}
token=${MARKBLOG_PUBLISH_GITHUB_PAGES_TOKEN:-}
remote=${MARKBLOG_PUBLISH_GITHUB_PAGES_REMOTE:-}
branch=${MARKBLOG_PUBLISH_GITHUB_PAGES_BRANCH:-gh-pages}
git_name=${MARKBLOG_PUBLISH_GITHUB_PAGES_GIT_NAME:-markblog}
git_email=${MARKBLOG_PUBLISH_GITHUB_PAGES_GIT_EMAIL:-markblog@localhost}

if [ "$dry" = "1" ]; then
  echo "[dry-run] github-pages: push $dir -> ${remote:-<MARKBLOG_PUBLISH_GITHUB_PAGES_REMOTE>} branch $branch (token set: $([ -n "$token" ] && echo yes || echo no))"
  exit 0
fi

command -v git >/dev/null 2>&1 || {
  echo "github-pages: 需要 git（当前执行环境缺少 git；可在包含 git 的派生镜像/环境中运行）" >&2
  exit 1
}
[ -n "$remote" ] || {
  echo "github-pages: 缺少 MARKBLOG_PUBLISH_GITHUB_PAGES_REMOTE（例如 https://github.com/user/repo.git）" >&2
  exit 1
}

tmp=$(mktemp -d "${TMPDIR:-/tmp}/markblog-pages.XXXXXX")
trap 'rm -rf "$tmp"' EXIT INT TERM
cp -R "$dir"/. "$tmp"/
cd "$tmp"
git init -q
git checkout -q -b "$branch"
git config user.name "$git_name"
git config user.email "$git_email"
git add -A
git commit -q -m "publish $target"

if [ -n "$token" ]; then
  auth=$(printf 'x-access-token:%s' "$token" | base64 | tr -d '\n')
  git -c "http.extraheader=AUTHORIZATION: basic $auth" push -q --force "$remote" "HEAD:$branch"
else
  git push -q --force "$remote" "HEAD:$branch"
fi
echo "github-pages: 已推送 $dir -> $remote ($branch)"
