#!/usr/bin/env bash
# The Rust that `ruchy transpile` writes, for each program of the corpus and of bench/r4/:
# - written twice it is the same, byte by byte;
# - built with AddressSanitizer it prints what `ruchy run` prints, and no read or write is
#   outside its allocation, also not in the `unsafe` blocks that Lean has allowed.
# A planted error shows first that the sanitizer sees one. For a release, not for CI: it takes a
# nightly rustc, and Lean, without which there is no `unsafe` to look at.
#
# usage: RUCHY_LEAN=/path/to/lean scripts/check-emitted.sh <ruchy> <nightly rustc> [jobs]
set -euo pipefail
cd "$(dirname "$0")/.."
[ $# -ge 2 ] && [ -x "${RUCHY_LEAN:-}" ] || { sed -n '2,/^set/s/^# \{0,1\}//p' "$0" >&2; exit 2; }
RUCHY=$(realpath "$1") RUSTC=$(realpath "$2")
DIR=$(mktemp -d)
trap 'rm -rf "$DIR"' EXIT
export RUCHY RUSTC DIR

asan() { "$RUSTC" -O --edition 2021 --crate-name p -Zsanitizer=address --cap-lints allow -o "$2" "$1"; }
one() {
  set -uo pipefail
  local n status want count
  # Each in its own folder: rustc names its parts after the name before the first dot.
  n=$DIR/$(basename "$1" .ruchy)/p
  mkdir "${n%/p}" || fail "$1" "two programs of one name"
  fail() { echo "FAIL $1: $2"; exit 1; }
  "$RUCHY" transpile "$1" >"$n.rs" 2>"$n.err" || fail "$1" "transpile: $(head -n 1 "$n.err")"
  "$RUCHY" transpile "$1" 2>/dev/null | cmp -s - "$n.rs" || fail "$1" "transpiled twice it differs"
  asan "$n.rs" "$n" 2>"$n.err" || fail "$1" "rustc: $(grep -m 1 '^error' "$n.err")"
  "$n" >"$n.out" 2>"$n.err"
  status=$?
  ! grep -m 1 AddressSanitizer "$n.err" || fail "$1" "an access outside its allocation"
  "$RUCHY" run "$1" >"$n.want" 2>"$n.fault"
  want=$?
  [ "$status" = "$want" ] && cmp -s "$n.out" "$n.want" || fail "$1" "ruchy run gives another result"
  # Each names the program in its own way before the fault.
  cmp -s <(sed -n 's/.*fault: //p' "$n.err") <(sed -n 's/.*fault: //p' "$n.fault") ||
    fail "$1" "ruchy run gives another fault"
  count=$(grep -o 'unsafe {' "$n.rs" | wc -l)
  # Each program for R4 indexes a vector where Lean proves that it may.
  [[ $1 != bench/r4/* || $count -gt 0 ]] || fail "$1" "no unsafe block: did Lean run?"
  echo "ok $1: $count unsafe"
}
export -f asan one

cat >"$DIR/planted.rs" <<'RS'
fn main() {
    let xs = vec![10i64, 20, 30];
    println!("{}", unsafe { *xs.get_unchecked(std::hint::black_box(3)) });
}
RS
asan "$DIR/planted.rs" "$DIR/planted"
if "$DIR/planted" >/dev/null 2>"$DIR/planted.err" || ! grep -q AddressSanitizer "$DIR/planted.err"; then
  echo "FAIL the planted error was not seen" >&2
  exit 1
fi

# bash -c, for a function; xargs fails if one of them does.
printf '%s\0' corpus/*.ruchy bench/r4/*.ruchy |
  xargs -0 -P "${3:-4}" -I{} bash -c 'one "$1"' _ {} | tee "$DIR/all"
awk '/^ok/ { n++; u += $(NF - 1) } END { print n + 0 " programs, " u + 0 " unsafe blocks"; exit !(u > 0) }' "$DIR/all"
