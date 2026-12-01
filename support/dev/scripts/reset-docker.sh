#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
#
# Stops the development stack and DELETES its volumes (databases, Authentik state).
# Pass "--yes" to skip the confirmation. Env files are kept.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
dev="$(cd "$here/.." && pwd)"
env_file="$dev/config/.env"
# shellcheck disable=SC1091
. "$here/_lib.sh"
detect_compose

if [[ "${1:-}" != "--yes" ]]; then
  read -r -p "This deletes all development data (volumes). Continue? [y/N] " answer
  [[ "$answer" == "y" || "$answer" == "Y" ]] || { echo "reset: aborted"; exit 1; }
fi

args=(-f "$dev/compose/docker-compose.dev.yml")
[[ -f "$env_file" ]] && args=(--env-file "$env_file" "${args[@]}")

# Without an env file the required variables are unset; supply dummies so down still parses.
POSTGRES_PASSWORD=x FLUR_MIGRATOR_PASSWORD=x FLUR_APP_PASSWORD=x AUTHENTIK_DB_PASSWORD=x \
AUTHENTIK_SECRET_KEY=x AUTHENTIK_BOOTSTRAP_PASSWORD=x OIDC_CLIENT_SECRET=x \
  "${COMPOSE[@]}" "${args[@]}" down --volumes --remove-orphans
echo "reset: stack removed; run support/dev/setup.sh --force (optional) and start-docker.sh"
