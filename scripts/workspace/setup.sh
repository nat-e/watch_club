#!/usr/bin/env bash
# Sets up the repository in a Sofa workspace, where Postgres, Radarr, Sonarr, Sportarr and Chaptarr
# already run, at their own ports of localhost, and Docker doesn't: the settings, tools, dependencies,
# database, dev catalog, server and seed. Safe to run again: Sofa does at each start of a workspace.
# DEV_SERVICES=external runs it elsewhere, with the same services.
# Usage: setup.sh
set -euo pipefail

cd "$(dirname "$0")/../.."
source scripts/dev/services.sh

if ! is_external_services; then
  echo "This sets up a Sofa workspace: for a worktree, run \`wt switch --create <branch>\`. To run it" \
    "with your own services, set DEV_SERVICES=external" >&2
  exit 1
fi

# The start of the .env this script writes. Any other is a developer's own, such as with API tokens
generated_marker="# Written by scripts/workspace/setup.sh"
if [[ -e .env && $(head -n 1 .env) != "$generated_marker"* ]]; then
  echo "Move .env away first: this script didn't write it, and would replace it" >&2
  exit 1
fi

# mise gives the values of .env priority over the environment's, so the secrets that Sofa sets, such
# as TMDB_API_TOKEN, must stay out of it, even empty
cat >.env.workspace <<EOF
$generated_marker, which replaces it each time it runs. See .env.example
DEV_SERVICES=external
DATABASE_URL=postgres://postgres:postgres@localhost:5432/watch_club
PORT=4100
WEB_PORT=4101
APP_URL=${SOFA_PREVIEW_URL_WEB:-http://localhost:4101}
RCT_METRO_PORT=4102
C4_PORT=4106
E2E_PORT=4107
E2E_WEB_PORT=4108
E2E_METRO_PORT=4109
E2E_DATABASE_URL=postgres://postgres:postgres@localhost:5432/watch_club-test-e2e
E2E_DEVICE=watchclub-sofa
RADARR_URL=http://localhost:7878
SONARR_URL=http://localhost:8989
SPORTARR_URL=http://localhost:1867
CHAPTARR_URL=http://localhost:8789
EOF
mv .env.workspace .env

# mise only loads .env for a trusted config, and trust goes by path
mise trust --quiet mise.toml
mise install

# A workspace that stopped, or a copy of one, leaves the socket of a process-compose that's gone
if [[ -e .process-compose.sock ]] && ! mise exec -- process-compose project state >/dev/null 2>&1; then
  rm -f .process-compose.sock
fi

mise exec -- pnpm dev:shared
mise exec -- pnpm install --prefer-offline
# The API client and Expo Router's types aren't committed: generate them now, for the editor
mise exec -- turbo run generate:client generate:routes
mise exec -- sqlx database setup --source apps/server/migrations
mise exec -- pnpm catalog
mise exec -- cargo build --manifest-path apps/server/Cargo.toml --bins
mise exec -- apps/server/target/debug/seed
