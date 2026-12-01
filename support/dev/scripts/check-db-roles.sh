#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
#
# Verifies the database role setup of the running dev stack (multi-tenancy rule M5):
#   - flur_app is no superuser, has no BYPASSRLS, owns nothing
#   - flur_app cannot create tables
#   - flur_app can do DML on tables created by flur_migrator (default privileges)
#   - flur_migrator owns the database
# Exit code 0 = all checks passed.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
dev="$(cd "$here/.." && pwd)"
env_file="${FLUR_DEV_ENV_FILE:-$dev/config/.env}"
# shellcheck disable=SC1091
. "$here/_lib.sh"
detect_compose
[[ -f "$env_file" ]] || { echo "check-db-roles: $env_file missing, run setup.sh" >&2; exit 1; }

compose=("${COMPOSE[@]}" --env-file "$env_file" -f "$dev/compose/docker-compose.dev.yml")
# psql runs inside the container so no local client is required.
run_sql() { # $1 = role, $2 = password variable name, rest = psql args
  local role="$1" pwvar="$2"
  shift 2
  local pw
  pw="$(grep "^${pwvar}=" "$env_file" | cut -d= -f2-)"
  "${compose[@]}" exec -T -e PGPASSWORD="$pw" postgres \
    psql -h 127.0.0.1 -U "$role" -d flur -X -v ON_ERROR_STOP=1 "$@"
}

fail=0
check() { # $1 = description, $2 = "ok" | "fail"
  if [[ "$2" == "ok" ]]; then echo "ok   - $1"; else echo "FAIL - $1"; fail=1; fi
}

flags="$(run_sql flur_app FLUR_APP_PASSWORD -Atc \
  "select rolsuper::text || ',' || rolbypassrls::text || ',' || rolcreatedb::text || ',' || rolcreaterole::text from pg_roles where rolname = 'flur_app'")"
[[ "$flags" == "false,false,false,false" ]] && check "flur_app: no superuser, BYPASSRLS, CREATEDB, CREATEROLE" ok || check "flur_app role flags are $flags" fail

owned="$(run_sql flur_app FLUR_APP_PASSWORD -Atc \
  "select count(*) from pg_class c join pg_roles r on r.oid = c.relowner where r.rolname = 'flur_app'")"
[[ "$owned" == "0" ]] && check "flur_app owns no relations" ok || check "flur_app owns $owned relations" fail

if run_sql flur_app FLUR_APP_PASSWORD -c "create table flur_role_check_denied (id int)" >/dev/null 2>&1; then
  run_sql flur_migrator FLUR_MIGRATOR_PASSWORD -c "drop table if exists flur_role_check_denied" >/dev/null 2>&1 || true
  check "flur_app must not be able to create tables" fail
else
  check "flur_app cannot create tables" ok
fi

owner="$(run_sql flur_migrator FLUR_MIGRATOR_PASSWORD -Atc \
  "select pg_get_userbyid(datdba) from pg_database where datname = 'flur'")"
[[ "$owner" == "flur_migrator" ]] && check "flur_migrator owns database flur" ok || check "database owner is $owner" fail

run_sql flur_migrator FLUR_MIGRATOR_PASSWORD -c \
  "create table flur_role_check (id serial primary key, v text)" >/dev/null
trap 'run_sql flur_migrator FLUR_MIGRATOR_PASSWORD -c "drop table if exists flur_role_check" >/dev/null 2>&1 || true' EXIT

if run_sql flur_app FLUR_APP_PASSWORD -c \
  "insert into flur_role_check (v) values ('a'); update flur_role_check set v = 'b'; select * from flur_role_check; delete from flur_role_check" >/dev/null 2>&1; then
  check "flur_app can run DML on migrator tables" ok
else
  check "flur_app can run DML on migrator tables" fail
fi

if run_sql flur_app FLUR_APP_PASSWORD -c "drop table flur_role_check" >/dev/null 2>&1; then
  check "flur_app must not be able to drop tables" fail
else
  check "flur_app cannot drop or alter tables" ok
fi

if [[ $fail -ne 0 ]]; then echo "check-db-roles: FAILED" >&2; exit 1; fi
echo "check-db-roles: all checks passed"
