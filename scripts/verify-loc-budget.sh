#!/usr/bin/env bash
# Enforce Unified Spec v3.1 Rule 2 & FALSIFY-RUCHY-07:
#   - src/**/*.rs total LOC <= --max-total, only when specified (the fixed
#     total of 46,000 was retired in v5.21.0 for performance caps)
#   - Every src/**/*.rs file <= 2,000 LOC
#   - Anti-vacuity: 0 files in src/ fails
#   - Anti-evasion: no include!() pointing outside src/
#
# Usage:
#   bash scripts/verify-loc-budget.sh [--src-dir <dir>] [--max-total <N>] [--max-file <N>]
#   bash scripts/verify-loc-budget.sh --self-test
set -euo pipefail

SRC_DIR="src"
MAX_TOTAL=""
MAX_FILE=2000
SELF_TEST=0

while [ "$#" -gt 0 ]; do
  case "$1" in
    --self-test) SELF_TEST=1; shift ;;
    --src-dir) [ "$#" -ge 2 ] || { echo "verify-loc-budget: --src-dir needs value" >&2; exit 2; }; SRC_DIR="$2"; shift 2 ;;
    --max-total) [ "$#" -ge 2 ] || { echo "verify-loc-budget: --max-total needs value" >&2; exit 2; }; MAX_TOTAL="$2"; shift 2 ;;
    --max-file) [ "$#" -ge 2 ] || { echo "verify-loc-budget: --max-file needs value" >&2; exit 2; }; MAX_FILE="$2"; shift 2 ;;
    -h|--help)
      echo "usage: $0 [--self-test] [--src-dir <dir>] [--max-total <N>] [--max-file <N>]"
      exit 0
      ;;
    *) echo "verify-loc-budget: unknown arg $1" >&2; exit 2 ;;
  esac
done

check_dir() {
  local dir="$1"
  local max_tot="$2"
  local max_f="$3"
  if [ ! -d "$dir" ]; then
    echo "FAIL verify-loc-budget: missing dir $dir" >&2
    return 1
  fi
  local files total=0 count=0 f lines
  files=$(find "$dir" -type f -name '*.rs' | LC_ALL=C sort)
  if [ -z "$files" ]; then
    echo "FAIL verify-loc-budget: anti-vacuity: 0 .rs files in $dir" >&2
    return 1
  fi
  while IFS= read -r f; do
    [ -z "$f" ] && continue
    count=$((count + 1))
    lines=$(wc -l < "$f" | awk '{print $1}')
    total=$((total + lines))
    if [ "$lines" -gt "$max_f" ]; then
      echo "FAIL verify-loc-budget: $f has $lines LOC (> $max_f)" >&2
      return 1
    fi
    if grep -Eq 'include!\s*\(\s*"\.\./' "$f"; then
      echo "FAIL verify-loc-budget: anti-evasion: $f uses parent-relative include!()" >&2
      return 1
    fi
  done <<< "$files"
  if [ -n "$max_tot" ] && [ "$total" -gt "$max_tot" ]; then
    echo "FAIL verify-loc-budget: $dir total=$total LOC > max_total=$max_tot (files=$count)" >&2
    return 1
  fi
  echo "PASS verify-loc-budget: $dir total=$total${max_tot:+ <= $max_tot} (files=$count, max_file<=$max_f)"
  return 0
}

if [ "$SELF_TEST" -eq 1 ]; then
  tmp=$(mktemp -d)
  if [ -z "$tmp" ] || [ "$tmp" = "/" ]; then
    echo "SELF-TEST FAIL: invalid temp dir" >&2
    exit 1
  fi
  trap 'if [ -n "${tmp:-}" ] && [ "$tmp" != "/" ]; then rm -rf "$tmp"; fi' EXIT
  mkdir -p "$tmp/empty" "$tmp/over_total" "$tmp/over_file" "$tmp/evade" "$tmp/ok"
  if check_dir "$tmp/empty" 100 50 >/dev/null 2>&1; then
    echo "SELF-TEST FAIL: empty dir accepted" >&2
    exit 1
  fi
  printf 'fn a() {}\nfn b() {}\nfn c() {}\n' > "$tmp/over_total/a.rs"
  if check_dir "$tmp/over_total" 2 50 >/dev/null 2>&1; then
    echo "SELF-TEST FAIL: over_total accepted" >&2
    exit 1
  fi
  check_dir "$tmp/over_total" "" 50 >/dev/null || { echo "SELF-TEST FAIL: total capped without --max-total" >&2; exit 1; }
  printf 'fn a() {}\nfn b() {}\nfn c() {}\n' > "$tmp/over_file/a.rs"
  if check_dir "$tmp/over_file" 100 2 >/dev/null 2>&1; then
    echo "SELF-TEST FAIL: over_file accepted" >&2
    exit 1
  fi
  printf 'include!("../outside.rs");\n' > "$tmp/evade/a.rs"
  if check_dir "$tmp/evade" 100 50 >/dev/null 2>&1; then
    echo "SELF-TEST FAIL: parent include!() evasion accepted" >&2
    exit 1
  fi
  printf 'fn ok() {}\n' > "$tmp/ok/a.rs"
  check_dir "$tmp/ok" 100 50 >/dev/null || { echo "SELF-TEST FAIL: valid dir rejected" >&2; exit 1; }
  echo "SELF-TEST OK: verify-loc-budget assertions passed (6/6)"
  exit 0
fi

check_dir "$SRC_DIR" "$MAX_TOTAL" "$MAX_FILE"
