#!/usr/bin/env bash
# Lays out the diagrams of docs/architecture that LikeC4 shouldn't lay out itself, then formats its
# .c4 files. Git ignores the layouts.
# --check validates the model and fails when a .c4 file isn't formatted, without changing it. On the
# rust branch, it also fails while docs/architecture/diffs has a file: a plan, which the pull request
# that adds it applies, and deletes, in its last commit.
# Usage: architecture.sh [--check]
set -euo pipefail

cd "$(dirname "$0")/.."
model=docs/architecture

# Fails when a new element of these diagrams has no place in them
node scripts/architecture-layout.mjs

if [[ "${1:-}" != --check ]]; then
  pnpm exec likec4 format "$model"
  exit
fi

if ! pnpm exec likec4 validate --max-warnings 0 "$model"; then
  echo "The model is invalid." >&2
  exit 1
fi

if ! pnpm exec likec4 format --check "$model"; then
  echo "$model has unformatted .c4 files. Run pnpm fix to format them." >&2
  exit 1
fi

# CI names the branch of a push in GITHUB_REF_NAME, and checks out its commit without a branch
branch=${GITHUB_REF_NAME:-$(git branch --show-current)}
if [[ "$branch" == rust ]] && compgen -G "$model/diffs/*.c4" >/dev/null; then
  echo "$model/diffs has a plan. Apply it with likec4 diff apply, then delete its file." >&2
  exit 1
fi
