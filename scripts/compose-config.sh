#!/bin/sh
# Check every rendered compose file with `docker compose config`.
# Usage: scripts/compose-config.sh [render-dir]    (default .topnet/out)
# Env: DOCKER (default docker).
set -eu

dir="${1:-.topnet/out}"
docker="${DOCKER:-docker}"

files="$(find "$dir" -name compose.yaml | sort)"
if [ -z "$files" ]; then
  echo "compose-config: no compose files under $dir; run make render first" >&2
  exit 1
fi

for file in $files; do
  "$docker" compose -f "$file" config --quiet
  echo "ok $file"
done
