#!/usr/bin/env bash
# Puts the wasmtime that wasm/runtime.pin names into a folder, after a check of its SHA-256.
#
# usage: scripts/fetch-wasmtime.sh <folder>
set -euo pipefail
PIN=$(dirname "$0")/../wasm/runtime.pin
VERSION=$(awk '$1 == "version" { print $2 }' "$PIN")
read -r SHA ARCHIVE < <(awk -v t="$(uname -m)-linux" '$1 == t { print $2, $3 }' "$PIN")
DIR=$(mktemp -d)
trap 'rm -rf "$DIR"' EXIT
curl -fsSL "https://github.com/bytecodealliance/wasmtime/releases/download/v$VERSION/$ARCHIVE" -o "$DIR/$ARCHIVE"
echo "$SHA  $DIR/$ARCHIVE" | sha256sum -c -
mkdir -p "$1"
tar -xf "$DIR/$ARCHIVE" -C "$1" --strip-components=1
"$1/wasmtime" --version
