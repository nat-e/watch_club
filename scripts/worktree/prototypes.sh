#!/usr/bin/env bash
# Keeps a worktree's prototypes (apps/web/prototypes, ignored by Git) from being lost. Run from the
# worktree. `wt step copy-ignored` copies the primary worktree's prototypes into a new worktree.
#
#   prototypes.sh snapshot
#     Records the copied prototypes' checksums in apps/web/prototypes/.base-checksums.
#
#   prototypes.sh save <primary worktree path>
#     Before the worktree is removed, copies its new and changed prototypes back to the primary
#     worktree. A prototype that only changed in the primary worktree since the snapshot is left
#     alone. Prototypes deleted in this worktree stay in the primary worktree.
#
#     Only a merged branch's prototypes replace the primary copy. When one changed in both
#     worktrees, the newer copy wins and the other one is kept next to it, as
#     <file>.before-<branch>.<time>.bak (the primary worktree's) or
#     <file>.from-<branch>.<time>.bak (this worktree's). An unmerged branch's prototypes are all
#     kept as <file>.from-<branch>.<time>.bak. <time> is when the worktree is removed, such as
#     20250131-142501, followed by -2, -3… when that name is taken: no backup replaces another.
set -euo pipefail

folder=apps/web/prototypes
checksums=$folder/.base-checksums

snapshot() {
  [ -d "$folder" ] || return 0
  (cd "$folder" && find . -type f ! -name .base-checksums -exec shasum -a 256 -- {} + > .base-checksums)
}

checksum() { shasum -a 256 "$1" | cut -d ' ' -f 1; }

checksum_at_snapshot() {
  awk -v name="$1" '$2 == name || $2 == "./" name { print $1 }' "$checksums" 2> /dev/null || true
}

# Copies $1 to $2.bak, or to $2-2.bak, $2-3.bak… when that name is taken, so that no backup replaces
# another: the same branch may be removed twice in a second, and branches such as feature/x and
# feature-x share a name.
backup() {
  local path="$2.bak" number=1
  while [ -e "$path" ]; do
    number=$((number + 1))
    path="$2-$number.bak"
  done
  cp -p "$1" "$path"
}

# worktrunk counts a branch as merged when merging it would add nothing, which also catches squash
# merges. Uncommitted changes are lost with the worktree, so they make the branch unmerged.
merged() {
  local branch="$1"
  [ -z "$(git status --porcelain)" ] &&
    wt list --format=json | jq -e --arg branch "$branch" \
      '.items[] | select(.branch == $branch) | .default_branch.integration != null' > /dev/null
}

save() {
  local primary="$1/$folder" branch suffix stamp
  branch="$(git branch --show-current)"
  suffix="${branch//\//-}"
  stamp="$(date +%Y%m%d-%H%M%S)"
  [ -d "$folder" ] || return 0

  mkdir -p "$primary"
  local is_merged=false
  if merged "$branch"; then is_merged=true; fi

  while IFS= read -r -d '' file; do
    local name target copied
    name="${file#"$folder"/}"
    target="$primary/$name"
    copied="$(checksum_at_snapshot "$name")"
    mkdir -p "$(dirname "$target")"

    if [ "$(checksum "$file")" = "$copied" ] || cmp -s "$file" "$target"; then
      continue
    elif [ "$is_merged" = false ]; then
      backup "$file" "$target.from-$suffix.$stamp"
    elif [ ! -e "$target" ] || [ "$(checksum "$target")" = "$copied" ]; then
      cp -p "$file" "$target"
    elif [ "$file" -nt "$target" ]; then
      backup "$target" "$target.before-$suffix.$stamp"
      cp -p "$file" "$target"
    else
      backup "$file" "$target.from-$suffix.$stamp"
    fi
  done < <(find "$folder" -type f ! -name .base-checksums -print0)
}

case "$1" in
  snapshot) snapshot ;;
  save) save "$2" ;;
esac
