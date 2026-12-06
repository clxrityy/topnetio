#!/bin/sh
# Add packages to the dnf and apt repositories in REPO_DIR and sign them.
# Usage: scripts/publish-pkg-repo.sh REPO_DIR PKG_DIR
#   REPO_DIR is a copy of pkg.topnetio.com (empty the first time); PKG_DIR
#   holds the new .rpm and .deb files. The .rpm files must already be signed.
# Env: PKG_GPG_KEY_ID, the signing key (already imported into gpg, usable
#      without a prompt).
# Needs: createrepo_c, apt-ftparchive (apt-utils), gpg.
#
# Layout written:
#   topnet.asc                    the public signing key
#   rpm/topnet.repo               dnf repo file
#   rpm/*.rpm, rpm/repodata/      dnf repository (repomd.xml.asc signed)
#   deb/topnet.sources            apt sources file
#   deb/pool/main/t/topnet/*.deb  apt pool
#   deb/dists/stable/...          apt metadata (InRelease, Release.gpg signed)
set -eu

if [ "$#" -ne 2 ]; then
  echo "usage: $0 REPO_DIR PKG_DIR" >&2
  exit 64
fi
repo="$1"
pkgs="$2"
key="${PKG_GPG_KEY_ID:?set PKG_GPG_KEY_ID to the signing key}"
here="$(cd "$(dirname "$0")/.." && pwd)"
sign() { gpg --batch --yes --local-user "$key" "$@"; }

mkdir -p "$repo/rpm" "$repo/deb/pool/main/t/topnet"
cp "$pkgs"/*.rpm "$repo/rpm/"
cp "$pkgs"/*.deb "$repo/deb/pool/main/t/topnet/"

# dnf
createrepo_c --update --quiet "$repo/rpm"
rm -f "$repo/rpm/repodata/repomd.xml.asc"
sign --armor --detach-sign "$repo/rpm/repodata/repomd.xml"

# apt
(
  cd "$repo/deb"
  rm -f dists/stable/Release dists/stable/InRelease dists/stable/Release.gpg
  for arch in amd64 arm64; do
    dir="dists/stable/main/binary-$arch"
    mkdir -p "$dir"
    apt-ftparchive --arch "$arch" packages pool >"$dir/Packages"
    gzip -9nkf "$dir/Packages"
  done
  apt-ftparchive \
    -o APT::FTPArchive::Release::Origin=topnet \
    -o APT::FTPArchive::Release::Label=topnet \
    -o APT::FTPArchive::Release::Suite=stable \
    -o APT::FTPArchive::Release::Codename=stable \
    -o "APT::FTPArchive::Release::Architectures=amd64 arm64" \
    -o APT::FTPArchive::Release::Components=main \
    -o "APT::FTPArchive::Release::Description=topnet packages" \
    release dists/stable >Release.tmp
  mv Release.tmp dists/stable/Release
)
sign --clearsign -o "$repo/deb/dists/stable/InRelease" "$repo/deb/dists/stable/Release"
sign --armor --detach-sign -o "$repo/deb/dists/stable/Release.gpg" "$repo/deb/dists/stable/Release"

gpg --batch --armor --export "$key" >"$repo/topnet.asc"
cp "$here/packaging/topnet.repo" "$repo/rpm/topnet.repo"
cp "$here/packaging/topnet.sources" "$repo/deb/topnet.sources"
rpms=$(find "$repo/rpm" -maxdepth 1 -name '*.rpm' | wc -l | tr -d ' ')
debs=$(find "$repo/deb/pool" -name '*.deb' | wc -l | tr -d ' ')
echo "publish-pkg-repo: $rpms rpm, $debs deb"
