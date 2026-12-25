#!/bin/sh
# Netlify 发布配方：调用 Netlify CLI 部署已通过 verify 的候选目录 {dir}。
# 环境变量：
#   MARKBLOG_PUBLISH_NETLIFY_TOKEN  必填（非 dry-run）；Netlify personal access token
#   MARKBLOG_PUBLISH_NETLIFY_SITE   必填（非 dry-run）；Netlify site id 或 name
#   MARKBLOG_PUBLISH_DRY_RUN=1      干跑：只打印计划，不联网
set -eu

dir=${1:?缺少 {dir}}
target=${2:-netlify}
dry=${MARKBLOG_PUBLISH_DRY_RUN:-0}
token=${MARKBLOG_PUBLISH_NETLIFY_TOKEN:-}
site=${MARKBLOG_PUBLISH_NETLIFY_SITE:-}

if [ "$dry" = "1" ]; then
  echo "[dry-run] $target: netlify deploy --prod --dir $dir --site ${site:-<MARKBLOG_PUBLISH_NETLIFY_SITE>} (token set: $([ -n "$token" ] && echo yes || echo no))"
  exit 0
fi

command -v netlify >/dev/null 2>&1 || {
  echo "netlify: 需要 netlify CLI（当前执行环境缺少 netlify；请在包含该 CLI 的派生镜像/环境中运行）" >&2
  exit 1
}
[ -n "$token" ] || { echo "netlify: 缺少 MARKBLOG_PUBLISH_NETLIFY_TOKEN" >&2; exit 1; }
[ -n "$site" ] || { echo "netlify: 缺少 MARKBLOG_PUBLISH_NETLIFY_SITE" >&2; exit 1; }

NETLIFY_AUTH_TOKEN=$token
NETLIFY_SITE_ID=$site
export NETLIFY_AUTH_TOKEN NETLIFY_SITE_ID
exec netlify deploy --prod --dir "$dir" --site "$site"
