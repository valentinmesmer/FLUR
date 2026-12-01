#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
#
# Runs the backend with the configuration from backend/.env (the server itself reads only the
# environment). Needs the dev stack (start-docker.sh). Extra arguments go to the server.
set -euo pipefail

backend="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../../backend" && pwd)"

[[ -f "$backend/.env" ]] || { echo "start: $backend/.env missing, run support/dev/setup.sh first" >&2; exit 1; }

set -a
# shellcheck disable=SC1091
. "$backend/.env"
set +a

cd "$backend"
exec cargo run -p flur-server -- "$@"
