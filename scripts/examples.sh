#!/usr/bin/env bash
# examples.sh FOLDER [OUT]
# examples.sh --self-test
#
# Every program of FOLDER (examples/wasm or examples/yaml): its files, and those
# that differ from one of them only in numbers, which stand in its variants.txt.
# They are written to OUT, or to stdout, each after a line of byte 1 and its name.
# A hidden file or a folder is no program. A dead link, a file with a byte 0 or 1
# and a name with a backslash are refused.
#
# variants.txt: "= FILE PLACE ..." names a file and which of its numbers change
# (1 is the first). Each line below it is a program: its name, then its numbers.
set -euo pipefail

SELF_TEST_TMP=""

run_self_test() {
  local self st_tmp d_ok d_out d_dead d_nul d_soh d_miss d_empty d_empty2 d_dup
  self=$(realpath -- "$0")
  SELF_TEST_TMP=$(mktemp -d) || exit 1
  st_tmp="$SELF_TEST_TMP"
  trap 'if [ -n "${SELF_TEST_TMP:-}" ] && [ "$SELF_TEST_TMP" != "/" ]; then rm -rf "${SELF_TEST_TMP:?}"; fi' EXIT

  # (a) Positive control: valid folder expands to stdout and OUT dir.
  d_ok="$st_tmp/ok"
  d_out="$st_tmp/out"
  mkdir -p "$d_ok"
  printf 'let x = 1\n' > "$d_ok/base.ruchy"
  printf '= base.ruchy 1\nv2.ruchy 2\n' > "$d_ok/variants.txt"

  bash "$self" "$d_ok" > "$st_tmp/stdout.bin"
  printf '\001base.ruchy\nlet x = 1\n\001v2.ruchy\nlet x = 2\n' > "$st_tmp/expected.bin"
  if ! cmp -s "$st_tmp/stdout.bin" "$st_tmp/expected.bin"; then
    echo "SELF-TEST FAIL: stdout expansion mismatch" >&2
    exit 1
  fi

  bash "$self" "$d_ok" "$d_out"
  if [ "$(find "$d_out" -maxdepth 1 -type f | wc -l)" -ne 2 ]; then
    echo "SELF-TEST FAIL: OUT dir did not contain exactly 2 files" >&2
    exit 1
  fi
  printf 'let x = 1\n' > "$st_tmp/exp_base.ruchy"
  printf 'let x = 2\n' > "$st_tmp/exp_v2.ruchy"
  if ! cmp -s "$d_out/base.ruchy" "$st_tmp/exp_base.ruchy" \
    || ! cmp -s "$d_out/v2.ruchy" "$st_tmp/exp_v2.ruchy"; then
    echo "SELF-TEST FAIL: OUT dir file contents mismatch" >&2
    exit 1
  fi

  # (b) Dead symlink in folder fails non-zero.
  d_dead="$st_tmp/dead"
  mkdir -p "$d_dead"
  printf 'let x = 1\n' > "$d_dead/base.ruchy"
  printf '= base.ruchy 1\nv2.ruchy 2\n' > "$d_dead/variants.txt"
  ln -s "$st_tmp/does-not-exist.ruchy" "$d_dead/broken.ruchy"
  if bash "$self" "$d_dead" >/dev/null 2>&1; then
    echo "SELF-TEST FAIL: dead symlink did not fail" >&2
    exit 1
  fi

  # (c) File containing NUL (\0) or SOH (\001) byte fails non-zero.
  d_nul="$st_tmp/nul"
  mkdir -p "$d_nul"
  printf 'let x = 1\0\n' > "$d_nul/base.ruchy"
  printf '= base.ruchy 1\nv2.ruchy 2\n' > "$d_nul/variants.txt"
  if bash "$self" "$d_nul" >/dev/null 2>&1; then
    echo "SELF-TEST FAIL: NUL byte file did not fail" >&2
    exit 1
  fi

  d_soh="$st_tmp/soh"
  mkdir -p "$d_soh"
  printf 'let x = 1\001\n' > "$d_soh/base.ruchy"
  printf '= base.ruchy 1\nv2.ruchy 2\n' > "$d_soh/variants.txt"
  if bash "$self" "$d_soh" >/dev/null 2>&1; then
    echo "SELF-TEST FAIL: SOH byte file did not fail" >&2
    exit 1
  fi

  # (d) variants.txt referencing a missing base file fails non-zero.
  d_miss="$st_tmp/miss"
  mkdir -p "$d_miss"
  printf 'let x = 1\n' > "$d_miss/base.ruchy"
  printf '= missing.ruchy 1\nv2.ruchy 2\n' > "$d_miss/variants.txt"
  if bash "$self" "$d_miss" >/dev/null 2>&1; then
    echo "SELF-TEST FAIL: missing base file did not fail" >&2
    exit 1
  fi

  # (e) Anti-vacuity: variants.txt declaring "= base.ruchy 1" with zero variant rows fails non-zero.
  d_empty="$st_tmp/empty"
  mkdir -p "$d_empty"
  printf 'let x = 1\n' > "$d_empty/base.ruchy"
  printf '= base.ruchy 1\n' > "$d_empty/variants.txt"
  if bash "$self" "$d_empty" >/dev/null 2>&1; then
    echo "SELF-TEST FAIL: empty variant section at EOF did not fail" >&2
    exit 1
  fi

  d_empty2="$st_tmp/empty2"
  mkdir -p "$d_empty2"
  printf 'let x = 1\n' > "$d_empty2/base.ruchy"
  printf 'let y = 1\n' > "$d_empty2/other.ruchy"
  printf '= base.ruchy 1\n= other.ruchy 1\nv2.ruchy 2\n' > "$d_empty2/variants.txt"
  if bash "$self" "$d_empty2" >/dev/null 2>&1; then
    echo "SELF-TEST FAIL: empty variant section before next header did not fail" >&2
    exit 1
  fi

  # (f) Duplicate program name in variants.txt fails non-zero.
  d_dup="$st_tmp/dup"
  mkdir -p "$d_dup"
  printf 'let x = 1\n' > "$d_dup/base.ruchy"
  printf '= base.ruchy 1\nv2.ruchy 2\nv2.ruchy 3\n' > "$d_dup/variants.txt"
  if bash "$self" "$d_dup" >/dev/null 2>&1; then
    echo "SELF-TEST FAIL: duplicate program name did not fail" >&2
    exit 1
  fi

  echo "SELF-TEST OK: examples.sh self-test passed"
}

if [ "${1:-}" = "--self-test" ]; then
  run_self_test
  exit 0
fi

folder=$(realpath -- "${1:?usage: examples.sh FOLDER [OUT]}")
out=
if [ -n "${2:-}" ]; then
  out=$(realpath -m -- "$2")
  mkdir -p "$out"
fi
cd "$folder"
files=()
for file in *.ruchy *.yaml; do
  if [ -f "$file" ]; then files+=("$file"); fi
  if [ -L "$file" ] && [ ! -e "$file" ]; then
    echo "examples.sh: $file is a dead link" >&2
    exit 1
  fi
done
all() { cat -- variants.txt "${files[@]}"; }
if ! all | tr -d '\000\001' | cmp -s - <(all); then
  echo "examples.sh: a file cannot be read, or has a byte 0 or 1" >&2
  exit 1
fi
OUT=$out LC_ALL=C awk '
  function stop(what) {
    stopped = 1
    print "examples.sh: " what "\n" > "/dev/stderr"
    exit 1
  }
  # The whole file, to its last newline: byte 1 stands in none.
  function load(file, text, lines) {
    lines = RS
    RS = "\001"
    if ((getline text < file) < 1 || text == "") stop("cannot read " file)
    RS = lines
    close(file)
    return text
  }
  # Read again: not every awk says that a disk is full.
  function put(name, text) {
    if (name !~ /^[^.\/\\\n][^\/\\\n]*[.](ruchy|yaml)$/) stop("not a name for a program: " name)
    if (name in written) stop("two programs are called " name)
    written[name] = 1
    if (out == "") { print "\001" name "\n" text; return }
    print text > (out "/" name)
    close(out "/" name)
    if (load(out "/" name) != text) stop("cannot write " out "/" name)
  }
  BEGIN {
    ORS = ""
    out = ENVIRON["OUT"]
    for (i = 2; i < ARGC; i++) { put(ARGV[i], load(ARGV[i])); kept[ARGV[i]] = 1; ARGV[i] = "" }
  }
  $1 == "=" {
    if (alone != "") stop("no program of " alone)
    alone = $2
    if (!($2 in kept)) stop("no program " $2 " in the folder")
    rest = load($2)
    split("", number)
    for (count = 0; match(rest, /[0-9]+(\.[0-9]+)?/); rest = substr(rest, RSTART + RLENGTH)) {
      before[++count] = substr(rest, 1, RSTART - 1)
      number[count] = substr(rest, RSTART, RLENGTH)
    }
    places = split($0, place, " ")
    for (i = 3; i <= places; i++) if (!(place[i] in number) || (i > 3 && place[i] + 0 <= place[i - 1] + 0)) stop($2 " has no number " place[i] " here")
    next
  }
  {
    if (NF != places - 1) stop("line " NR " has " NF " fields")
    alone = ""
    for (i = 3; i <= places; i++) {
      if ($(i - 1) !~ /^[0-9]+(\.[0-9]+)?$/) stop("line " NR ": not a number: " $(i - 1))
      number[place[i]] = $(i - 1)
    }
    text = ""
    for (i = 1; i <= count; i++) text = text before[i] number[i]
    put($1, text rest)
  }
  END { if (!stopped && (NR == 0 || alone != "")) stop("variants.txt ends too early") }
' variants.txt "${files[@]}" | cat # which says that stdout is full; not every awk does
