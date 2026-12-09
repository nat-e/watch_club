#!/usr/bin/env bash
# Starts this worktree's end-to-end test stack, from the same data each time: its database is a fresh
# copy of a template, which the seed fills with the dev catalog. Then starts the stack's server, web
# app and Expo dev server in process-compose, unless they run. The tests run it before they start,
# see e2e/stack.ts.
# Usage: start.sh
set -euo pipefail

cd "$(dirname "$0")/../.."
primary=$(dirname "$(git rev-parse --path-format=absolute --git-common-dir)")

# The setting that `.env.example` shows, which the setup of new worktrees sets
: "${E2E_DATABASE_URL:?Add E2E_DATABASE_URL to .env, as .env.example shows}"

database=${E2E_DATABASE_URL##*/}
template=$database-template

# Runs SQL in the Postgres that the worktrees share, with the database name as `:"database"` and the
# template's as `:"template"`
sql() {
  docker compose --file "$primary/docker-compose.dev.yml" exec -T db \
    psql -U postgres --quiet --no-align --tuples-only -v ON_ERROR_STOP=1 \
    -v database="$database" -v template="$template" "$@"
}

# The dev processes build the server's binary, which the stack's server runs
pnpm --silent dev
process-compose project is-ready --wait
# The seed's Sources and the server's imports need the dev catalog
pnpm --silent catalog
process-compose process stop e2e-server >/dev/null 2>&1 || true

# The template's comment keeps a hash of the seed and the migrations that filled it, with their names:
# a migration edited or renamed since would stop the server on a copy
seed_hash=$(shasum apps/server/src/bin/seed/*.rs apps/server/migrations/*.sql | shasum | cut -c1-40)
template_hash=$(sql <<<"SELECT shobj_description(oid, 'pg_database') FROM pg_database WHERE datname = :'template'")

if [[ $template_hash != "$seed_hash" ]]; then
  echo "Filling the end-to-end tests' template database with the seed and the dev catalog's import"
  sql <<'SQL'
SET client_min_messages = warning;
DROP DATABASE IF EXISTS :"template";
DROP DATABASE IF EXISTS :"database" WITH (FORCE);
CREATE DATABASE :"database";
SQL
  # Built against the dev database, like the dev server, then run on the tests' database
  (cd apps/server && cargo build --quiet --features dev-seed --bin seed)
  DATABASE_URL=$E2E_DATABASE_URL apps/server/target/debug/seed

  # The server runs the imports that the seed queues, and the jobs they queue in turn
  process-compose process start e2e-server >/dev/null
  process-compose project is-ready --wait
  while [[ $(sql --dbname "$database" <<<"SELECT count(*) FROM jobs WHERE state IN ('available', 'executing')") != 0 ]]; do
    sleep 2
  done
  process-compose process stop e2e-server >/dev/null
  failed_jobs=$(sql --dbname "$database" <<<"SELECT string_agg(DISTINCT kind, ', ') FROM jobs WHERE state = 'failed'")
  if [[ -n $failed_jobs ]]; then
    echo "The import of the dev catalog failed, in the jobs $failed_jobs: see" \
      "process-compose process logs e2e-server" >&2
    exit 1
  fi

  sql -v hash="$seed_hash" <<'SQL'
CREATE DATABASE :"template" TEMPLATE :"database";
COMMENT ON DATABASE :"template" IS :'hash';
SQL
fi

# The template has no connections, so the copy takes a second
sql <<'SQL'
SET client_min_messages = warning;
DROP DATABASE IF EXISTS :"database" WITH (FORCE);
CREATE DATABASE :"database" TEMPLATE :"template";
SQL
# The schedules' next runs, which the template keeps, have passed, and would import the catalog again
# during the tests: the server schedules them again from now when it starts
sql --dbname "$database" <<<"DELETE FROM job_schedules"

for process in e2e-server e2e-web e2e-expo; do
  if ! process-compose process get "$process" --output json | grep -q '"is_running": true'; then
    process-compose process start "$process" >/dev/null
  fi
done
process-compose project is-ready --wait
