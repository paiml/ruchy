#!/usr/bin/env bash
# What Ruchy costs, in measures that repeat: the size of the binary, and how
# many instructions `valgrind` counts for building Ruchy, for compiling a fixed
# set of programs and for running them. No clock is read.
#
#   scripts/measure-caps.sh OUT.tsv
#
# Each row of OUT.tsv is `<machine> <measure> <count>`. RUCHY_CAPS_JOBS is how
# many counts are taken side by side (all cores, if not given): a count does
# not depend on what else the machine does.
set -euo pipefail

SELF_TEST_TMP=""
TOOLCHAIN=1.95.0
PROGRAMS="dot-large fixed-large gather-large parse-large pipeline-large stencil-large"

parse_irefs_log() {
  local machine=$1 name=$2 log=$3 out=$4
  awk -v m="$machine" -v n="$name" \
    '/I +refs:/ { gsub(",", "", $NF); print m "\t" n "\t" $NF; ok = 1 } END { exit !ok }' \
    "$log" >"$out"
}

scale_jit_rounds() {
  local src=$1 dst=$2
  awk '/for round in 0\.\.[0-9]+ do/ { split($0, a, /\.\.| do/); sub(/\.\.[0-9]+/, ".." int(a[2] / 20)); n++ }
    { print } END { exit n != 1 }' "$src" >"$dst"
}

# Instructions of one command, run with the same small environment each time.
# A command that fails has no count. Ruchy's source names the version cargo
# gives it; a fixed one keeps a release from changing the count.
count() {
  local name=$1 log
  shift
  log="$WORK/$name.log"
  if ! env -i PATH=/usr/bin:/bin LC_ALL=C LD_LIBRARY_PATH="$SYSROOT/lib" \
    CARGO_PKG_VERSION=0.0.0 \
    valgrind --tool=cachegrind --cache-sim=no --cachegrind-out-file=/dev/null \
    --log-file="$log" "$@" >"$WORK/$name.stdout" 2>"$WORK/$name.stderr"; then
    echo "measure-caps: $name failed: $*" >&2
    tail -n 5 "$WORK/$name.stderr" "$log" >&2
    return 1
  fi
  parse_irefs_log "$MACHINE" "$name" "$log" "$WORK/$name.row"
}

run_self_test() {
  local script_path rc err_val row_val expected_row scaled_val
  script_path=$(realpath -- "$0")

  SELF_TEST_TMP=$(mktemp -d)
  trap 'if [ -n "${SELF_TEST_TMP:-}" ] && [ "$SELF_TEST_TMP" != "/" ]; then rm -rf "${SELF_TEST_TMP:?}"; fi' EXIT

  # 1. Negative control: missing OUT.tsv usage refusal
  rc=0
  bash "$script_path" >"$SELF_TEST_TMP/usage.out" 2>"$SELF_TEST_TMP/usage.err" || rc=$?
  err_val=$(cat "$SELF_TEST_TMP/usage.err")
  if [ "$rc" -eq 0 ] || [[ "$err_val" != *"usage: scripts/measure-caps.sh OUT.tsv"* ]]; then
    echo "FAIL: missing OUT.tsv control failed: rc=$rc stderr=[$err_val]" >&2
    exit 1
  fi

  # 2. Positive control: I refs: parser strips commas and formats TSV row
  cat >"$SELF_TEST_TMP/valid.log" <<'LOG'
==12345== Cachegrind, a high-precision tracing profiler
==12345== I   refs:      12,345,678
LOG
  parse_irefs_log "x86_64" "run-dot-large" "$SELF_TEST_TMP/valid.log" "$SELF_TEST_TMP/valid.row"
  row_val=$(cat "$SELF_TEST_TMP/valid.row")
  expected_row=$(printf 'x86_64\trun-dot-large\t12345678')
  if [ "$row_val" != "$expected_row" ]; then
    echo "FAIL: parse_irefs_log mismatch: got=[$row_val] want=[$expected_row]" >&2
    exit 1
  fi

  # 3. Negative control / anti-vacuity: missing I refs: line fails
  printf '%s\n' "==12345== Cachegrind finished without counter" >"$SELF_TEST_TMP/missing.log"
  rc=0
  parse_irefs_log "x86_64" "run-dot-large" "$SELF_TEST_TMP/missing.log" "$SELF_TEST_TMP/missing.row" || rc=$?
  if [ "$rc" -eq 0 ]; then
    echo "FAIL: missing I refs: anti-vacuity control passed unexpectedly" >&2
    exit 1
  fi

  # 4. Positive control: round-scaling awk transform scales 1-loop input by /20
  cat >"$SELF_TEST_TMP/one-loop.ruchy" <<'RUCHY'
fun main() {
  for round in 0..200 do {
    let x = round
  }
}
RUCHY
  scale_jit_rounds "$SELF_TEST_TMP/one-loop.ruchy" "$SELF_TEST_TMP/one-loop.scaled.ruchy"
  scaled_val=$(cat "$SELF_TEST_TMP/one-loop.scaled.ruchy")
  if ! grep -Fq "0..10 do" "$SELF_TEST_TMP/one-loop.scaled.ruchy"; then
    echo "FAIL: scale_jit_rounds mismatch: got=[$scaled_val]" >&2
    exit 1
  fi

  # 5. Negative control / anti-vacuity: 0-loop input fails
  printf '%s\n' "fun main() { let x = 1 }" >"$SELF_TEST_TMP/zero-loop.ruchy"
  rc=0
  scale_jit_rounds "$SELF_TEST_TMP/zero-loop.ruchy" "$SELF_TEST_TMP/zero-loop.scaled.ruchy" || rc=$?
  if [ "$rc" -eq 0 ]; then
    echo "FAIL: 0-loop anti-vacuity control passed unexpectedly" >&2
    exit 1
  fi

  # 6. Negative control: 2-loop input fails
  cat >"$SELF_TEST_TMP/two-loop.ruchy" <<'RUCHY'
fun main() {
  for round in 0..200 do { let a = round }
  for round in 0..400 do { let b = round }
}
RUCHY
  rc=0
  scale_jit_rounds "$SELF_TEST_TMP/two-loop.ruchy" "$SELF_TEST_TMP/two-loop.scaled.ruchy" || rc=$?
  if [ "$rc" -eq 0 ]; then
    echo "FAIL: 2-loop control passed unexpectedly" >&2
    exit 1
  fi

  # 7. count() helper positive and failure handling without real valgrind
  mkdir -p "$SELF_TEST_TMP/work"
  rc=0
  (
    WORK="$SELF_TEST_TMP/work"
    MACHINE="x86_64"
    SYSROOT="$SELF_TEST_TMP/sysroot"
    env() {
      local log_arg="" seen_i=0 seen_valgrind=0 arg
      for arg in "$@"; do
        case "$arg" in
          -i) seen_i=1 ;;
          valgrind) seen_valgrind=1 ;;
          --log-file=*) log_arg="${arg#--log-file=}" ;;
        esac
      done
      if [ "$seen_i" -ne 1 ] || [ "$seen_valgrind" -ne 1 ] || [ -z "$log_arg" ]; then
        echo "stub env: missing expected env -i / valgrind / --log-file flags" >&2
        return 99
      fi
      printf '%s\n' "==99== I   refs:      9,876" >"$log_arg"
      return 0
    }
    count ok-case /bin/true
  ) >"$SELF_TEST_TMP/count-ok.out" 2>"$SELF_TEST_TMP/count-ok.err" || rc=$?
  row_val=$(cat "$SELF_TEST_TMP/work/ok-case.row" 2>/dev/null || true)
  expected_row=$(printf 'x86_64\tok-case\t9876')
  if [ "$rc" -ne 0 ] || [ "$row_val" != "$expected_row" ]; then
    echo "FAIL: count() positive control failed: rc=$rc row=[$row_val] stderr=[$(cat "$SELF_TEST_TMP/count-ok.err")]" >&2
    exit 1
  fi

  rc=0
  (
    WORK="$SELF_TEST_TMP/work"
    MACHINE="x86_64"
    SYSROOT="$SELF_TEST_TMP/sysroot"
    env() {
      local log_arg="" arg
      for arg in "$@"; do
        case "$arg" in
          --log-file=*) log_arg="${arg#--log-file=}" ;;
        esac
      done
      printf '%s\n' "synthetic valgrind failure log" >"$log_arg"
      echo "synthetic command error" >&2
      return 42
    }
    count fail-case /bin/false
  ) >"$SELF_TEST_TMP/count-fail.out" 2>"$SELF_TEST_TMP/count-fail.err" || rc=$?
  err_val=$(cat "$SELF_TEST_TMP/count-fail.err")
  if [ "$rc" -ne 1 ] || [[ "$err_val" != *"measure-caps: fail-case failed:"* ]] || [ -e "$SELF_TEST_TMP/work/fail-case.row" ]; then
    echo "FAIL: count() failure control failed: rc=$rc stderr=[$err_val]" >&2
    exit 1
  fi

  echo "SELF-TEST OK: measure-caps.sh self-test passed"
  exit 0
}

if [ "$#" -eq 1 ] && [ "$1" = "--self-test" ]; then
  run_self_test
fi

measure() {
  local kind=${1%%:*} p=${1#*:}
  local src="bench/r4/$p.ruchy"
  case $kind in
    build) count build-ruchy "$RUSTC" --edition 2021 --crate-type lib --crate-name ruchy \
      --emit=metadata -o "$WORK/libruchy.rmeta" src/lib.rs ;;
    transpile) count "transpile-$p" "$RUCHY" transpile "$src" ;;
    jit) count "jit-$p" "$RUCHY" run --engine jit "$WORK/$p.ruchy" ;;
    rustc) count "rustc-$p" "$RUSTC" --edition 2021 -O -C codegen-units=1 \
      --emit=obj -o "$WORK/$p.o" "$WORK/$p.rs" ;;
    run) count "run-$p" "$WORK/$p" ;;
  esac
}

if [ "${1:-}" = --one ]; then
  # 255 tells xargs to start no more.
  measure "$2" || exit 255
  exit
fi

OUT=${1:?usage: scripts/measure-caps.sh OUT.tsv}
cd "$(dirname "$0")/.."
command -v valgrind >/dev/null || { echo "measure-caps: needs valgrind" >&2; exit 2; }
WORK=$(mktemp -d)
test -n "$WORK" && test "$WORK" != /
trap 'rm -rf "${WORK:?}"' EXIT
export WORK
MACHINE=$(uname -m)
SYSROOT=$(rustc +"$TOOLCHAIN" --print sysroot)
RUSTC="$SYSROOT/bin/rustc"
TARGET=${CARGO_TARGET_DIR:-target}/caps
cargo +"$TOOLCHAIN" build --locked --release --quiet --target-dir "$TARGET"
RUCHY="$TARGET/release/ruchy"
export MACHINE SYSROOT RUSTC RUCHY

JOBS=${RUCHY_CAPS_JOBS:-$(nproc)}
TASKS=(build:ruchy)
for p in $PROGRAMS; do
  "$RUCHY" transpile "bench/r4/$p.ruchy" >"$WORK/$p.rs"
  # Machine code from the JIT is slower: the small input, and a twentieth of
  # its rounds, or this count alone would take ten minutes.
  scale_jit_rounds "bench/r4/${p%-large}-small.ruchy" "$WORK/$p.ruchy"
done
# The longest first, so that none is still running alone at the end: under valgrind `rustc` takes
# about a minute, `transpile` a second.
for kind in rustc jit run transpile; do
  for p in $PROGRAMS; do TASKS+=("$kind:$p"); done
done
printf '%s\n' $PROGRAMS | xargs -P "$JOBS" -I{} \
  "$RUSTC" --edition 2021 -O -C codegen-units=1 -o "$WORK/{}" "$WORK/{}.rs"
printf '%s\n' "${TASKS[@]}" | xargs -P "$JOBS" -I{} bash scripts/measure-caps.sh --one {}

rows=$(find "$WORK" -name '*.row' | wc -l)
test "$rows" -eq "${#TASKS[@]}"
{
  printf '%s\tbinary-bytes\t%s\n' "$MACHINE" "$(stat -c %s "$RUCHY")"
  cat "$WORK"/*.row
} | LC_ALL=C sort >"$OUT"
echo "measure-caps: $((rows + 1)) measures in $OUT"
