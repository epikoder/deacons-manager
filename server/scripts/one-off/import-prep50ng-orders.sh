#!/usr/bin/env bash
# ONE-OFF. Brings the orders the prep50.ng /buy-books page saved in its own table (prep50ngbookorder) into the order
# list under the "prep50" store. It is only needed once: delete this folder after the orders are across.
#
#   SOURCE_DATABASE_URL=postgres://user:password@host:port/prep50 \
#   DATABASE_URL=postgres://…the Deacons database… \
#   ./import-prep50ng-orders.sh            # shows what it would do; nothing is written
#   APPLY=1 ./import-prep50ng-orders.sh    # writes it
#
# The old database is only read. Safe to run twice: an order is recognised by its old number (BK-00012, the number
# the customer was given) and is never added a second time. Needs only `psql`.
set -euo pipefail
: "${SOURCE_DATABASE_URL:?set SOURCE_DATABASE_URL to the old (prep50) database}"
: "${DATABASE_URL:?set DATABASE_URL to the Deacons database}"
here="$(cd "$(dirname "$0")" && pwd)"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

psql "$SOURCE_DATABASE_URL" -v ON_ERROR_STOP=1 -q -c "\\copy (SELECT order_ref, full_name, phone, email, state, address, items::text, total_amount, status, payment_status, confirmed_subjects, admin_note, created_at, updated_at FROM prep50ngbookorder ORDER BY id) TO '$tmp/orders.csv' CSV"
echo "$(wc -l < "$tmp/orders.csv" | tr -d ' ') order(s) read from the old table."

# \copy can't read a psql variable, so the file's path is put into a copy of the script.
sed "s#__CSV__#$tmp/orders.csv#" "$here/import-prep50ng-orders.sql" > "$tmp/import.sql"
psql "$DATABASE_URL" -v ON_ERROR_STOP=1 -v site="${SITE:-prep50}" -v host="${SITE_HOST:-prep50.ng}" -v apply="${APPLY:-0}" -f "$tmp/import.sql"
