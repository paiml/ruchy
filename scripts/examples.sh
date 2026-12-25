#!/usr/bin/env bash
# examples.sh FOLDER [OUT]
#
# Every program of FOLDER (examples/wasm or examples/yaml): its files, and those
# that differ from one of them only in numbers, which stand in its variants.txt.
# They are written to OUT, or to stdout, each after a line of byte 1 and its name.
#
# variants.txt: "= FILE PLACE ..." names a file and which of its numbers change
# (1 is the first). Each line below it is a program: its name, then its numbers.
set -euo pipefail
folder=$(realpath -- "${1:?usage: examples.sh FOLDER [OUT]}")
out=
if [ -n "${2:-}" ]; then
  out=$(realpath -m -- "$2")
  mkdir -p "$out"
fi
cd "$folder"
shopt -s nullglob dotglob
files=(*.ruchy *.yaml)
if LC_ALL=C grep -l $'\001' -- variants.txt "${files[@]}" >&2; then
  echo "examples.sh: byte 1 stands in these files" >&2
  exit 1
fi
LC_ALL=C awk -v out="$out" '
  function stop(what) {
    stopped = 1
    print "examples.sh: " what "\n" > "/dev/stderr"
    exit 1
  }
  # The whole file, to its last newline: byte 1 stands in none.
  function load(file, text, more, lines) {
    lines = RS
    RS = "\001"
    if ((getline text < file) < 1 || text == "") stop("cannot read " file)
    if ((getline more < file) != 0) stop("byte 0 in " file)
    RS = lines
    close(file)
    return text
  }
  # Read again: not every awk says that a disk is full.
  function put(name, text) {
    if (name in written) stop("two programs are called " name)
    written[name] = 1
    if (out == "") { print "\001" name "\n" text; return }
    print text > (out "/" name)
    close(out "/" name)
    if (load(out "/" name) != text) stop("cannot write " out "/" name)
  }
  BEGIN {
    ORS = ""
    for (i = 2; i < ARGC; i++) { put(ARGV[i], load(ARGV[i])); ARGV[i] = "" }
  }
  $1 == "=" {
    if (alone != "") stop("no program of " alone)
    alone = $2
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
