#!/usr/bin/env bash
# Waits until the dev Postgres accepts connections. Starts it first, in the Docker that the worktrees
# share, unless something else runs it: see services.sh.
# Usage: postgres.sh
set -euo pipefail

cd "$(dirname "$0")/../.."
source scripts/dev/services.sh

if ! is_external_services; then
  exec docker compose \
    --file "$(git rev-parse --path-format=absolute --git-common-dir)/../docker-compose.dev.yml" \
    up --detach --wait
fi

: "${DATABASE_URL:?Add DATABASE_URL to .env, as .env.example shows}"
timeout_seconds=30

# Without Postgres's client tools, a server that listens has to do
accepts_connections() {
  if command -v pg_isready >/dev/null; then
    pg_isready --quiet --timeout 1 --dbname "$DATABASE_URL"
  else
    node --input-type=module -e '
      import {createConnection} from "node:net";

      const {hostname, port} = new URL(process.env.DATABASE_URL);
      // URLs put IPv6 addresses in brackets, which connections do not take
      const host = hostname.replace(/^\[|\]$/g, "");
      createConnection({host, port: Number(port || 5432), timeout: 1000})
        .on("connect", () => process.exit(0))
        .on("error", () => process.exit(1))
        .on("timeout", () => process.exit(1));
    '
  fi
}

deadline=$((SECONDS + timeout_seconds))
until accepts_connections; do
  if ((SECONDS >= deadline)); then
    echo "Postgres didn't accept connections at DATABASE_URL within $timeout_seconds seconds" >&2
    exit 1
  fi
  sleep 1
done
