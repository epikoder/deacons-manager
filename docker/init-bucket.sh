#!/bin/sh
# Creates the `deacons` bucket on the local RustFS and makes it readable by anyone.
# Run by `docker compose up storage-init`; safe to run again.
aws() { command aws --endpoint-url "$ENDPOINT" "$@"; }

n=0
until aws s3 ls >/dev/null 2>&1; do
  n=$((n + 1))
  [ "$n" -gt 40 ] && { echo "storage did not come up"; exit 1; }
  sleep 1
done

aws s3api create-bucket --bucket deacons || echo "(bucket exists)"
aws s3api put-bucket-policy --bucket deacons --policy file:///init/bucket-policy.json
aws s3api put-bucket-cors --bucket deacons --cors-configuration file:///init/bucket-cors.json || echo "(cors not supported here)"
echo "bucket ready"
