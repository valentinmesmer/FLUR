#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
#
# Activates the repository git hooks (.githooks/): commit-msg and pre-commit.
set -euo pipefail

root="$(git rev-parse --show-toplevel)"
cd "$root"
git config core.hooksPath .githooks
chmod +x .githooks/* support/scripts/*.ts support/scripts/*.sh
echo "git hooks installed (core.hooksPath=.githooks)"
