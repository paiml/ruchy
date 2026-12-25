#!/usr/bin/env bash
# Puts the Lean that lean/lean.pin names into a folder, after a check of its SHA-256.
#
# usage: scripts/fetch-lean.sh <folder>
#
# Of its library only `Init` is there, a fifth of the whole: Ruchy's proofs import nothing else,
# and Lean stops at an import that it does not find. To build with `lake`, take the whole archive.
set -euo pipefail
PIN=$(dirname "$0")/../lean/lean.pin
VERSION=$(awk '$1 == "version" { print $2 }' "$PIN")
read -r SHA ARCHIVE < <(awk -v t="$(uname -m)-linux" '$1 == t { print $2, $3 }' "$PIN")
case $ARCHIVE in */* | *..* | "") echo "no archive for this machine in $PIN" >&2; exit 1 ;; esac
DIR=$(mktemp -d)
trap 'rm -rf "${DIR:?}"' EXIT
curl -fsSL "https://github.com/leanprover/lean4/releases/download/v$VERSION/$ARCHIVE" -o "$DIR/$ARCHIVE"
echo "$SHA  $DIR/$ARCHIVE" | sha256sum -c -
TO=$(realpath -m -- "$1")
mkdir -p "$TO"
tar --zstd -xf "$DIR/$ARCHIVE" -C "$TO" --strip-components=1 \
    --exclude='*/lib/lean/Lean' --exclude='*/lib/lean/Std' --exclude='*/lib/lean/Lake' --exclude='*.a'
"$TO/bin/lean" --version | tee /dev/stderr | grep -qF "version $VERSION,"
