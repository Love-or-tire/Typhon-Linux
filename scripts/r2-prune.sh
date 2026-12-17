#!/usr/bin/env bash
# Keep only the newest N objects under a prefix in R2 (S3 API). Dry run unless --apply.
# env: R2_ACCOUNT_ID R2_ACCESS_KEY_ID R2_SECRET_ACCESS_KEY R2_BUCKET ; usage: r2-prune.sh <prefix> <keep> [--apply]
set -euo pipefail
prefix="${1:?prefix e.g. iso/}"; keep="${2:?how many to keep}"; apply="${3:-}"
export AWS_ACCESS_KEY_ID="$R2_ACCESS_KEY_ID" AWS_SECRET_ACCESS_KEY="$R2_SECRET_ACCESS_KEY" AWS_DEFAULT_REGION=auto
ep="https://${R2_ACCOUNT_ID}.r2.cloudflarestorage.com"
mapfile -t old < <(aws s3api list-objects-v2 --endpoint-url "$ep" --bucket "$R2_BUCKET" --prefix "$prefix" \
  --query 'sort_by(Contents,&LastModified)[].Key' --output text | tr '\t' '\n' | head -n -"$keep")
for k in "${old[@]}"; do
  [ -n "$k" ] || continue
  if [ "$apply" = "--apply" ]; then aws s3 rm --endpoint-url "$ep" "s3://$R2_BUCKET/$k"; else echo "would delete: $k"; fi
done
