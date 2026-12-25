#!/usr/bin/env bash
# Two clean release builds of `ruchy`, side by side, give the same file. For a release.
#
# usage: scripts/check-double-build.sh [jobs of each build]
set -euo pipefail
cd "$(dirname "$0")/.."
DIR=$(mktemp -d "${TMPDIR:-/tmp}/ruchy-twice.XXXXXX")
trap 'rm -rf "${DIR:?}"' EXIT
build() {
  CARGO_TARGET_DIR=$DIR/$1 cargo build --release --locked --bin ruchy -j "$2" >"$DIR/$1.log" 2>&1 ||
    { tail -n 20 "$DIR/$1.log" >&2; return 1; }
}
build a "${1:-4}" &
first=$!
build b "${1:-4}"
wait "$first"
sha256sum "$DIR"/{a,b}/release/ruchy | sed "s#$DIR/##"
cmp "$DIR/a/release/ruchy" "$DIR/b/release/ruchy"
echo "the same file twice"
