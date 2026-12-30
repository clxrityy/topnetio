#!/bin/sh
# Test the release packaging without a release: build the .rpm and .deb, sign
# them with a throwaway key, publish them to a local copy of pkg.topnetio.com,
# install them from it with dnf (Fedora) and apt (Debian), and build and run
# the container image.
# Usage: scripts/smoke-packages.sh TOPNET_BINARY
#   TOPNET_BINARY is a static Linux build for this machine's architecture.
# Env: DOCKER (default docker).
# Needs: Linux, docker, gpg, rpmsign, createrepo_c, apt-ftparchive.
set -eu

if [ "$#" -ne 1 ]; then
  echo "usage: $0 TOPNET_BINARY" >&2
  exit 64
fi
docker="${DOCKER:-docker}"
case "$(uname -m)" in
  x86_64) arch=amd64 ;;
  aarch64 | arm64) arch=arm64 ;;
  *) echo "smoke-packages: unsupported machine $(uname -m)" >&2; exit 1 ;;
esac

work=target/pkg/smoke
net="topnet-smoke-$$"
rm -rf "$work"
# image/ is laid out like packaging/, the image's build context.
mkdir -p "$work/image/bin/$arch" "$work/repo" "$work/log"
install -m 0755 "$1" "$work/image/bin/$arch/topnet"
version=$("$work/image/bin/$arch/topnet" --version | cut -d' ' -f2)

# Not under $work: gpg-agent's socket path has to be short.
GNUPGHOME=$(mktemp -d)
export GNUPGHOME
cleanup() {
  "$docker" rm -f "$net-repo" >/dev/null 2>&1 || true
  "$docker" network rm "$net" >/dev/null 2>&1 || true
  gpgconf --kill gpg-agent >/dev/null 2>&1 || true
  rm -rf "$GNUPGHOME"
}
trap cleanup EXIT INT TERM

# The same gpg setup as linux-packages.yml: a passphrase, and no prompt.
(
  umask 077
  printf 'smoke' >"$GNUPGHOME/passphrase"
  printf 'batch\npinentry-mode loopback\npassphrase-file %s/passphrase\n' "$GNUPGHOME" \
    >"$GNUPGHOME/gpg.conf"
)
gpg --quiet --quick-gen-key 'topnet smoke test' rsa4096 sign 1d
PKG_GPG_KEY_ID=$(gpg --list-secret-keys --with-colons | awk -F: '/^fpr:/ { print $10; exit }')
export PKG_GPG_KEY_ID

ARCHES="$arch" sh scripts/package-linux.sh "$version" "$work/image/bin" "$work/out"
sh scripts/sign-rpms.sh "$work/out"/*.rpm
sh scripts/publish-pkg-repo.sh "$work/repo" "$work/out"

# Serve it, with the repo files pointing here instead of at pkg.topnetio.com.
for file in "$work/repo/rpm/topnet.repo" "$work/repo/deb/topnet.sources"; do
  sed 's#https://pkg\.topnetio\.com#http://repo:8080#' "$file" >"$work/edited"
  cp "$work/edited" "$file"
done
"$docker" network create "$net" >/dev/null
"$docker" run -d --name "$net-repo" --network "$net" --network-alias repo \
  -v "$PWD/$work/repo:/usr/share/nginx/html:ro" \
  docker.io/nginxinc/nginx-unprivileged:stable-alpine >/dev/null

# The clients use only this repository, not the distribution's mirrors. The
# signature checks stay on, as topnet.repo and topnet.sources set them.
try_dnf() {
  # shellcheck disable=SC2016
  "$docker" run --rm --network "$net" docker.io/library/fedora:latest sh -euc '
    curl -fsS --retry 10 --retry-connrefused -o /etc/yum.repos.d/topnet.repo http://repo:8080/rpm/topnet.repo
    dnf install -y --repo=topnet topnet
    [ "$(topnet --version)" = "topnet $1" ]
    test -s /usr/share/bash-completion/completions/topnet
  ' sh "$version"
}

try_apt() {
  # shellcheck disable=SC2016
  "$docker" run --rm --network "$net" \
    -v "$PWD/$work/repo/topnet.asc:/etc/apt/keyrings/topnet.asc:ro" \
    -v "$PWD/$work/repo/deb/topnet.sources:/etc/apt/sources.list.d/topnet.sources:ro" \
    docker.io/library/debian:stable-slim sh -euc '
      rm -f /etc/apt/sources.list /etc/apt/sources.list.d/debian.sources
      apt-get -o Acquire::Retries=5 update
      apt-get install -y topnet
      [ "$(topnet --version)" = "topnet $1" ]
    ' sh "$version"
}

try_image() {
  "$docker" build -f packaging/Dockerfile -t topnet-smoke "$work/image"
  cp -R examples/estate "$work/estate"
  "$docker" run --rm -v "$PWD/$work/estate:/estate:ro" topnet-smoke validate
  "$docker" run --rm --user "$(id -u):$(id -g)" -v "$PWD/$work/estate:/estate" topnet-smoke render
  test -s "$work/estate/.topnet/out/vps1/_host/compose.yaml"
}

# All three at once; each logs to its own file.
try_dnf >"$work/log/dnf" 2>&1 &
dnf=$!
try_apt >"$work/log/apt" 2>&1 &
apt=$!
try_image >"$work/log/image" 2>&1 &
image=$!

failed=""
wait "$dnf" || failed="$failed dnf"
wait "$apt" || failed="$failed apt"
wait "$image" || failed="$failed image"
for name in $failed; do
  echo "--- $name failed:" >&2
  cat "$work/log/$name" >&2
done
[ -z "$failed" ] || exit 1
echo "smoke-packages: ok (topnet $version from dnf, apt and the image)"
