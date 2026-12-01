#!/bin/sh
# SPDX-License-Identifier: MIT
#
# Creates the FLUR database roles on first start of the postgres container.
#   flur_migrator  owns the database and all objects, runs migrations
#   flur_app       DML only, no ownership, no BYPASSRLS, not superuser (rule M5)
# Required env: FLUR_MIGRATOR_PASSWORD, FLUR_APP_PASSWORD. Optional: FLUR_DB_NAME (default flur).
set -eu

DB="${FLUR_DB_NAME:-flur}"
: "${FLUR_MIGRATOR_PASSWORD:?FLUR_MIGRATOR_PASSWORD is required}"
: "${FLUR_APP_PASSWORD:?FLUR_APP_PASSWORD is required}"

psql -v ON_ERROR_STOP=1 --username "$POSTGRES_USER" --dbname postgres \
  -v migrator_pw="$FLUR_MIGRATOR_PASSWORD" -v app_pw="$FLUR_APP_PASSWORD" -v db="$DB" <<'SQL'
create role flur_migrator login nosuperuser nocreatedb nocreaterole nobypassrls password :'migrator_pw';
create role flur_app      login nosuperuser nocreatedb nocreaterole nobypassrls password :'app_pw';
create database :"db" owner flur_migrator;
revoke all on database :"db" from public;
grant connect on database :"db" to flur_app;
SQL

psql -v ON_ERROR_STOP=1 --username "$POSTGRES_USER" --dbname "$DB" <<'SQL'
revoke all on schema public from public;
alter schema public owner to flur_migrator;
grant usage on schema public to flur_app;
-- Objects created by the migrator are automatically usable by the app role (DML only).
alter default privileges for role flur_migrator in schema public
  grant select, insert, update, delete on tables to flur_app;
alter default privileges for role flur_migrator in schema public
  grant usage, select on sequences to flur_app;
alter default privileges for role flur_migrator in schema public
  grant execute on functions to flur_app;
SQL
