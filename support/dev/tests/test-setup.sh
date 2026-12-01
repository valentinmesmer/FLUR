#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
#
# Script test for support/dev/setup.sh: runs it against a temporary repository root.
# No Docker needed. Usage: support/dev/tests/test-setup.sh
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
setup="$here/../setup.sh"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
export FLUR_REPO_ROOT="$tmp"

fail=0
assert() { # $1 = description, rest = command
  local d="$1"; shift
  if "$@"; then echo "ok   - $d"; else echo "FAIL - $d"; fail=1; fi
}
val() { grep "^$2=" "$1" | cut -d= -f2-; }

"$setup" >/dev/null
assert "stack env created" test -s "$tmp/support/dev/config/.env"
assert "backend env created" test -s "$tmp/backend/.env"
assert "frontend env created" test -s "$tmp/frontend/.env"
assert "env files are private (0600)" test "$(stat -c %a "$tmp/backend/.env" 2>/dev/null || stat -f %Lp "$tmp/backend/.env")" = "600"

stack="$tmp/support/dev/config/.env"
backend="$tmp/backend/.env"
frontend="$tmp/frontend/.env"

for var in DATABASE_URL DATABASE_MIGRATION_URL DATABASE_POOL_SIZE REDIS_URL OIDC_ISSUER OIDC_AUDIENCE \
  OIDC_GROUPS_CLAIM OIDC_ADMIN_GROUP SECRETS_KEY PUBLIC_URL; do
  assert "backend defines $var" test -n "$(val "$backend" "$var")"
done
for var in AUTH_SECRET OIDC_ISSUER OIDC_CLIENT_ID OIDC_CLIENT_SECRET API_INTERNAL_URL PUBLIC_URL; do
  assert "frontend defines $var" test -n "$(val "$frontend" "$var")"
done

assert "app and migrator URLs use different roles" \
  test "$(val "$backend" DATABASE_URL | cut -d: -f2)" != "$(val "$backend" DATABASE_MIGRATION_URL | cut -d: -f2)"
assert "frontend and Authentik share the client secret" \
  test "$(val "$frontend" OIDC_CLIENT_SECRET)" = "$(val "$stack" OIDC_CLIENT_SECRET)"
assert "app password matches the stack" \
  grep -q "flur_app:$(val "$stack" FLUR_APP_PASSWORD)@" "$backend"
assert "SECRETS_KEY decodes to 32 bytes" \
  test "$(val "$backend" SECRETS_KEY | base64 -d 2>/dev/null | wc -c | tr -d ' ')" = "32"
assert "secrets are non-trivial (>= 20 chars)" test "$(val "$stack" POSTGRES_PASSWORD | wc -c)" -ge 20
assert "default ports" grep -q '^FLUR_DEV_POSTGRES_PORT=5432$' "$stack"

before="$(cat "$stack")"
"$setup" >/dev/null
assert "second run keeps existing files" test "$before" = "$(cat "$stack")"

"$setup" --force >/dev/null
assert "--force regenerates secrets" test "$before" != "$(cat "$stack")"

rm -f "$frontend"
assert "partial state is refused without --force" bash -c "! '$setup' >/dev/null 2>&1"

FLUR_DEV_POSTGRES_PORT=15432 FLUR_DEV_AUTHENTIK_PORT=19000 "$setup" --force >/dev/null
assert "port override reaches the stack env" grep -q '^FLUR_DEV_POSTGRES_PORT=15432$' "$stack"
assert "port override reaches DATABASE_URL" grep -q '@localhost:15432/flur$' "$backend"
assert "port override reaches the issuer" grep -q 'OIDC_ISSUER=http://localhost:19000/application/o/flur/$' "$backend"

[[ $fail -eq 0 ]] && echo "test-setup: all passed" || { echo "test-setup: FAILED" >&2; exit 1; }
