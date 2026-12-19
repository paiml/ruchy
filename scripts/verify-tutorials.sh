#!/usr/bin/env bash
set -euo pipefail

RUCHY="${RUCHY:-ruchy}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
EXAMPLES_DIR="${1:-$ROOT/docs/tutorials/examples}"

verify_dir() {
  local dir="$1"
  local count=0
  local f got want

  for f in "$dir"/*.ruchy; do
    if [ ! -e "$f" ]; then
      continue
    fi
    count=$((count + 1))
    "$RUCHY" check "$f" >/dev/null
    got=$("$RUCHY" run "$f")
    if [ ! -f "${f%.ruchy}.out" ]; then
      echo "FAIL: missing ${f%.ruchy}.out" >&2
      return 1
    fi
    want=$(cat "${f%.ruchy}.out")
    if [ "$got" != "$want" ]; then
      echo "FAIL: $f: got '$got', want '$want'" >&2
      return 1
    fi
  done

  if [ "$count" -eq 0 ]; then
    echo "FAIL: zero .ruchy files found in $dir (anti-vacuity)" >&2
    return 1
  fi

  if [ -f "$dir/05_tests.ruchy" ]; then
    "$RUCHY" test "$dir/05_tests.ruchy" >/dev/null
  fi

  if [ -f "$dir/06_skins.ruchy" ]; then
    local base_ir alt_ir ext
    base_ir=$("$RUCHY" ir "$dir/06_skins.ruchy")
    for ext in yaml en voice; do
      alt_ir=$("$RUCHY" ir "$dir/06_skins.$ext")
      if [ "$base_ir" != "$alt_ir" ]; then
        echo "FAIL: IR mismatch between 06_skins.ruchy and 06_skins.$ext" >&2
        return 1
      fi
    done
  fi

  echo "OK: verified $count tutorial examples in $dir"
}

self_test() {
  local tmp
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' RETURN

  # 1. Anti-vacuity: empty directory must fail
  if verify_dir "$tmp" 2>/dev/null; then
    echo "SELF-TEST FAIL: empty dir should fail" >&2
    return 1
  fi

  # 2. Wrong output must fail
  printf 'def main : Int := 1\n' > "$tmp/bad.ruchy"
  printf '2\n' > "$tmp/bad.out"
  if verify_dir "$tmp" 2>/dev/null; then
    echo "SELF-TEST FAIL: wrong output should fail" >&2
    return 1
  fi

  # 3. Syntax error must fail
  printf 'def main : Int := (\n' > "$tmp/bad.ruchy"
  if verify_dir "$tmp" 2>/dev/null; then
    echo "SELF-TEST FAIL: syntax error should fail" >&2
    return 1
  fi

  echo "SELF-TEST PASS: anti-vacuity, wrong-output, and syntax-error rejections verified"
}

if [ "${1:-}" = "--self-test" ]; then
  self_test
else
  verify_dir "$EXAMPLES_DIR"
fi
