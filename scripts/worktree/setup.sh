#!/usr/bin/env bash
# Sets up a new worktree, once .env and the build cache are copied into it: its own database in the
# Postgres that the worktrees share, a copy of the primary worktree's, which its seed filled, and the
# ports, database and devices of its end-to-end tests' stack.
# Usage: setup.sh <slug> <port> <database>
set -euo pipefail

primary=$(dirname "$0")/../..
slug=$1
port=$2
database=${3:?Usage: setup.sh <slug> <port> <database>}
web_port=$((port + 1))
expo_port=$((port + 2))
c4_port=$((port + 3))

# .env files from before the web app's, Expo's and LikeC4's dev servers, or the end-to-end tests, lack
# their settings
for name in WEB_PORT RCT_METRO_PORT C4_PORT E2E_PORT E2E_WEB_PORT E2E_METRO_PORT E2E_DATABASE_URL \
  E2E_DEVICE; do
  grep -q "^$name=" .env || echo "$name=" >>.env
done
# The Postgres server's URL, without the database
postgres_url=$(sed -nE 's|^DATABASE_URL=(.*)/[^/]*$|\1|p' .env)
sed -E \
  -e "s|^(DATABASE_URL=.*/).*|\1$database|" \
  -e "s|^PORT=.*|PORT=$port|" \
  -e "s|^WEB_PORT=.*|WEB_PORT=$web_port|" \
  -e "s|^RCT_METRO_PORT=.*|RCT_METRO_PORT=$expo_port|" \
  -e "s|^C4_PORT=.*|C4_PORT=$c4_port|" \
  -e "s|^E2E_PORT=.*|E2E_PORT=$((port + 4))|" \
  -e "s|^E2E_WEB_PORT=.*|E2E_WEB_PORT=$((port + 5))|" \
  -e "s|^E2E_METRO_PORT=.*|E2E_METRO_PORT=$((port + 6))|" \
  -e "s|^E2E_DATABASE_URL=.*|E2E_DATABASE_URL=$postgres_url/$database-test-e2e|" \
  -e "s|^E2E_DEVICE=.*|E2E_DEVICE=watchclub-$slug|" \
  -e "s|^APP_URL=.*|APP_URL=http://$slug.localhost:$web_port|" \
  .env >.env.worktree
mv .env.worktree .env

# mise only loads .env for a trusted config, and trust goes by path
mise trust --quiet mise.toml

# The primary worktree's command, which this branch may not have
mise exec -- pnpm --dir "$primary" dev:shared
mise exec -- pnpm install
# The API client and Expo Router's types aren't committed: generate them now, for the editor
mise exec -- turbo run generate:client generate:routes

# Copies the primary worktree's database, then applies this branch's newer migrations. pg_dump
# copies it while the primary worktree's server uses it, unlike CREATE DATABASE with a template
in_postgres() {
  docker compose --file "$primary/docker-compose.dev.yml" exec -T db "$@"
}
primary_database=$(sed -nE 's|^DATABASE_URL=.*/([^/?]+).*|\1|p' "$primary/.env")
# Into an empty database, also when a setup that failed runs again
in_postgres psql -U postgres --quiet -v ON_ERROR_STOP=1 -v database="$database" <<'SQL'
SET client_min_messages = warning;
DROP DATABASE IF EXISTS :"database";
CREATE DATABASE :"database";
SQL
in_postgres pg_dump -U postgres "$primary_database" |
  in_postgres psql -U postgres --quiet -v ON_ERROR_STOP=1 --dbname "$database" >/dev/null
mise exec -- sqlx migrate run --source apps/server/migrations
