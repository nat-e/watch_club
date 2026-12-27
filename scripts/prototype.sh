#!/usr/bin/env bash
# Creates a prototype in apps/web/prototypes, which Git ignores: its prototype.json, and its first
# page, index.tsx, copied from apps/web/src/components/prototypes/template.tsx.
#
#   pnpm prototype <name>
#     <name> names its folder and its address, such as browse-layout.
set -euo pipefail
cd "$(dirname "$0")/.."

name="${1:-}"
if [[ ! "$name" =~ ^[a-z][a-z0-9]*(-[a-z0-9]+)*$ ]]; then
  echo "Usage: pnpm prototype <name>, such as browse-layout, in lowercase letters, digits and hyphens" >&2
  exit 1
fi
folder="apps/web/prototypes/$name"
if [ -e "$folder" ]; then
  echo "$folder already exists" >&2
  exit 1
fi

mkdir -p "$folder"
cp apps/web/src/components/prototypes/template.tsx "$folder/index.tsx"
# browse-layout becomes "Browse layout"
title="$(echo "$name" | tr '-' ' ' | awk '{ print toupper(substr($0, 1, 1)) substr($0, 2) }')"
cat > "$folder/prototype.json" << EOF
{
  "name": "$title",
  "level": "reshape",
  "description": "Replace this with the screen's goal and what this round compares."
}
EOF

echo "Created $folder"
echo "Open ${APP_URL:-the app}/dev/prototypes/$name"
