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
folder=${1:?usage: examples.sh FOLDER [OUT]}
out=${2:-}
if [ -n "$out" ]; then
  mkdir -p "$out"
  out=$(cd "$out" && pwd)
fi
cd "$folder"
files=(*.ruchy *.yaml)
for i in "${!files[@]}"; do
  [ -f "${files[$i]}" ] || unset "files[$i]"
done
LC_ALL=C awk -v out="$out" '
  function load(file, line, text) {
    while ((getline line < file) > 0) text = text line "\n"
    close(file)
    return text
  }
  function put(name, text) {
    if (out == "") { print "\001" name "\n" text; return }
    print text > (out "/" name)
    close(out "/" name)
  }
  BEGIN {
    ORS = ""
    for (i = 2; i < ARGC; i++) { put(ARGV[i], load(ARGV[i])); ARGV[i] = "" }
  }
  $1 == "=" {
    rest = load($2)
    for (count = 0; match(rest, /[0-9]+(\.[0-9]+)?/); rest = substr(rest, RSTART + RLENGTH)) {
      before[++count] = substr(rest, 1, RSTART - 1)
      number[count] = substr(rest, RSTART, RLENGTH)
    }
    places = split($0, place, " ")
    next
  }
  {
    if (NF != places - 1) { print "examples.sh: line " NR " has " NF " fields\n" > "/dev/stderr"; exit 1 }
    for (i = 3; i <= places; i++) number[place[i]] = $(i - 1)
    text = ""
    for (i = 1; i <= count; i++) text = text before[i] number[i]
    put($1, text rest)
  }
' variants.txt "${files[@]}"
