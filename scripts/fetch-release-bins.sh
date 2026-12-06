#!/bin/sh
# Download the Linux release binaries of TAG, verify their checksums, and
# unpack them as DIR/amd64/topnet and DIR/arm64/topnet.
# Usage: scripts/fetch-release-bins.sh TAG DIR
# Needs: gh (authenticated through GH_TOKEN), sha256sum, tar with xz.
set -eu

if [ "$#" -ne 2 ]; then
  echo "usage: $0 TAG DIR" >&2
  exit 64
fi
tag="$1"
dir="$2"
dl="$dir/download"

rm -rf "$dl"
mkdir -p "$dl"
gh release download "$tag" --dir "$dl" \
  --pattern 'topnet-x86_64-unknown-linux-musl.tar.xz' \
  --pattern 'topnet-aarch64-unknown-linux-musl.tar.xz' \
  --pattern 'sha256.sum'
(cd "$dl" && sha256sum --check --ignore-missing --strict sha256.sum)

for pair in amd64:x86_64 arm64:aarch64; do
  arch="${pair%%:*}"
  triple="${pair#*:}-unknown-linux-musl"
  mkdir -p "$dl/$arch" "$dir/$arch"
  tar -xJf "$dl/topnet-$triple.tar.xz" -C "$dl/$arch"
  bin=$(find "$dl/$arch" -type f -name topnet | head -n 1)
  if [ -z "$bin" ]; then
    echo "fetch-release-bins: no topnet binary in topnet-$triple.tar.xz" >&2
    exit 1
  fi
  install -m 0755 "$bin" "$dir/$arch/topnet"
done
echo "fetch-release-bins: $tag -> $dir/amd64/topnet, $dir/arm64/topnet"
