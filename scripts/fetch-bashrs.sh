#!/usr/bin/env bash
# Puts the bashrs that is pinned here into a folder, after a check of its SHA-256.
# The version that a CI runner happens to have can find other errors.
#
# usage: scripts/fetch-bashrs.sh <folder>
set -euo pipefail
VERSION=8.0.0
MACHINE=$(uname -m)
case $MACHINE in
x86_64) SHA=10e539120f9a64ca2776b3471bdf3aba3a27a62928757df1442203dc963de463 ;;
aarch64) SHA=499bdf69c6831659f089c2ae9714d4231d238bcabfc3194d8b4a6442d8eb6da4 ;;
*)
    echo "fetch-bashrs: no archive is pinned for $MACHINE" >&2
    exit 1
    ;;
esac
ARCHIVE=bashrs-v$VERSION-$MACHINE-unknown-linux-musl.tar.gz
DIR=$(mktemp -d)
trap 'rm -rf "${DIR:?}"' EXIT
curl -fsSL "https://github.com/paiml/bashrs/releases/download/v$VERSION/$ARCHIVE" -o "$DIR/$ARCHIVE"
echo "$SHA  $DIR/$ARCHIVE" | sha256sum -c -
TO=$(realpath -m -- "$1")
mkdir -p "$TO"
tar -xf "$DIR/$ARCHIVE" -C "$TO" --strip-components=1
"$TO/bashrs" --version
