#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
#
# Shared helpers, sourced by the other scripts.

# Sets COMPOSE to the Docker Compose v2 command: the plugin ("docker compose") or the standalone binary.
detect_compose() {
  if docker compose version >/dev/null 2>&1; then
    COMPOSE=(docker compose)
  elif command -v docker-compose >/dev/null 2>&1; then
    COMPOSE=(docker-compose)
  else
    echo "Docker Compose v2 is required (docker compose or docker-compose)" >&2
    return 1
  fi
}
