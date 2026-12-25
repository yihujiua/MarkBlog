#!/bin/sh
# S3 兼容存储发布配方：调用 aws CLI `s3 sync` 同步已通过 verify 的候选目录 {dir}。
# 环境变量：
#   MARKBLOG_PUBLISH_S3_BUCKET       必填（非 dry-run）；目标 bucket
#   MARKBLOG_PUBLISH_S3_ACCESS_KEY   必填（非 dry-run）；access key id
#   MARKBLOG_PUBLISH_S3_TOKEN        必填（非 dry-run）；secret access key（按 A21 凭据只走环境变量）
#   MARKBLOG_PUBLISH_S3_REGION       可选；默认 us-east-1
#   MARKBLOG_PUBLISH_S3_ENDPOINT     可选；S3 兼容服务端点（如 R2/MinIO）
#   MARKBLOG_PUBLISH_DRY_RUN=1       干跑：只打印计划，不联网
set -eu

dir=${1:?缺少 {dir}}
target=${2:-s3}
dry=${MARKBLOG_PUBLISH_DRY_RUN:-0}
bucket=${MARKBLOG_PUBLISH_S3_BUCKET:-}
region=${MARKBLOG_PUBLISH_S3_REGION:-us-east-1}
endpoint=${MARKBLOG_PUBLISH_S3_ENDPOINT:-}
access=${MARKBLOG_PUBLISH_S3_ACCESS_KEY:-}
secret=${MARKBLOG_PUBLISH_S3_TOKEN:-}

if [ "$dry" = "1" ]; then
  echo "[dry-run] $target: aws s3 sync $dir -> s3://${bucket:-<MARKBLOG_PUBLISH_S3_BUCKET>}/ --delete (region $region, endpoint ${endpoint:-default})"
  exit 0
fi

command -v aws >/dev/null 2>&1 || {
  echo "s3: 需要 aws CLI（当前执行环境缺少 aws；请在包含该 CLI 的派生镜像/环境中运行）" >&2
  exit 1
}
[ -n "$bucket" ] || { echo "s3: 缺少 MARKBLOG_PUBLISH_S3_BUCKET" >&2; exit 1; }
[ -n "$access" ] || { echo "s3: 缺少 MARKBLOG_PUBLISH_S3_ACCESS_KEY" >&2; exit 1; }
[ -n "$secret" ] || { echo "s3: 缺少 MARKBLOG_PUBLISH_S3_TOKEN" >&2; exit 1; }

AWS_ACCESS_KEY_ID=$access
AWS_SECRET_ACCESS_KEY=$secret
AWS_DEFAULT_REGION=$region
export AWS_ACCESS_KEY_ID AWS_SECRET_ACCESS_KEY AWS_DEFAULT_REGION
if [ -n "$endpoint" ]; then
  exec aws s3 sync "$dir" "s3://$bucket/" --delete --endpoint-url "$endpoint"
else
  exec aws s3 sync "$dir" "s3://$bucket/" --delete
fi
