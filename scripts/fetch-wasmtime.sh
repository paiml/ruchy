#!/usr/bin/env bash
# Puts the wasmtime that wasm/runtime.pin names into a folder, after a check of its SHA-256.
#
# usage: scripts/fetch-wasmtime.sh <folder>
set -euo pipefail
PIN=$(dirname "$0")/../wasm/runtime.pin
VERSION=$(awk '$1 == "version" { print $2 }' "$PIN")
read -r SHA ARCHIVE < <(awk -v t="$(uname -m)-linux" '$1 == t { print $2, $3 }' "$PIN")
case $ARCHIVE in */* | *..* | "") echo "no archive for this machine in $PIN" >&2; exit 1 ;; esac
DIR=$(mktemp -d)
trap 'rm -rf "${DIR:?}"' EXIT
curl -fsSL "https://github.com/bytecodealliance/wasmtime/releases/download/v$VERSION/$ARCHIVE" -o "$DIR/$ARCHIVE"
echo "$SHA  $DIR/$ARCHIVE" | sha256sum -c -
TO=$(realpath -m -- "$1")
mkdir -p "$TO"
tar -xf "$DIR/$ARCHIVE" -C "$TO" --strip-components=1
"$TO/wasmtime" --version
