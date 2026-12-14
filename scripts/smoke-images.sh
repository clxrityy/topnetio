#!/bin/sh
# Smoke-test the site image: run it, fetch pages as topnetio.com and as
# docs.topnetio.com.
# Usage: scripts/smoke-images.sh [site-image]
# Env: DOCKER (default docker), SITE_PORT (18080).
set -eu

site_image="${1:-topnetio-site}"
docker="${DOCKER:-docker}"
port="${SITE_PORT:-18080}"
name="topnetio-smoke-site-$$"
base="http://127.0.0.1:$port"

cleanup() {
  "$docker" stop "$name" >/dev/null 2>&1 || true
}
trap cleanup EXIT INT TERM

"$docker" run -d --rm --name "$name" -p "127.0.0.1:$port:8080" "$site_image" >/dev/null

# Wait up to ~10s for nginx to answer on /health.
i=0
until curl -fsS "$base/health" >/dev/null 2>&1; do
  i=$((i + 1))
  if [ "$i" -ge 20 ]; then
    echo "smoke: nothing answered on port $port" >&2
    exit 1
  fi
  sleep 0.5
done

fail() {
  echo "smoke: $*" >&2
  exit 1
}

# topnetio.com
site() { curl -fsS -H 'Host: topnetio.com' "$@"; }
site "$base/" | grep -q '<h1 id="topnetio">topnetio</h1>' || fail "home page"
site "$base/examples/hbd/" | grep -q 'hl-property' || fail "highlighted example"
site "$base/style.css" >/dev/null || fail "stylesheet"
site "$base/favicon.svg" >/dev/null || fail "favicon"
site -o /dev/null -w '%{http_code} %{redirect_url}\n' "$base/install.sh" \
  | grep -qx '302 https://github.com/clxrityy/topnetio/releases/latest/download/topnet-installer.sh' \
  || fail "install.sh redirect"
code=$(curl -sS -o /dev/null -w '%{http_code}' -H 'Host: topnetio.com' "$base/nope/")
[ "$code" = 404 ] || fail "missing page answered $code"
csp=$(site -o /dev/null -D - "$base/" | grep -i '^content-security-policy:')
case "$csp" in
  *unsafe-inline*) fail "CSP allows inline code: $csp" ;;
  "") fail "no CSP" ;;
esac

# docs.topnetio.com
docs() { curl -fsS -H 'Host: docs.topnetio.com' "$@"; }
docs "$base/api/" | grep -q 'topnet_core' || fail "api index"
docs "$base/api/topnet_core/index.html" >/dev/null || fail "topnet_core docs"
docs -o /dev/null -w '%{http_code} %{redirect_url}\n' "$base/configuration.html" \
  | grep -qx '301 https://topnetio.com/configuration/' || fail "old guide redirect"
docs -o /dev/null -w '%{http_code} %{redirect_url}\n' "$base/" \
  | grep -qx '301 https://topnetio.com/' || fail "docs root redirect"

echo "smoke: ok"
