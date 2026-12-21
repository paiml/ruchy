#!/usr/bin/env bash
# Pure POSIX bash/awk verifier for Unified Spec v3.1 Phase 5 3-Pillar Scorecard
# (`FALSIFY-RUCHY-01`, C-04, Opus Fix #1, Fable52 P1 #4/#5/#6):
#   - Computes EXACT one-sided Paired McNemar binomial tail p-value for ALL n = b + c
#     directly from strict binary arrays (`control_pass`, `trained_pass`, N >= 300)
#   - Enforces run-binding metadata (`schema_version`, `n_tasks`, `k_hidden >= 8`,
#     64-hex `m1_apr_v2_sha256`, non-placeholder 64-hex `commitment_sha256`)
#   - Primary metric: pass@1; pivot if p >= 0.01 or observed delta < +5.0pp
#   - Exit codes: 0 = PASS, 1 = PIVOT_REQUIRED, 2 = malformed / schema error
#
# Usage:
#   bash scripts/verify-self-play-scorecard.sh <scorecard.json>
#   bash scripts/verify-self-play-scorecard.sh --self-test
set -euo pipefail

SELF_TEST=0
SCORECARD=""

while [ "$#" -gt 0 ]; do
  case "$1" in
    --self-test) SELF_TEST=1; shift ;;
    -h|--help)
      echo "usage: $0 [--self-test] <scorecard.json>"
      exit 0
      ;;
    *) SCORECARD="$1"; shift ;;
  esac
done

verify_scorecard() {
  local file="$1"
  [ -f "$file" ] || { echo "FAIL verify-self-play-scorecard: missing file $file" >&2; return 2; }
  awk '
    function binom_tail(b, n,    j, k, logc, sum, term) {
      # Exact O(n) log-space binomial tail: sum_{j=b..n} C(n, j) * 2^{-n}
      if (b <= 0) return 1.0
      if (b > n) return 0.0
      logc = 0.0
      for (k = 1; k <= b; k++) logc += log(n - k + 1) - log(k)
      sum = exp(logc - n * log(2.0))
      for (j = b; j < n; j++) {
        logc += log(n - j) - log(j + 1)
        term = exp(logc - n * log(2.0))
        sum += term
      }
      return (sum > 1.0) ? 1.0 : sum
    }
    function is_hex64(s) {
      return (length(s) == 64 && s ~ /^[0-9a-f]+$/)
    }
    function count_key(src, key,    s, n) {
      s = src; n = 0
      while (match(s, "\"" key "\"[[:space:]]*:")) {
        n++
        s = substr(s, RSTART + RLENGTH)
      }
      return n
    }
    function extract_str(src, key,    s) {
      if (!match(src, "\"" key "\"[[:space:]]*:[[:space:]]*\"[^\"]*\"")) return ""
      s = substr(src, RSTART, RLENGTH)
      sub(/^[^:]*:[[:space:]]*"/, "", s)
      sub(/"$/, "", s)
      return s
    }
    function extract_int(src, key,    s) {
      if (!match(src, "\"" key "\"[[:space:]]*:[[:space:]]*[0-9]+")) return 0
      s = substr(src, RSTART, RLENGTH)
      sub(/^[^:]*:[[:space:]]*/, "", s)
      return s + 0
    }
    function extract_bin_arr(src, key, out,    s, n, i, parts) {
      if (!match(src, "\"" key "\"[[:space:]]*:[[:space:]]*\\[[0-9,[:space:]]*\\]")) return 0
      s = substr(src, RSTART, RLENGTH)
      sub(/^[^\[]*\[/, "", s)
      sub(/\].*$/, "", s)
      gsub(/[[:space:]]+/, "", s)
      if (s !~ /^[01](,[01])*$/) return 0
      n = split(s, parts, ",")
      for (i = 1; i <= n; i++) out[i] = parts[i] + 0
      return n
    }
    { buf = buf $0 " " }
    END {
      if (count_key(buf, "control_pass") != 1 || count_key(buf, "trained_pass") != 1 || count_key(buf, "commitment_sha256") != 1 || count_key(buf, "n_tasks") != 1) {
        printf("FAIL verify-self-play-scorecard: missing or duplicate required JSON key\n") > "/dev/stderr"
        exit 2
      }
      schema = extract_str(buf, "schema_version")
      if (schema != "ruchy-self-play-scorecard-v1") {
        printf("FAIL verify-self-play-scorecard: bad schema_version=%s\n", schema) > "/dev/stderr"
        exit 2
      }
      n_decl = extract_int(buf, "n_tasks")
      k_hid = extract_int(buf, "k_hidden")
      m1_sha = extract_str(buf, "m1_apr_v2_sha256")
      commit_sha = extract_str(buf, "commitment_sha256")
      if (k_hid < 8) {
        printf("FAIL verify-self-play-scorecard: k_hidden=%d < 8\n", k_hid) > "/dev/stderr"
        exit 2
      }
      if (!is_hex64(m1_sha)) {
        printf("FAIL verify-self-play-scorecard: invalid m1_apr_v2_sha256\n") > "/dev/stderr"
        exit 2
      }
      if (!is_hex64(commit_sha) || commit_sha == "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855") {
        printf("FAIL verify-self-play-scorecard: invalid or placeholder commitment_sha256\n") > "/dev/stderr"
        exit 2
      }
      n0 = extract_bin_arr(buf, "control_pass", c0)
      n1 = extract_bin_arr(buf, "trained_pass", c1)
      if (n_decl < 300 || n0 < 300 || n1 != n0 || n_decl != n0) {
        printf("FAIL verify-self-play-scorecard: need N>=300 strict binary paired tasks (decl=%d control=%d trained=%d)\n", n_decl, n0, n1) > "/dev/stderr"
        exit 2
      }
      b = 0; c = 0; p0 = 0; p1 = 0
      for (i = 1; i <= n0; i++) {
        p0 += c0[i]; p1 += c1[i]
        if (c1[i] == 1 && c0[i] == 0) b++
        if (c1[i] == 0 && c0[i] == 1) c++
      }
      delta = (b - c) / n0
      disc = b + c
      pval = (disc == 0) ? 1.0 : binom_tail(b, disc)
      printf("scorecard: N=%d k=%d control=%.2f%% trained=%.2f%% delta=%+.2fpp b=%d c=%d p_exact_1s=%.6g\n",
             n0, k_hid, 100.0*p0/n0, 100.0*p1/n0, 100.0*delta, b, c, pval)
      if (delta < 0.05 || pval >= 0.01) {
        printf("PIVOT_REQUIRED verify-self-play-scorecard: delta=%+.2fpp (< +5.0pp) or p=%.6g (>= 0.01)\n",
               100.0*delta, pval) > "/dev/stderr"
        exit 1
      }
      printf("PASS verify-self-play-scorecard: significant pass@1 gain over grammar+random control\n")
    }
  ' "$file"
}

make_fixture() {
  local out="$1" n="$2" b="$3" c="$4"
  awk -v n="$n" -v b="$b" -v c="$c" '
    BEGIN {
      printf "{\"schema_version\":\"ruchy-self-play-scorecard-v1\",\"n_tasks\":%d,\"k_hidden\":8,", n
      printf "\"m1_apr_v2_sha256\":\"cd09429c04fdc2b25c3fad2591fb6009e3e9efd8645ee9630e307834f45667c3\","
      printf "\"commitment_sha256\":\"c39d4530f4a7acae5dbb47cfefb38a31cef7d0810dfc70782789d44011c7772f\","
      printf "\"control_pass\":["
      for (i = 1; i <= n; i++) {
        v = (i <= c) ? 1 : 0
        printf "%s%d", (i > 1 ? "," : ""), v
      }
      printf "],\"trained_pass\":["
      for (i = 1; i <= n; i++) {
        v = (i > c && i <= c + b) ? 1 : 0
        printf "%s%d", (i > 1 ? "," : ""), v
      }
      printf "]}\n"
    }
  ' > "$out"
}

if [ "$SELF_TEST" -eq 1 ]; then
  tmp=$(mktemp -d)
  if [ -z "$tmp" ] || [ "$tmp" = "/" ]; then
    echo "SELF-TEST FAIL: invalid temp dir" >&2
    exit 1
  fi
  trap 'if [ -n "${tmp:-}" ] && [ "$tmp" != "/" ]; then rm -rf "$tmp"; fi' EXIT

  # 1. Missing file fails
  if verify_scorecard "$tmp/nope.json" >/dev/null 2>&1; then
    echo "SELF-TEST FAIL: missing file accepted" >&2; exit 1
  fi
  # 2. Underpowered N=200 fails (must enforce N>=300)
  make_fixture "$tmp/small.json" 200 30 5
  if verify_scorecard "$tmp/small.json" >/dev/null 2>&1; then
    echo "SELF-TEST FAIL: N=200 accepted" >&2; exit 1
  fi
  # 3. Gain < +5.0pp fails (N=300, b=14, c=0 => +4.67pp)
  make_fixture "$tmp/low_delta.json" 300 14 0
  if verify_scorecard "$tmp/low_delta.json" >/dev/null 2>&1; then
    echo "SELF-TEST FAIL: +4.67pp gain accepted" >&2; exit 1
  fi
  # 4. High p-value fails (N=300, b=40, c=25)
  make_fixture "$tmp/high_p.json" 300 40 25
  if verify_scorecard "$tmp/high_p.json" >/dev/null 2>&1; then
    echo "SELF-TEST FAIL: high p-value accepted" >&2; exit 1
  fi
  # 5. Exact small-sample binomial pass (N=300, b=18, c=1 => p=3.8e-5 < 0.01)
  make_fixture "$tmp/exact_pass.json" 300 18 1
  verify_scorecard "$tmp/exact_pass.json" >/dev/null || {
    echo "SELF-TEST FAIL: exact binomial valid gain rejected" >&2; exit 1
  }
  # 6. Exact large-sample binomial pass (N=300, b=45, c=15 => +10.0pp, p=6.7e-5 < 0.01)
  make_fixture "$tmp/large_pass.json" 300 45 15
  verify_scorecard "$tmp/large_pass.json" >/dev/null || {
    echo "SELF-TEST FAIL: exact large-sample valid gain rejected" >&2; exit 1
  }
  # 7. Fable52 P1 #4: b=62, c=38 (exact p=0.01049 >= 0.01) MUST trigger PIVOT
  make_fixture "$tmp/borderline_62_38.json" 300 62 38
  if verify_scorecard "$tmp/borderline_62_38.json" >/dev/null 2>&1; then
    echo "SELF-TEST FAIL: borderline b=62,c=38 (exact p=0.01049) falsely passed" >&2; exit 1
  fi
  # 8. Fable52 P1 #5: 299 commas with no digits MUST be rejected
  awk 'BEGIN{printf "{\"schema_version\":\"ruchy-self-play-scorecard-v1\",\"n_tasks\":300,\"k_hidden\":8,\"m1_apr_v2_sha256\":\"cd09429c04fdc2b25c3fad2591fb6009e3e9efd8645ee9630e307834f45667c3\",\"commitment_sha256\":\"c39d4530f4a7acae5dbb47cfefb38a31cef7d0810dfc70782789d44011c7772f\",\"control_pass\":["; for(i=1;i<300;i++) printf ","; printf "],\"trained_pass\":["; for(i=1;i<=300;i++) printf "%s%d",(i>1?",":""),(i<=40?1:0); printf "]}\n"}' > "$tmp/commas.json"
  if verify_scorecard "$tmp/commas.json" >/dev/null 2>&1; then
    echo "SELF-TEST FAIL: empty-comma spoofed array accepted" >&2; exit 1
  fi
  echo "SELF-TEST OK: verify-self-play-scorecard assertions passed (8/8)"
  exit 0
fi

[ -n "$SCORECARD" ] || { echo "verify-self-play-scorecard: <scorecard.json> required" >&2; exit 2; }
verify_scorecard "$SCORECARD"
