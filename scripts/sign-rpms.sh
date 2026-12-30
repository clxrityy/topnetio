#!/bin/sh
# Sign .rpm files in place.
# Usage: scripts/sign-rpms.sh FILE.rpm...
# Env: PKG_GPG_KEY_ID, the signing key (already imported into gpg, usable
#      without a prompt).
# Needs: rpmsign (Debian and Ubuntu: the rpm package), gpg.
set -eu

if [ "$#" -eq 0 ]; then
  echo "usage: $0 FILE.rpm..." >&2
  exit 64
fi
key="${PKG_GPG_KEY_ID:?set PKG_GPG_KEY_ID to the signing key}"

# Ubuntu's rpm macros don't point at the gpg on PATH.
rpmsign --define "__gpg $(command -v gpg)" --define "_gpg_name $key" --addsign "$@"
