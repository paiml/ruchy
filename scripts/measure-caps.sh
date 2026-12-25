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

TOOLCHAIN=1.95.0
PROGRAMS="dot-large fixed-large gather-large parse-large pipeline-large stencil-large"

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
  awk -v m="$MACHINE" -v n="$name" \
    '/I +refs:/ { gsub(",", "", $NF); print m "\t" n "\t" $NF; ok = 1 } END { exit !ok }' \
    "$log" >"$WORK/$name.row"
}

measure() {
  local kind=${1%%:*} p=${1#*:}
  local src="bench/r4/$p.ruchy"
  case $kind in
    build) count build-ruchy "$RUSTC" --edition 2021 --crate-type lib --crate-name ruchy \
      --emit=metadata -o "$WORK/libruchy.rmeta" "${EXTERNS[@]}" src/lib.rs ;;
    transpile) count "transpile-$p" "$RUCHY" transpile "$src" ;;
    jit) count "jit-$p" "$RUCHY" run --engine jit "$WORK/$p.ruchy" ;;
    rustc) count "rustc-$p" "$RUSTC" --edition 2021 -O -C codegen-units=1 \
      --emit=obj -o "$WORK/$p.o" "$WORK/$p.rs" ;;
    run) count "run-$p" "$WORK/$p" ;;
  esac
}

if [ "${1:-}" = --one ]; then
  read -r -a EXTERNS <<<"$EXTERN_ARGS"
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
# Cargo says where it put each library; the folder depends on its version.
LIBS=$(cargo +"$TOOLCHAIN" build --locked --release --quiet --target-dir "$TARGET" \
  --message-format=json | grep -o '[^"]*\.rlib' | grep -v '/libruchy[^/]*$')
RUCHY="$TARGET/release/ruchy"
EXTERN_ARGS=
for lib in $LIBS; do
  name=$(basename "$lib" .rlib)
  name=${name#lib}
  EXTERN_ARGS+=" -L dependency=$(dirname "$lib") --extern ${name%-*}=$lib"
done
export MACHINE SYSROOT RUSTC RUCHY EXTERN_ARGS

JOBS=${RUCHY_CAPS_JOBS:-$(nproc)}
TASKS=(build:ruchy)
for p in $PROGRAMS; do
  "$RUCHY" transpile "bench/r4/$p.ruchy" >"$WORK/$p.rs"
  # Machine code from the JIT is slower: the small input, and a twentieth of
  # its rounds, or this count alone would take ten minutes.
  awk '/for round in 0\.\.[0-9]+ do/ { split($0, a, /\.\.| do/); sub(/\.\.[0-9]+/, ".." int(a[2] / 20)); n++ }
    { print } END { exit n != 1 }' "bench/r4/${p%-large}-small.ruchy" >"$WORK/$p.ruchy"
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
