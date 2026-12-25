#!/usr/bin/env bash
# Pure POSIX bash/awk builder & Brick-tier (<= 64 KiB gz) budget gate for
# https://paiml.github.io/ruchy/ (aprender-present-core 0.82.0 WASM dashboard).
#
# Usage:
#   bash scripts/build-pages.sh <dist_dir>
#   bash scripts/build-pages.sh --self-test
set -euo pipefail

readonly BRICK_BUDGET_BYTES=65536
SELF_TEST=0
SKIP_TREE=0
DIST_DIR=""
WASM_PATH="site/target/wasm32-unknown-unknown/release/ruchy_site.wasm"

while [ "$#" -gt 0 ]; do
  case "$1" in
    --self-test) SELF_TEST=1; shift ;;
    --skip-tree) SKIP_TREE=1; shift ;;
    --wasm) WASM_PATH="${2:-}"; shift 2 ;;
    -h|--help)
      echo "usage: $0 [--self-test] [--wasm <path>] [--skip-tree] <dist_dir>"
      exit 0
      ;;
    *) DIST_DIR="$1"; shift ;;
  esac
done

check_wasm_budget() {
  local wasm="$1"
  if [ ! -f "$wasm" ]; then
    echo "FAIL build-pages: missing wasm artifact $wasm" >&2
    return 1
  fi
  local gz_bytes
  gz_bytes=$(gzip -9 -c "$wasm" | wc -c | tr -d '[:space:]')
  if [ "$gz_bytes" -eq 0 ]; then
    echo "FAIL build-pages: empty wasm artifact $wasm" >&2
    return 1
  fi
  if [ "$gz_bytes" -gt "$BRICK_BUDGET_BYTES" ]; then
    echo "FAIL build-pages: $wasm is ${gz_bytes} B gz (limit ${BRICK_BUDGET_BYTES} B)" >&2
    return 1
  fi
  echo "PASS build-pages [Brick]: $(basename "$wasm") = ${gz_bytes} B gz (<= ${BRICK_BUDGET_BYTES} B)"
}

check_tree_no_wgpu() {
  local tree_txt="$1"
  if printf "%s\n" "$tree_txt" | grep -Eq '(^|[[:space:]])(wgpu|naga)[[:space:]]+v[0-9]'; then
    echo "FAIL build-pages: forbidden crate (wgpu/naga) in site wasm32 tree" >&2
    return 1
  fi
  return 0
}

check_site_lock_sources() {
  local lock="$1"
  [ -f "$lock" ] || { echo "FAIL build-pages: missing $lock" >&2; return 1; }
  local bad
  bad=$(awk '
    /^source = "/ {
      if ($0 !~ /registry\+https:\/\/github\.com\/rust-lang\/crates\.io-index/ && $0 !~ /git\+https:\/\/github\.com\/paiml\//) {
        print $0
      }
    }
  ' "$lock")
  if [ -n "$bad" ]; then
    echo "FAIL build-pages: disallowed source in $lock: $bad" >&2
    return 1
  fi
  return 0
}

# The lines of the manifest from one result file of R4. All of the file must have
# the form that is expected, line by line (blank lines at its end aside), or there
# is no output and no page. Whether the figures are right is not looked at here.
r4_lines() {
  local file="$1" text want got p n=$'\001' number='[0-9]{1,4}[.][0-9]{1,4}'
  # Only printable ASCII, tabs and line ends; so `n`, which stands for a number, is not in it
  if [ "$(LC_ALL=C tr -d '\t\n -~' < "$file" | wc -c)" -ne 0 ]; then
    echo "FAIL build-pages: $file has bytes that no such file should have" >&2
    return 1
  fi
  text=$(cat "$file") # what is compared is what is given out
  want=$(
    printf '# arm64 host, %s, %s\n' "$(basename "$file" -arm64.tsv)" "$n"
    printf '%s\n' "# aarch64, core $n, proven checks left out: true, median of $n runs" "# load at start: $n"
    printf 'track\tprogram\treference s\temitted s\tratio\n'
    for p in $(printf '%s\n' bench/r4/*-small.ruchy bench/r4/*-large.ruchy | sed 's|.*/||; s|[.]ruchy$||' | LC_ALL=C sort); do
      printf '%s\t%s\t%s\t%s\t%s\n' 1 "$p" "$n" "$n" "$n" 2 "$p" "$n" "$n" "$n"
    done
    for t in 1 2; do printf '# track %s: geometric mean %s (target %s), worst %s (floor %s)\n' "$t" "$n" "$n" "$n" "$n"; done
  )
  # Without the names of the two sides, and with `n` for each number and the text of line 1
  got=$(LC_ALL=C sed -E "1s/^(# arm64 host, [-0-9]+, )[ -~]{1,90}\$/\1$n/; 2s/\b[0-9]{1,3}\b/$n/g
    s/^([^#\t]+\t[^\t]+)\t[^\t]+\t[^\t]+\t/\1\t/; s/\b$number\b/$n/g" <<< "$text")
  if [ "$got" != "$want" ]; then
    echo "FAIL build-pages: $file has not the lines that are expected (@ is a number):" >&2
    diff <(echo "$want") <(echo "$got") | tr "$n" @ >&2
    return 1
  fi
  sed -n 's/^# /R4N|/p' <<< "$text"
  awk -F'\t' '$1 == "1" { printf "R4|%s|%s|%s|%s\n", $2, $5, $6, $7 }' <<< "$text"
}

generate_manifest() {
  local out="$1"
  local sp="docs/benchmarks/cross-arch-self-play-receipt.json"
  local sc="docs/benchmarks/self-play-scorecard.json"
  local vs="docs/benchmarks/vs-rust-speedup.json"
  local bx="docs/benchmarks/bench-receipt-x86_64.json"
  local ba="docs/benchmarks/bench-receipt-arm64.json"
  for f in "$sp" "$sc" "$vs" "$bx" "$ba"; do
    if [ ! -s "$f" ]; then
      echo "FAIL build-pages: missing or empty required receipt $f" >&2
      return 1
    fi
  done

  local commit
  commit=$(git rev-parse --short HEAD 2>/dev/null || echo "unknown")
  {
    printf "build_commit=%s\n" "$commit"
    # Panel 0: cross-arch-self-play-receipt.json
    awk '
      function sget(src, k,    s) {
        if (!match(src, "\"" k "\"[[:space:]]*:[[:space:]]*\"[^\"]*\"")) return ""
        s = substr(src, RSTART, RLENGTH); sub(/^[^:]*:[[:space:]]*"/, "", s); sub(/"$/, "", s); return s
      }
      function nget(src, k,    s) {
        if (!match(src, "\"" k "\"[[:space:]]*:[[:space:]]*[-0-9.]+")) return "0"
        s = substr(src, RSTART, RLENGTH); sub(/^[^:]*:[[:space:]]*/, "", s); return s
      }
      function bget(src, k) {
        return (src ~ ("\"" k "\"[[:space:]]*:[[:space:]]*true")) ? "true" : "false"
      }
      { b = b $0 " " }
      END {
        printf "sp_date=%s\n", sget(b, "date_utc")
        printf "sp_rounds=%s\n", nget(b, "rounds")
        printf "sp_bundles=%s\n", nget(b, "emitted_bundles")
        printf "sp_files=%s\n", nget(b, "emitted_files")
        printf "sp_promoted=%s\n", bget(b, "promoted")
        printf "sp_loss_before=%s\n", nget(b, "loss_before")
        printf "sp_loss_after=%s\n", nget(b, "loss_after")
        printf "sp_apr_sha=%s\n", sget(b, "out_apr_sha256")
        printf "sp_triples_sha=%s\n", sget(b, "triples_jsonl_sha256")
        printf "sp_hosts_bit_exact=%s\n", bget(b, "bit_exact")
      }
    ' "$sp"

    # Panel 1: self-play-scorecard.json (including exact discordant b, c counts)
    awk '
      function sget(src, k,    s) {
        if (!match(src, "\"" k "\"[[:space:]]*:[[:space:]]*\"[^\"]*\"")) return ""
        s = substr(src, RSTART, RLENGTH); sub(/^[^:]*:[[:space:]]*"/, "", s); sub(/"$/, "", s); return s
      }
      function nget(src, k,    s) {
        if (!match(src, "\"" k "\"[[:space:]]*:[[:space:]]*[0-9]+")) return "0"
        s = substr(src, RSTART, RLENGTH); sub(/^[^:]*:[[:space:]]*/, "", s); return s
      }
      function aget(src, k, out,    s, n, i, p) {
        if (!match(src, "\"" k "\"[[:space:]]*:[[:space:]]*\\[[0-9,[:space:]]*\\]")) return 0
        s = substr(src, RSTART, RLENGTH); sub(/^[^\[]*\[/, "", s); sub(/\].*$/, "", s); gsub(/[[:space:]]+/, "", s)
        n = split(s, p, ","); for (i = 1; i <= n; i++) out[i] = p[i] + 0; return n
      }
      { buf = buf $0 " " }
      END {
        n0 = aget(buf, "control_pass", c0)
        n1 = aget(buf, "trained_pass", c1)
        b = 0; c = 0
        for (i = 1; i <= n0 && i <= n1; i++) {
          if (c1[i] == 1 && c0[i] == 0) b++
          if (c1[i] == 0 && c0[i] == 1) c++
        }
        printf "sc_n_tasks=%s\n", nget(buf, "n_tasks")
        printf "sc_k_hidden=%s\n", nget(buf, "k_hidden")
        printf "sc_ctrl_p1=%s\n", nget(buf, "control_p1_total")
        printf "sc_trn_p1=%s\n", nget(buf, "trained_p1_total")
        printf "sc_ctrl_p5=%s\n", nget(buf, "control_p5_total")
        printf "sc_trn_p5=%s\n", nget(buf, "trained_p5_total")
        printf "sc_b=%d\n", b
        printf "sc_c=%d\n", c
        printf "sc_commit_sha=%s\n", sget(buf, "commitment_sha256")
        printf "sc_m1_sha=%s\n", sget(buf, "m1_apr_v2_sha256")
      }
    ' "$sc"

    # Panel 2: vs-rust-speedup.json (both x86_64 and aarch64 hosts)
    awk '
      /"arch": "x86_64"/ { tag = "K64" }
      /"arch": "aarch64"/ { tag = "KARM" }
      /"id": "/ { s=$0; sub(/^.*"id": "/, "", s); sub(/".*$/, "", s); id=s }
      /"proved": "/ { s=$0; sub(/^.*"proved": "/, "", s); sub(/".*$/, "", s); pr=s }
      /"ruchy_ms":/ { s=$0; sub(/^.*: /, "", s); sub(/,.*$/, "", s); rm=s }
      /"naive_ms":/ { s=$0; sub(/^.*: /, "", s); sub(/,.*$/, "", s); nm=s }
      /"idiomatic_ms":/ { s=$0; sub(/^.*: /, "", s); sub(/,.*$/, "", s); im=s }
      /"speedup_vs_naive":/ { s=$0; sub(/^.*: /, "", s); sub(/,.*$/, "", s); sn=s }
      /"speedup_vs_idiomatic":/ {
        s=$0; sub(/^.*: /, "", s); sub(/,.*$/, "", s); si=s
        if (tag != "" && id != "") printf "%s|%s|%s|%s|%s|%s|%s|%s\n", tag, id, pr, rm, nm, im, sn, si
      }
    ' "$vs"

    # Panel 3: bench-receipt-{x86_64,arm64}.json
    for pair in "J64:$bx" "JARM:$ba"; do
      tag="${pair%%:*}"
      file="${pair#*:}"
      awk -v tag="$tag" '
        /"file": "/ { s=$0; sub(/^.*"file": "/, "", s); sub(/".*$/, "", s); f=s }
        /"vm_median_ms":/ { s=$0; sub(/^.*: /, "", s); sub(/,.*$/, "", s); vm=s }
        /"jit_median_ms":/ { s=$0; sub(/^.*: /, "", s); sub(/,.*$/, "", s); jm=s }
        /"speedup":/ { s=$0; sub(/^.*: /, "", s); sub(/,.*$/, "", s); sp=s }
        /"rust_median_ms":/ { s=$0; sub(/^.*: /, "", s); sub(/,.*$/, "", s); rm=s }
        /"rust_speedup":/ {
          if (f != "") printf "%s|%s|%s|%s|%s|%s\n", tag, f, vm, jm, rm, sp
          f=""
        }
      ' "$file"
    done

    # The newest run of R4: `R4N` is a comment of the file, `R4` a program of track 1
    r4_lines "$(printf '%s\n' bench/r4/results/????-??-??-arm64.tsv | LC_ALL=C sort | tail -n 1)" || return 1
  } > "$out"

  if [ ! -s "$out" ] || ! grep -q '^K64|' "$out"; then
    echo "FAIL build-pages: generated manifest missing kernel rows" >&2
    return 1
  fi
}

if [ "$SELF_TEST" -eq 1 ]; then
  tmp=$(mktemp -d)
  if [ -z "$tmp" ] || [ "$tmp" = "/" ]; then
    echo "SELF-TEST FAIL: invalid temp dir" >&2; exit 1
  fi
  trap 'if [ -n "${tmp:-}" ] && [ "$tmp" != "/" ]; then rm -rf "$tmp"; fi' EXIT

  # 1. Missing wasm fails (anti-vacuity)
  if check_wasm_budget "$tmp/nope.wasm" >/dev/null 2>&1; then
    echo "SELF-TEST FAIL: missing wasm accepted" >&2; exit 1
  fi
  # 2. Oversized > 64 KiB incompressible wasm fails
  dd if=/dev/urandom of="$tmp/huge.wasm" bs=1024 count=80 2>/dev/null
  if check_wasm_budget "$tmp/huge.wasm" >/dev/null 2>&1; then
    echo "SELF-TEST FAIL: >64 KiB gz wasm accepted" >&2; exit 1
  fi
  # 3. Small valid wasm passes
  printf '\000asm\001\000\000\000' > "$tmp/tiny.wasm"
  check_wasm_budget "$tmp/tiny.wasm" >/dev/null || {
    echo "SELF-TEST FAIL: valid tiny wasm rejected" >&2; exit 1
  }
  # 4. Forbidden wgpu/naga in tree fails
  if check_tree_no_wgpu "ruchy-site v0.1.0\n└── wgpu v0.19.0" >/dev/null 2>&1; then
    echo "SELF-TEST FAIL: wgpu tree accepted" >&2; exit 1
  fi
  if check_tree_no_wgpu "ruchy-site v0.1.0\n└── naga v0.19.0" >/dev/null 2>&1; then
    echo "SELF-TEST FAIL: naga tree accepted" >&2; exit 1
  fi
  # 5. Clean tree passes
  check_tree_no_wgpu "ruchy-site v0.1.0\n└── aprender-present-core v0.82.0" || {
    echo "SELF-TEST FAIL: clean tree rejected" >&2; exit 1
  }
  # 6. Disallowed lockfile source fails
  printf 'source = "git+https://evil.example/repo"\n' > "$tmp/bad.lock"
  if check_site_lock_sources "$tmp/bad.lock" >/dev/null 2>&1; then
    echo "SELF-TEST FAIL: disallowed lock source accepted" >&2; exit 1
  fi
  # 7. Any line of an R4 result file that is damaged, missing or too many fails
  r4=2026-12-24-arm64.tsv
  r4_lines "bench/r4/results/$r4" > "$tmp/r4" || { echo "SELF-TEST FAIL: good R4 file rejected" >&2; exit 1; }
  # without its last line end, or with more of them, the file gives the same lines
  { head -c -1 "bench/r4/results/$r4" > "$tmp/$r4" && r4_lines "$tmp/$r4" | cmp - "$tmp/r4" &&
    printf '\n\n\n' >> "$tmp/$r4" && r4_lines "$tmp/$r4" | cmp - "$tmp/r4"; } >&2 || {
    echo "SELF-TEST FAIL: the end of an R4 file changes its lines" >&2; exit 1
  }
  while read -r fault; do
    sed -E "$fault" "bench/r4/results/$r4" > "$tmp/$r4"
    if cmp -s "bench/r4/results/$r4" "$tmp/$r4" || r4_lines "$tmp/$r4" > "$tmp/r4" 2>&1; then
      echo "SELF-TEST FAIL: R4 file accepted after: $fault" >&2; exit 1
    fi
  done <<'FAULTS'
s/1.008/1.0.08/
s/1.008/1,008/
s/1.008/-1.008/
s/1.021$/NaN/
s/1.021$/N/
s/1.021$/\x01/
s/0.42$/&\x00/
1s/, quiet.*//
1s/quiet.*//
s/1.021$/1e3/
s/1.021$/12345.6/
s/^(1.parse-small.*)1.021$/\1.021/
/^1.parse-small/p
/^1.parse-small/d
s/^1.parse-small/1\tparse-large/
s/^1.parse-small.*/&\n1\tother\ta\tb\t9.0\t0.001\t-5/
s/^1.parse-small.*/&\t1.0/
/track 1:/d
s/track 1:/track 2:/
s/^# load at start: .*/# load at start: ./
/^#/d
1s/12-24/12-23/
1s/$/ and more words than fit into the chart, so many that they would run over its edge/
s/$/\r/
FAULTS
  echo "SELF-TEST OK: build-pages assertions passed (7/7)"
  exit 0
fi

[ -n "$DIST_DIR" ] || { echo "build-pages: <dist_dir> required" >&2; exit 2; }
case "$DIST_DIR" in
  *../*|*/..|..|/*)
    echo "FAIL build-pages: <dist_dir> must be a safe relative path (got $DIST_DIR)" >&2
    exit 2
    ;;
esac
mkdir -p "$DIST_DIR" # bashrs disable-line=SEC010 (validated relative path above)
check_wasm_budget "$WASM_PATH"
check_site_lock_sources "site/Cargo.lock"
if [ "$SKIP_TREE" -eq 0 ]; then
  tree_out=$(cargo tree --manifest-path site/Cargo.toml --target wasm32-unknown-unknown --locked)
  check_tree_no_wgpu "$tree_out"
fi
cp site/index.html "$DIST_DIR/index.html" # bashrs disable-line=SEC010 (validated relative path)
cp site/app.js "$DIST_DIR/app.js" # bashrs disable-line=SEC010 (validated relative path)
cp "$WASM_PATH" "$DIST_DIR/ruchy_site.wasm" # bashrs disable-line=SEC010 (validated relative path)
generate_manifest "$DIST_DIR/manifest.txt"
(cd "$DIST_DIR" && sha256sum index.html app.js ruchy_site.wasm manifest.txt > MANIFEST.sha256) # bashrs disable-line=SEC010 (validated relative path)
echo "PASS build-pages: assembled $DIST_DIR (verified Brick budget + MANIFEST.sha256)"
