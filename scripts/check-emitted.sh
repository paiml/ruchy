#!/usr/bin/env bash
# The Rust that `ruchy transpile` writes, for each program of the corpus and of bench/r4/:
# - written twice it is the same, byte by byte;
# - it prints what `ruchy run` prints when built with AddressSanitizer and with -Zub-checks,
#   which tests the index of each `get_unchecked`, in the `unsafe` blocks that Lean has allowed.
# Two planted errors show first that both are seen: an index just past the end, and one that
# lands in another vector, which the sanitizer alone lets pass. For every night, not for CI: it
# takes a nightly rustc, and Lean, without which there is no `unsafe` to look at.
#
# usage: RUCHY_LEAN=/path/to/lean scripts/check-emitted.sh <ruchy> <nightly rustc> [jobs]
set -euo pipefail
cd "$(dirname "$0")/.."
[ $# -ge 2 ] && [ -x "${RUCHY_LEAN:-}" ] || { sed -n '2,/^set/s/^# \{0,1\}//p' "$0" >&2; exit 2; }
RUCHY=$(realpath "$1") RUSTC=$(realpath "$2")
DIR=$(mktemp -d)
trap 'rm -rf "${DIR:?}"' EXIT
export RUCHY RUSTC DIR

BAD='AddressSanitizer|unsafe precondition'
export BAD
asan() {
  "$RUSTC" -O --edition 2021 --crate-name p -Zsanitizer=address -Zub-checks=yes --cap-lints allow -o "$2" "$1"
}
one() {
  set -uo pipefail
  local n status want count
  # Each in its own folder: rustc names its parts after the name before the first dot.
  fail() { echo "FAIL $1: $2"; exit 1; }
  n=$DIR/$(basename "$1" .ruchy)/p
  mkdir "${n%/p}" || fail "$1" "two programs of one name"
  "$RUCHY" transpile "$1" >"$n.rs" 2>"$n.err" || fail "$1" "transpile: $(head -n 1 "$n.err")"
  "$RUCHY" transpile "$1" 2>/dev/null | cmp -s - "$n.rs" || fail "$1" "transpiled twice it differs"
  asan "$n.rs" "$n" 2>"$n.err" || fail "$1" "rustc: $(grep -m 1 '^error' "$n.err")"
  "$n" >"$n.out" 2>"$n.err"
  status=$?
  ! grep -m 1 -E "$BAD" "$n.err" || fail "$1" "an access outside its vector"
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
    let (a, b) = (vec![1i64; 8], vec![7i64; 8]);
    let far = (b.as_ptr() as usize).wrapping_sub(a.as_ptr() as usize) / 8;
    let way = std::env::args().nth(1).unwrap_or_default();
    let at = std::hint::black_box(if way == "far" { far } else { a.len() });
    let got = match &*way {
        "raw" => unsafe { *a.as_ptr().wrapping_add(at) },
        _ => unsafe { *a.get_unchecked(at) },
    };
    println!("{got} {b:?}");
}
RS
asan "$DIR/planted.rs" "$DIR/planted"
# Which of the two sees each: `-Zub-checks` a bad index, and AddressSanitizer a
# read that asks nothing before.
for way in near far raw; do
  sees='unsafe precondition'
  [ $way != raw ] || sees=AddressSanitizer
  if "$DIR/planted" $way >/dev/null 2>"$DIR/planted.err" || ! grep -q "$sees" "$DIR/planted.err"; then
    echo "FAIL the planted error was not seen: $way" >&2
    exit 1
  fi
done

# bash -c, for a function; xargs fails if one of them does.
printf '%s\0' corpus/*.ruchy bench/r4/*.ruchy |
  xargs -0 -P "${3:-4}" -I{} bash -c 'one "$1"' _ {} | tee "$DIR/all"
awk '/^ok/ { n++; u += $(NF - 1) } END { print n + 0 " programs, " u + 0 " unsafe blocks"; exit !(u > 0) }' "$DIR/all"
