#!/usr/bin/env bash
# Two clean release builds of `ruchy`, side by side, give the same file. For a release.
#
# usage:
#   scripts/check-double-build.sh [jobs of each build]
#   scripts/check-double-build.sh --self-test
set -euo pipefail

compare_builds() {
  local bin_a=$1
  local bin_b=$2
  local base_dir=$3
  if [ ! -f "$bin_a" ] || [ ! -f "$bin_b" ]; then
    echo "error: missing build artifact ($bin_a or $bin_b)" >&2
    return 1
  fi
  if [ ! -s "$bin_a" ] || [ ! -s "$bin_b" ]; then
    echo "error: empty build artifact ($bin_a or $bin_b)" >&2
    return 1
  fi
  sha256sum "$bin_a" "$bin_b" | sed "s#$base_dir/##" || return 1
  cmp "$bin_a" "$bin_b" || return 1
  echo "the same file twice"
}

self_test() {
  local out status
  DIR=$(mktemp -d "${TMPDIR:-/tmp}/ruchy-twice-selftest.XXXXXX")
  trap 'rm -rf "${DIR:?}"' EXIT
  mkdir -p "$DIR/a/release" "$DIR/b/release"

  # Positive control: two identical non-empty files.
  printf 'identical-binary-payload\n' >"$DIR/a/release/ruchy"
  printf 'identical-binary-payload\n' >"$DIR/b/release/ruchy"
  status=0
  out=$(compare_builds "$DIR/a/release/ruchy" "$DIR/b/release/ruchy" "$DIR" 2>&1) || status=$?
  if [ "$status" -ne 0 ] || [[ "$out" != *"the same file twice"* ]]; then
    echo "check-double-build self-test: positive control failed (status=$status, out=$out)" >&2
    return 1
  fi

  # Negative control 1: divergent non-empty files.
  printf 'different-binary-payload\n' >"$DIR/b/release/ruchy"
  if compare_builds "$DIR/a/release/ruchy" "$DIR/b/release/ruchy" "$DIR" >/dev/null 2>&1; then
    echo "check-double-build self-test: divergent binaries unexpectedly passed" >&2
    return 1
  fi

  # Negative control 2: missing binary.
  rm -f "$DIR/b/release/ruchy"
  if compare_builds "$DIR/a/release/ruchy" "$DIR/b/release/ruchy" "$DIR" >/dev/null 2>&1; then
    echo "check-double-build self-test: missing binary unexpectedly passed" >&2
    return 1
  fi

  # Negative control 3: anti-vacuity (two empty 0-byte files).
  : >"$DIR/a/release/ruchy"
  : >"$DIR/b/release/ruchy"
  if compare_builds "$DIR/a/release/ruchy" "$DIR/b/release/ruchy" "$DIR" >/dev/null 2>&1; then
    echo "check-double-build self-test: empty files unexpectedly passed" >&2
    return 1
  fi

  echo "check-double-build: self-test passed"
}

if [ "${1:-}" = "--self-test" ]; then
  self_test
  exit 0
fi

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
compare_builds "$DIR/a/release/ruchy" "$DIR/b/release/ruchy" "$DIR"
