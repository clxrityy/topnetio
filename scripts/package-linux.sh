#!/bin/sh
# Build topnet's .rpm and .deb packages for amd64 and arm64.
# Usage: scripts/package-linux.sh VERSION BIN_DIR OUT_DIR
#   BIN_DIR holds amd64/topnet and arm64/topnet (the static musl release builds).
#   OUT_DIR receives the packages. Both must be inside the repository.
# Env: NFPM, the nfpm command (default: nfpm if installed, else the nfpm image
#      through DOCKER, default docker).
set -eu

if [ "$#" -ne 3 ]; then
  echo "usage: $0 VERSION BIN_DIR OUT_DIR" >&2
  exit 64
fi
version="$1"
bins="$2"
out="$3"
stage=target/pkg/stage
nfpm_image=docker.io/goreleaser/nfpm:v2.49.0

if [ -z "${NFPM:-}" ]; then
  if command -v nfpm >/dev/null 2>&1; then
    NFPM=nfpm
  else
    NFPM="${DOCKER:-docker} run --rm -v $PWD:/src -w /src -e ARCH -e VERSION $nfpm_image"
  fi
fi

rm -rf "$stage"
mkdir -p "$stage/completions" "$out"

# Completions and the man page are the same for every architecture: generate
# them with whichever binary runs on this machine.
gen=""
for arch in amd64 arm64; do
  if "$bins/$arch/topnet" --version >/dev/null 2>&1; then
    gen="$bins/$arch/topnet"
    break
  fi
done
if [ -z "$gen" ]; then
  echo "package-linux: neither $bins/amd64/topnet nor $bins/arm64/topnet runs here" >&2
  exit 1
fi
"$gen" completions bash >"$stage/completions/topnet.bash"
"$gen" completions zsh >"$stage/completions/_topnet"
"$gen" completions fish >"$stage/completions/topnet.fish"
"$gen" man | gzip -9n >"$stage/topnet.1.gz"

for arch in amd64 arm64; do
  cp "$bins/$arch/topnet" "$stage/topnet"
  chmod 0755 "$stage/topnet"
  for packager in rpm deb; do
    # Word splitting of NFPM is intended: it may be a docker command line.
    # shellcheck disable=SC2086
    ARCH="$arch" VERSION="$version" $NFPM package \
      --config packaging/nfpm.yaml --packager "$packager" --target "$out/"
  done
done
ls -1 "$out"
