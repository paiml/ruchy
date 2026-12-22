#!/usr/bin/env bash
# Compares the rows of scripts/measure-caps.sh with their limits. Fails when a
# measure is over its limit, has none, was not taken, or stands twice.
#
#   scripts/check-caps.sh MEASURED.tsv LIMITS.tsv
#   scripts/check-caps.sh --self-test
set -euo pipefail

check() {
  awk -F'\t' '
    /^#/ || !NF { next }
    NF != 3 || $3 !~ /^[1-9][0-9]*$/ { print "not a row of " FILENAME ": " $0; bad = 1; next }
    seen[FILENAME, $1, $2]++ { print "twice in " FILENAME ": " $1 " " $2; bad = 1; next }
    FILENAME == ARGV[1] { got[$1 "\t" $2] = $3; machine[$1] = 1; n++; next }
    machine[$1] { limit[$1 "\t" $2] = $3 }
    END {
      if (!n) { print "nothing was measured"; bad = 1 }
      for (k in got) {
        name = k; sub("\t", " ", name)
        if (!(k in limit)) { print name ": has no limit"; bad = 1; continue }
        over = got[k] > limit[k] + 0
        printf "%s: %d, %.2f%% of its limit %d%s\n", name, got[k], 100 * got[k] / limit[k], limit[k], over ? ": OVER" : ""
        if (over) bad = 1
      }
      for (k in limit) if (!(k in got)) { name = k; sub("\t", " ", name); print name ": was not measured"; bad = 1 }
      exit bad
    }' "$1" "$2" | LC_ALL=C sort
}

self_test() {
  local dir
  dir=$(mktemp -d)
  printf '# limits\nm\ta\t100\nm\tb\t50\nother\ta\t1\n' >"$dir/limits"
  expect() {
    local want=$1 text=$2 rows=$3 out status=0
    printf '%b' "$rows" >"$dir/rows"
    out=$(check "$dir/rows" "$dir/limits") || status=1
    if [ "$status" != "$want" ] || [[ "$out" != *"$text"* ]]; then
      echo "check-caps self-test: wanted $want and \`$text\`, got $status and: $out" >&2
      exit 1
    fi
  }
  expect 0 "m a: 100, 100.00% of its limit 100" 'm\ta\t100\nm\tb\t9\n'
  expect 1 "m a: 101, 101.00% of its limit 100: OVER" 'm\ta\t101\nm\tb\t9\n'
  expect 1 "m b: was not measured" 'm\ta\t1\n'
  expect 1 "m c: has no limit" 'm\ta\t1\nm\tb\t1\nm\tc\t1\n'
  expect 1 "nothing was measured" ''
  expect 1 "twice in" 'm\ta\t1\nm\ta\t1\nm\tb\t1\n'
  expect 1 "not a row" 'm\ta\t\nm\tb\t1\n'
  expect 1 "has no limit" 'new\ta\t1\n'
  rm -rf "${dir:?}"
  echo "check-caps: self-test passed"
}

if [ "${1:-}" = --self-test ]; then
  self_test
else
  check "${1:?usage: scripts/check-caps.sh MEASURED.tsv LIMITS.tsv}" "${2:?needs the limits}"
fi
