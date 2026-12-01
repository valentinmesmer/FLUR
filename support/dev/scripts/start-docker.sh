#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
#
# Starts the development dependencies (postgres, valkey, authentik) and waits until healthy.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
dev="$(cd "$here/.." && pwd)"
env_file="$dev/config/.env"
# shellcheck disable=SC1091
. "$here/_lib.sh"
detect_compose

[[ -f "$env_file" ]] || { echo "start: $env_file missing, run support/dev/setup.sh first" >&2; exit 1; }

compose=("${COMPOSE[@]}" --env-file "$env_file" -f "$dev/compose/docker-compose.dev.yml")

"${compose[@]}" up -d --wait --wait-timeout 300

set -a
# shellcheck disable=SC1090
. "$env_file"
set +a

discovery="http://localhost:${FLUR_DEV_AUTHENTIK_PORT}/application/o/flur/.well-known/openid-configuration"
echo "start: waiting for the Authentik blueprint (discovery document)"
for _ in $(seq 1 90); do
  if curl -fsS "$discovery" >/dev/null 2>&1; then
    echo "start: ready – $discovery"
    exit 0
  fi
  sleep 2
done
echo "start: discovery URL not reachable: $discovery" >&2
"${compose[@]}" logs --tail 50 authentik-worker >&2 || true
exit 1
