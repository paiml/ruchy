#!/usr/bin/env bash
# Puts the cargo-nextest that is pinned here into a folder, after a check of its SHA-256.
#
# usage: scripts/fetch-nextest.sh <folder>
set -euo pipefail
TAG=cargo-nextest-0.9.154
MACHINE=$(uname -m)
case $MACHINE in
x86_64) SHA=4168dffaa1d41dd9490c7027e4f59fe654d0a139cebcc96bf418d42c7c4b0e31 ;;
aarch64) SHA=991bd6d0abb41769429936b95e3ae3f925e61a6098cc205d73aca3b1bffabe80 ;;
*)
    echo "fetch-nextest: no archive is pinned for $MACHINE" >&2
    exit 1
    ;;
esac
ARCHIVE=$TAG-$MACHINE-unknown-linux-gnu.tar.gz
DIR=$(mktemp -d)
trap 'rm -rf "${DIR:?}"' EXIT
curl -fsSL "https://github.com/nextest-rs/nextest/releases/download/$TAG/$ARCHIVE" -o "$DIR/$ARCHIVE"
echo "$SHA  $DIR/$ARCHIVE" | sha256sum -c -
TO=$(realpath -m -- "$1")
mkdir -p "$TO"
tar -xf "$DIR/$ARCHIVE" -C "$TO"
"$TO/cargo-nextest" nextest --version
