#!/usr/bin/env bash
# Starts this worktree's end-to-end test stack, from the same data each time: its database is a fresh
# copy of a template, which the seed fills with the dev catalog. Then starts the stack's server, web
# app and, where the mobile app's tests can run, Expo dev server in process-compose, unless they run.
# The tests run it before they start, see e2e/stack.ts.
# Usage: start.sh
set -euo pipefail

cd "$(dirname "$0")/../.."
source scripts/dev/services.sh
primary=$(dirname "$(git rev-parse --path-format=absolute --git-common-dir)")

# The setting that `.env.example` shows, which the setup of new worktrees sets
: "${E2E_DATABASE_URL:?Add E2E_DATABASE_URL to .env, as .env.example shows}"

if is_external_services && ! command -v psql >/dev/null; then
  echo "The end-to-end tests need psql, Postgres's client, when Postgres runs outside Docker: install" \
    "it, such as with \`apt install postgresql-client\`" >&2
  exit 1
fi

# E2E_DATABASE_URL in three parts, as in <server_url>/<database><url_options>
url_without_options=${E2E_DATABASE_URL%%\?*}
url_options=${E2E_DATABASE_URL#"$url_without_options"}
server_url=${url_without_options%/*}
database=${url_without_options##*/}
template=$database-template

# Runs SQL in a database of the tests' Postgres, with the tests' database name as `:"database"` and
# the template's as `:"template"`
# Usage: sql <database> [<psql option>...]
sql() {
  local connected_database=$1
  shift
  local psql_options=(
    --no-psqlrc --quiet --no-align --tuples-only -v ON_ERROR_STOP=1
    -v database="$database" -v template="$template" "$@"
  )

  if is_external_services; then
    psql "${psql_options[@]}" "$server_url/$connected_database$url_options"
  else
    # The container has psql, so a Mac doesn't need it
    docker compose --file "$primary/docker-compose.dev.yml" exec -T db \
      psql -U postgres --dbname "$connected_database" "${psql_options[@]}"
  fi
}

# Waits until the server ran every job in its queue, and those they queued in turn
wait_for_jobs() {
  while [[ $(sql "$database" <<<"SELECT count(*) FROM jobs WHERE state IN ('available', 'executing')") != 0 ]]; do
    sleep 2
  done
}

# macOS has shasum, and Linux always has sha1sum. Both print the same
sha1() {
  if command -v shasum >/dev/null; then shasum "$@"; else sha1sum "$@"; fi
}

# The dev processes build the server's binary, which the stack's server runs
pnpm --silent dev on server
# The seed's Sources and the server's imports need the dev catalog
pnpm --silent catalog
pnpm --silent dev off e2e-server >/dev/null

# The template's comment keeps a hash of the seed, the migrations and the rules of the Markers that
# filled it, with their names: a migration edited or renamed since would stop the server on a copy
markers=apps/server/src/domain/playback/markers
seed_hash=$(sha1 apps/server/src/bin/seed/*.rs apps/server/migrations/*.sql "$markers.rs" "$markers"/*.rs |
  sha1 | cut -c1-40)
template_hash=$(sql postgres <<<"SELECT shobj_description(oid, 'pg_database') FROM pg_database WHERE datname = :'template'")

if [[ $template_hash != "$seed_hash" ]]; then
  echo "Filling the end-to-end tests' template database with the seed and the dev catalog's import"
  sql postgres <<'SQL'
SET client_min_messages = warning;
DROP DATABASE IF EXISTS :"template";
DROP DATABASE IF EXISTS :"database" WITH (FORCE);
CREATE DATABASE :"database";
SQL
  # Built against the dev database, like the dev server, then run on the tests' database
  (cd apps/server && cargo build --quiet --bin seed)
  DATABASE_URL=$E2E_DATABASE_URL apps/server/target/debug/seed

  # The server runs the imports that the seed queues, then finds the Markers of what they brought in
  pnpm --silent dev on e2e-server
  wait_for_jobs
  sql "$database" <<'SQL'
INSERT INTO jobs (queue, kind, args, priority, max_attempts)
VALUES ('media', 'find_markers', '{}', 0, 1);
SQL
  wait_for_jobs
  pnpm --silent dev off e2e-server >/dev/null
  failed_jobs=$(sql "$database" <<<"SELECT string_agg(DISTINCT kind, ', ') FROM jobs WHERE state = 'failed'")
  if [[ -n $failed_jobs ]]; then
    echo "Filling the template database failed, in the jobs $failed_jobs: see" \
      "process-compose process logs e2e-server" >&2
    exit 1
  fi

  sql postgres -v hash="$seed_hash" <<'SQL'
CREATE DATABASE :"template" TEMPLATE :"database";
COMMENT ON DATABASE :"template" IS :'hash';
SQL
fi

# The template has no connections, so the copy takes a second
sql postgres <<'SQL'
SET client_min_messages = warning;
DROP DATABASE IF EXISTS :"database" WITH (FORCE);
CREATE DATABASE :"database" TEMPLATE :"template";
SQL
# The pictures of the last run's Users
rm -rf tmp/data-e2e/profile_pictures
# The schedules' next runs, which the template keeps, have passed, and would import the catalog again
# during the tests: the server schedules them again from now when it starts
sql "$database" <<<"DELETE FROM job_schedules"

components=(e2e-server e2e-web)
# The mobile apps' tests need a Mac, and Expo takes about 1 GB of memory
if [[ $(uname) == Darwin ]] && ! is_external_services; then
  components+=(e2e-expo)
fi
pnpm --silent dev on "${components[@]}"
