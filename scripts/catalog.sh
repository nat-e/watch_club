#!/usr/bin/env bash
# Runs the dev catalog, which the worktrees share: the Radarr, Sonarr, Sportarr and Chaptarr of the
# `catalog` profile of docker-compose.dev.yml, filled with the clips and ebooks of dev/catalog/media
# from a snapshot the first time.
# --reset restores the clips and the snapshot again, which undoes every change to them.
# When something else runs the apps, see dev/services.sh, it only restores the clips.
# Usage: catalog.sh [--reset]
set -euo pipefail

# shellcheck source=scripts/dev/services.sh
source "$(dirname "$0")/dev/services.sh"

# The worktrees share one catalog, so it comes from the primary worktree, whichever runs this
cd "$(dirname "$(git -C "$(dirname "$0")" rev-parse --path-format=absolute --git-common-dir)")"
# The clips, which docker-compose.dev.yml mounts in the apps
media=$PWD/tmp/catalog
# Written once a restore succeeds, so that the next run tries again after a failure
restored=$media/.restored
apps=(radarr sonarr sportarr chaptarr)

compose() {
  docker compose --file docker-compose.dev.yml --profile catalog "$@"
}

# Replaces the clips. Keeps their folder, as deleting it would cut off the containers that mount it
restore_media() {
  # Clones of the files in Git LFS's store, which the worktrees share, take no extra disk space on
  # APFS, Btrfs or XFS
  local clone=(cp --reflink=auto)
  if [[ $(uname) == Darwin ]]; then clone=(cp -c); fi
  mkdir -p "$media"
  find "$media" -mindepth 1 -delete
  # .lfsconfig keeps the clips out of clones and fetches
  git lfs fetch --include 'dev/catalog/media/**' --exclude ''
  git lfs ls-files --long --include 'dev/catalog/media/**' HEAD |
    while read -r oid _ path; do
      target=$media/${path#dev/catalog/media/}
      mkdir -p "$(dirname "$target")"
      "${clone[@]}" ".git/lfs/objects/${oid:0:2}/${oid:2:2}/$oid" "$target"
    done
}

# Replaces the clips, and the apps' data with the snapshot's: the Docker volumes
# watch_club_rs_<app>_snapshot
restore_in_docker() {
  for app in "${apps[@]}"; do
    if ! docker volume inspect "watch_club_rs_${app}_snapshot" >/dev/null 2>&1; then
      echo "The catalog's snapshot volume watch_club_rs_${app}_snapshot is missing: copy it from" \
        "the snapshot of the Elixir app's mix dev.catalog.seed, or for Chaptarr make it as" \
        "docs/dev.md says" >&2
      exit 1
    fi
  done
  compose rm --stop --force "${apps[@]}"

  restore_media
  for app in "${apps[@]}"; do
    compose run --rm --no-deps --no-TTY --volume "watch_club_rs_${app}_snapshot:/snapshot:ro" \
      --entrypoint sh "$app" -c 'find /config -mindepth 1 -delete && cp -a /snapshot/. /config/'
  done
}

case ${1:-} in
  "") ;;
  --reset) rm -f "$restored" ;;
  *)
    echo "Usage: $0 [--reset]" >&2
    exit 1
    ;;
esac

if is_external_services; then
  if [[ ! -e $restored ]]; then
    restore_media
    touch "$restored"
  fi
  if [[ ${1:-} == --reset ]]; then
    echo "Restored the clips. What runs Radarr, Sonarr, Sportarr and Chaptarr manages their data:" \
      "reset it there"
  fi
  exit
fi

if [[ ! -e $restored ]]; then
  restore_in_docker
  touch "$restored"
fi
compose up --detach "${apps[@]}"
