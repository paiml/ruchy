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

SELF_TEST_TMP=""

summarize_results() {
  awk '/^ok/ { n++; u += $(NF - 1) } END { print n + 0 " programs, " u + 0 " unsafe blocks"; exit !(u > 0) }' "$1"
}

run_self_test() {
  local script_path repo_dir fixture_script stub_lean stub_ruchy stub_rustc rc out_val err_val
  script_path=$(realpath -- "$0")

  SELF_TEST_TMP=$(mktemp -d)
  trap 'if [ -n "${SELF_TEST_TMP:-}" ] && [ "$SELF_TEST_TMP" != "/" ]; then rm -rf "${SELF_TEST_TMP:?}"; fi' EXIT

  repo_dir="$SELF_TEST_TMP/repo"
  mkdir -p "$repo_dir/scripts" "$repo_dir/corpus" "$repo_dir/bench/r4" "$SELF_TEST_TMP/bin"
  fixture_script="$repo_dir/scripts/check-emitted.sh"
  cp "$script_path" "$fixture_script"
  chmod +x "$fixture_script"
  printf '%s\n' "fun main() { println(1) }" >"$repo_dir/corpus/c_ok.ruchy"
  printf '%s\n' "fun main() { println(2) }" >"$repo_dir/bench/r4/b_ok.ruchy"

  stub_lean="$SELF_TEST_TMP/bin/lean"
  printf '%s\n' '#!/usr/bin/env bash' 'exit 0' >"$stub_lean"
  chmod +x "$stub_lean"

  stub_ruchy="$SELF_TEST_TMP/bin/ruchy"
  cat >"$stub_ruchy" <<'STUB'
#!/usr/bin/env bash
set -euo pipefail
mode="${CHECK_STUB_MODE:-ok}"
cmd="${1:-}"
src="${2:-}"
case "$cmd" in
  transpile)
    if [ "$mode" = "nondet" ]; then
      n=0
      if [ -f "$CHECK_STUB_COUNTER" ]; then
        n=$(cat "$CHECK_STUB_COUNTER")
      fi
      n=$((n + 1))
      printf '%s\n' "$n" >"$CHECK_STUB_COUNTER"
      printf '// run %s\nfn main() {}\n' "$n"
      exit 0
    fi
    if [[ "$src" == bench/r4/* ]] && [ "$mode" != "no-unsafe" ]; then
      printf '%s\n' 'fn main() { unsafe { let _ = 1; } }'
    else
      printf '%s\n' 'fn main() {}'
    fi
    ;;
  run)
    if [ "$mode" = "fault-mismatch" ]; then
      echo "ruchy: fault: index out of bounds" >&2
      exit 1
    fi
    printf '%s\n' "ok-output"
    ;;
  *)
    echo "stub ruchy: unexpected cmd $cmd" >&2
    exit 99
    ;;
esac
STUB
  chmod +x "$stub_ruchy"

  stub_rustc="$SELF_TEST_TMP/bin/rustc"
  cat >"$stub_rustc" <<'STUB'
#!/usr/bin/env bash
set -euo pipefail
mode="${CHECK_STUB_MODE:-ok}"
out="" src=""
while [ $# -gt 0 ]; do
  case "$1" in
    -o) out="${2:-}"; shift ;;
    *.rs) src="$1" ;;
  esac
  shift
done
if [[ "$src" == */planted.rs ]]; then
  if [ "$mode" = "planted-miss" ]; then
    cat >"$out" <<'BIN'
#!/usr/bin/env bash
exit 0
BIN
  else
    cat >"$out" <<'BIN'
#!/usr/bin/env bash
if [ "${1:-}" = "raw" ]; then
  echo "ERROR: AddressSanitizer: heap-buffer-overflow" >&2
else
  echo "unsafe precondition(s) violated" >&2
fi
exit 1
BIN
  fi
  chmod +x "$out"
  exit 0
fi

case "$mode" in
  asan-hit)
    cat >"$out" <<'BIN'
#!/usr/bin/env bash
echo "unsafe precondition(s) violated" >&2
exit 1
BIN
    ;;
  stdout-mismatch)
    cat >"$out" <<'BIN'
#!/usr/bin/env bash
echo "wrong-output"
exit 0
BIN
    ;;
  fault-mismatch)
    cat >"$out" <<'BIN'
#!/usr/bin/env bash
echo "emitted: fault: division by zero" >&2
exit 1
BIN
    ;;
  *)
    cat >"$out" <<'BIN'
#!/usr/bin/env bash
echo "ok-output"
exit 0
BIN
    ;;
esac
chmod +x "$out"
STUB
  chmod +x "$stub_rustc"

  # 1. Negative control: missing args usage refusal (exit 2)
  rc=0
  RUCHY_LEAN="$stub_lean" bash "$fixture_script" >"$SELF_TEST_TMP/u1.out" 2>"$SELF_TEST_TMP/u1.err" || rc=$?
  err_val=$(cat "$SELF_TEST_TMP/u1.err")
  if [ "$rc" -ne 2 ] || [[ "$err_val" != *"usage: RUCHY_LEAN="* ]]; then
    echo "FAIL: missing args control failed: rc=$rc stderr=[$err_val]" >&2
    exit 1
  fi

  # 2. Negative control: non-executable RUCHY_LEAN usage refusal (exit 2)
  rc=0
  RUCHY_LEAN="$SELF_TEST_TMP/missing-lean" bash "$fixture_script" "$stub_ruchy" "$stub_rustc" 1 \
    >"$SELF_TEST_TMP/u2.out" 2>"$SELF_TEST_TMP/u2.err" || rc=$?
  err_val=$(cat "$SELF_TEST_TMP/u2.err")
  if [ "$rc" -ne 2 ] || [[ "$err_val" != *"usage: RUCHY_LEAN="* ]]; then
    echo "FAIL: non-executable RUCHY_LEAN control failed: rc=$rc stderr=[$err_val]" >&2
    exit 1
  fi

  # 3. Positive control: happy path pass ("2 programs, 1 unsafe blocks")
  rc=0
  RUCHY_LEAN="$stub_lean" CHECK_STUB_MODE=ok bash "$fixture_script" "$stub_ruchy" "$stub_rustc" 1 \
    >"$SELF_TEST_TMP/ok.out" 2>"$SELF_TEST_TMP/ok.err" || rc=$?
  out_val=$(cat "$SELF_TEST_TMP/ok.out")
  if [ "$rc" -ne 0 ] || [[ "$out_val" != *"2 programs, 1 unsafe blocks"* ]]; then
    echo "FAIL: happy path control failed: rc=$rc stdout=[$out_val] stderr=[$(cat "$SELF_TEST_TMP/ok.err")]" >&2
    exit 1
  fi

  # 4. Negative control: double-transpile nondeterminism failure
  rm -f "$SELF_TEST_TMP/counter"
  rc=0
  RUCHY_LEAN="$stub_lean" CHECK_STUB_MODE=nondet CHECK_STUB_COUNTER="$SELF_TEST_TMP/counter" \
    bash "$fixture_script" "$stub_ruchy" "$stub_rustc" 1 \
    >"$SELF_TEST_TMP/nondet.out" 2>"$SELF_TEST_TMP/nondet.err" || rc=$?
  out_val=$(cat "$SELF_TEST_TMP/nondet.out")
  if [ "$rc" -eq 0 ] || [[ "$out_val" != *"transpiled twice it differs"* ]]; then
    echo "FAIL: nondeterminism control failed: rc=$rc stdout=[$out_val]" >&2
    exit 1
  fi

  # 5. Negative control: ASan / unsafe precondition detection failure
  rc=0
  RUCHY_LEAN="$stub_lean" CHECK_STUB_MODE=asan-hit bash "$fixture_script" "$stub_ruchy" "$stub_rustc" 1 \
    >"$SELF_TEST_TMP/asan.out" 2>"$SELF_TEST_TMP/asan.err" || rc=$?
  out_val=$(cat "$SELF_TEST_TMP/asan.out")
  if [ "$rc" -eq 0 ] || [[ "$out_val" != *"an access outside its vector"* ]]; then
    echo "FAIL: ASan/UB detection control failed: rc=$rc stdout=[$out_val]" >&2
    exit 1
  fi

  # 6. Negative control: stdout/exit-status mismatch vs ruchy run
  rc=0
  RUCHY_LEAN="$stub_lean" CHECK_STUB_MODE=stdout-mismatch bash "$fixture_script" "$stub_ruchy" "$stub_rustc" 1 \
    >"$SELF_TEST_TMP/mismatch.out" 2>"$SELF_TEST_TMP/mismatch.err" || rc=$?
  out_val=$(cat "$SELF_TEST_TMP/mismatch.out")
  if [ "$rc" -eq 0 ] || [[ "$out_val" != *"ruchy run gives another result"* ]]; then
    echo "FAIL: stdout/exit mismatch control failed: rc=$rc stdout=[$out_val]" >&2
    exit 1
  fi

  # 7. Negative control: fault message mismatch
  rc=0
  RUCHY_LEAN="$stub_lean" CHECK_STUB_MODE=fault-mismatch bash "$fixture_script" "$stub_ruchy" "$stub_rustc" 1 \
    >"$SELF_TEST_TMP/fault.out" 2>"$SELF_TEST_TMP/fault.err" || rc=$?
  out_val=$(cat "$SELF_TEST_TMP/fault.out")
  if [ "$rc" -eq 0 ] || [[ "$out_val" != *"ruchy run gives another fault"* ]]; then
    echo "FAIL: fault mismatch control failed: rc=$rc stdout=[$out_val]" >&2
    exit 1
  fi

  # 8. Negative control: missing unsafe { in bench/r4/
  rc=0
  RUCHY_LEAN="$stub_lean" CHECK_STUB_MODE=no-unsafe bash "$fixture_script" "$stub_ruchy" "$stub_rustc" 1 \
    >"$SELF_TEST_TMP/nounsafe.out" 2>"$SELF_TEST_TMP/nounsafe.err" || rc=$?
  out_val=$(cat "$SELF_TEST_TMP/nounsafe.out")
  if [ "$rc" -eq 0 ] || [[ "$out_val" != *"no unsafe block: did Lean run?"* ]]; then
    echo "FAIL: missing bench/r4 unsafe control failed: rc=$rc stdout=[$out_val]" >&2
    exit 1
  fi

  # 9. Negative control / anti-vacuity: u == 0 fails summarize_results
  printf '%s\n' "ok corpus/c_ok.ruchy: 0 unsafe" >"$SELF_TEST_TMP/zero-unsafe.all"
  rc=0
  summarize_results "$SELF_TEST_TMP/zero-unsafe.all" >"$SELF_TEST_TMP/zero.out" 2>"$SELF_TEST_TMP/zero.err" || rc=$?
  out_val=$(cat "$SELF_TEST_TMP/zero.out")
  if [ "$rc" -eq 0 ] || [ "$out_val" != "1 programs, 0 unsafe blocks" ]; then
    echo "FAIL: anti-vacuity u == 0 control failed: rc=$rc stdout=[$out_val]" >&2
    exit 1
  fi

  # 10. Negative control: planted-error not-seen failure
  rc=0
  RUCHY_LEAN="$stub_lean" CHECK_STUB_MODE=planted-miss bash "$fixture_script" "$stub_ruchy" "$stub_rustc" 1 \
    >"$SELF_TEST_TMP/planted.out" 2>"$SELF_TEST_TMP/planted.err" || rc=$?
  err_val=$(cat "$SELF_TEST_TMP/planted.err")
  if [ "$rc" -eq 0 ] || [[ "$err_val" != *"FAIL the planted error was not seen:"* ]]; then
    echo "FAIL: planted-error not-seen control failed: rc=$rc stderr=[$err_val]" >&2
    exit 1
  fi

  echo "SELF-TEST OK: check-emitted.sh self-test passed"
  exit 0
}

if [ "$#" -eq 1 ] && [ "$1" = "--self-test" ]; then
  run_self_test
fi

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
summarize_results "$DIR/all"
