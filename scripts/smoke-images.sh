#!/bin/sh
# Smoke-test the landing page and docs images: run both, fetch pages from each.
# Usage: scripts/smoke-images.sh [site-image] [docs-image]
# Env: DOCKER (default docker), SITE_PORT (18080), DOCS_PORT (18081).
set -eu

site_image="${1:-topnetio-site}"
docs_image="${2:-topnetio-docs}"
docker="${DOCKER:-docker}"
site_port="${SITE_PORT:-18080}"
docs_port="${DOCS_PORT:-18081}"
site_name="topnetio-smoke-site-$$"
docs_name="topnetio-smoke-docs-$$"

cleanup() {
  "$docker" stop "$site_name" "$docs_name" >/dev/null 2>&1 || true
}
trap cleanup EXIT INT TERM

"$docker" run -d --rm --name "$site_name" -p "127.0.0.1:$site_port:8080" "$site_image" >/dev/null
"$docker" run -d --rm --name "$docs_name" -p "127.0.0.1:$docs_port:8080" "$docs_image" >/dev/null

# Wait up to ~10s for nginx to answer on /health.
for port in "$site_port" "$docs_port"; do
  i=0
  until curl -fsS "http://127.0.0.1:$port/health" >/dev/null 2>&1; do
    i=$((i + 1))
    if [ "$i" -ge 20 ]; then
      echo "smoke: nothing answered on port $port" >&2
      exit 1
    fi
    sleep 0.5
  done
done

curl -fsS "http://127.0.0.1:$site_port/" | grep -q '<h1>topnetio</h1>'
curl -fsS -o /dev/null -w '%{http_code} %{redirect_url}\n' "http://127.0.0.1:$site_port/install.sh" \
  | grep -qx '302 https://github.com/clxrityy/topnetio/releases/latest/download/topnet-installer.sh'
curl -fsS "http://127.0.0.1:$docs_port/" | grep -q '<title>Introduction - topnetio'
curl -fsS "http://127.0.0.1:$docs_port/configuration.html" >/dev/null
curl -fsS "http://127.0.0.1:$docs_port/api/" | grep -q 'topnet_core'
curl -fsS "http://127.0.0.1:$docs_port/api/topnet_core/index.html" >/dev/null
echo "smoke: ok"
