#!/usr/bin/env bash
set -euo pipefail

RUCHY="${RUCHY:-ruchy}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
EXAMPLES_DIR="${1:-$ROOT/docs/tutorials/examples}"
MIN_EXAMPLES="${MIN_EXAMPLES:-6}"

require_ruchy_5() {
  local ver
  ver=$("$RUCHY" --version 2>&1) || {
    echo "FAIL: cannot execute RUCHY=$RUCHY" >&2
    return 1
  }
  case "$ver" in
    "ruchy 5."*) ;;
    *)
      echo "FAIL: expected ruchy 5.x, got: $ver" >&2
      return 1
      ;;
  esac
}

verify_dir() {
  local dir="$1"
  local min_count="${2:-1}"
  local count=0
  local f got want test_out base_ir alt_ir ext req

  require_ruchy_5 || return 1

  for f in "$dir"/*.ruchy; do
    if [ ! -e "$f" ]; then
      continue
    fi
    count=$((count + 1))
    "$RUCHY" check "$f" >/dev/null || {
      echo "FAIL: ruchy check failed on $f" >&2
      return 1
    }
    got=$("$RUCHY" run "$f") || {
      echo "FAIL: ruchy run failed on $f" >&2
      return 1
    }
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

  if [ "$count" -lt "$min_count" ]; then
    echo "FAIL: found $count .ruchy files in $dir (expected >= $min_count)" >&2
    return 1
  fi

  if [ "$min_count" -ge 6 ]; then
    for req in 03_contracts_and_fin.ruchy 05_tests.ruchy 06_skins.ruchy; do
      if [ ! -f "$dir/$req" ]; then
        echo "FAIL: missing required tutorial $dir/$req" >&2
        return 1
      fi
    done
  fi

  if [ -f "$dir/03_contracts_and_fin.ruchy" ]; then
    "$RUCHY" prove "$dir/03_contracts_and_fin.ruchy" >/dev/null || return 1
  fi

  if [ -f "$dir/05_tests.ruchy" ]; then
    test_out=$("$RUCHY" test "$dir/05_tests.ruchy") || return 1
    case "$test_out" in
      *"2 passed, 0 failed"*) ;;
      *)
        echo "FAIL: unexpected ruchy test output: $test_out" >&2
        return 1
        ;;
    esac
  fi

  if [ -f "$dir/06_skins.ruchy" ]; then
    base_ir=$("$RUCHY" ir "$dir/06_skins.ruchy") || return 1
    if [ -z "$base_ir" ]; then
      echo "FAIL: empty IR for 06_skins.ruchy" >&2
      return 1
    fi
    for ext in yaml en voice; do
      alt_ir=$("$RUCHY" ir "$dir/06_skins.$ext") || return 1
      if [ "$base_ir" != "$alt_ir" ]; then
        echo "FAIL: IR mismatch between 06_skins.ruchy and 06_skins.$ext" >&2
        return 1
      fi
    done
  fi

  echo "OK: verified $count tutorial examples in $dir"
}

self_test() {
  require_ruchy_5 || return 1

  local tmp
  tmp=$(mktemp -d)
  if [ -z "$tmp" ] || [ "$tmp" = "/" ]; then echo "SELF-TEST FAIL: invalid tmp" >&2; return 1; fi
  trap 'if [ -n "${tmp:-}" ] && [ "$tmp" != "/" ]; then rm -rf "$tmp"; fi; trap - RETURN' RETURN

  # 1. Positive control: valid example MUST pass
  printf 'def main : Int := 1\n' > "$tmp/good.ruchy"
  printf '1\n' > "$tmp/good.out"
  verify_dir "$tmp" 1 >/dev/null || {
    echo "SELF-TEST FAIL: positive control must pass" >&2
    return 1
  }
  rm -f "$tmp/good.ruchy" "$tmp/good.out"

  # 2. Anti-vacuity: empty directory must fail
  if verify_dir "$tmp" 1 2>/dev/null; then
    echo "SELF-TEST FAIL: empty dir should fail" >&2
    return 1
  fi

  # 3. Wrong output must fail
  printf 'def main : Int := 1\n' > "$tmp/bad.ruchy"
  printf '2\n' > "$tmp/bad.out"
  if verify_dir "$tmp" 1 2>/dev/null; then
    echo "SELF-TEST FAIL: wrong output should fail" >&2
    return 1
  fi

  # 4. Syntax error must fail explicitly on `ruchy check`
  printf 'def main : Int := (\n' > "$tmp/bad.ruchy"
  printf '' > "$tmp/bad.out"
  if "$RUCHY" check "$tmp/bad.ruchy" 2>/dev/null; then
    echo "SELF-TEST FAIL: ruchy check should reject syntax error" >&2
    return 1
  fi
  if verify_dir "$tmp" 1 2>/dev/null; then
    echo "SELF-TEST FAIL: verify_dir should reject syntax error" >&2
    return 1
  fi

  echo "SELF-TEST PASS: version check, positive control, anti-vacuity, wrong-output, and check-rejection verified"
}

if [ "${1:-}" = "--self-test" ]; then
  self_test
else
  verify_dir "$EXAMPLES_DIR" "$MIN_EXAMPLES"
fi
