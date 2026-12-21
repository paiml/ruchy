#!/usr/bin/env bash
# Pure POSIX bash/awk verifier for Unified Spec v3.1 Phase 5 3-Pillar Scorecard
# (`FALSIFY-RUCHY-01`, C-04, Opus Fix #1):
#   - Computes exact one-sided Paired McNemar p-value directly from raw per-task
#     binary outcome arrays (`control_pass`, `trained_pass`, N >= 300)
#   - Uses 5-term Abramowitz & Stegun 7.1.26 rational approximation for 1 - Phi(z)
#     when b + c >= 25 (max abs error 6.95e-8), and exact binomial tail when b + c < 25
#   - Primary metric: pass@1; pivot if p >= 0.01 or observed delta < +5.0pp
#   - pass@5 is reported only (never triggers pivot)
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
  [ -f "$file" ] || { echo "FAIL verify-self-play-scorecard: missing file $file" >&2; return 1; }
  awk '
    function phi_tail(z,    az, t, poly, y) {
      # 1 - Phi(z) via Abramowitz & Stegun 7.1.26 (max abs err 6.95e-8)
      if (z < 0) return 1.0 - phi_tail(-z)
      az = z / sqrt(2.0)
      t = 1.0 / (1.0 + 0.3275911 * az)
      poly = (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t + 0.254829592) * t
      y = poly * exp(-az * az)
      return 0.5 * y
    }
    function binom_tail(b, n,    j, logc, k, sum, term) {
      sum = 0.0
      for (j = b; j <= n; j++) {
        logc = 0.0
        for (k = 1; k <= j; k++) logc += log(n - k + 1) - log(k)
        term = exp(logc - n * log(2.0))
        sum += term
      }
      return sum
    }
    function extract_arr(src, key, out,    s, m, n, i, parts) {
      if (!match(src, "\"" key "\":[[:space:]]*\\[[0-9,[:space:]]*\\]")) return 0
      s = substr(src, RSTART, RLENGTH)
      sub(/^[^\[]*\[/, "", s)
      sub(/\].*$/, "", s)
      gsub(/[[:space:]]+/, "", s)
      if (s == "") return 0
      n = split(s, parts, ",")
      for (i = 1; i <= n; i++) out[i] = parts[i] + 0
      return n
    }
    { buf = buf $0 " " }
    END {
      n0 = extract_arr(buf, "control_pass", c0)
      n1 = extract_arr(buf, "trained_pass", c1)
      if (n0 < 300 || n1 != n0) {
        printf("FAIL verify-self-play-scorecard: need N>=300 paired tasks (got control=%d trained=%d)\n", n0, n1) > "/dev/stderr"
        exit 1
      }
      b = 0; c = 0; p0 = 0; p1 = 0
      for (i = 1; i <= n0; i++) {
        if ((c0[i] != 0 && c0[i] != 1) || (c1[i] != 0 && c1[i] != 1)) {
          printf("FAIL verify-self-play-scorecard: non-binary outcome at task %d\n", i) > "/dev/stderr"
          exit 1
        }
        p0 += c0[i]; p1 += c1[i]
        if (c1[i] == 1 && c0[i] == 0) b++
        if (c1[i] == 0 && c0[i] == 1) c++
      }
      delta = (b - c) / n0
      disc = b + c
      if (disc == 0) {
        pval = 1.0
      } else if (disc >= 25) {
        z = (b - c) / sqrt(disc)
        pval = phi_tail(z)
      } else {
        pval = binom_tail(b, disc)
      }
      printf("scorecard: N=%d control=%.2f%% trained=%.2f%% delta=%+.2fpp b=%d c=%d p_mcnemar_1s=%.6g\n",
             n0, 100.0*p0/n0, 100.0*p1/n0, 100.0*delta, b, c, pval)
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
      printf "{\"control_pass\":["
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
    echo "SELF-TEST FAIL: N=200 accepted (must require N>=300)" >&2; exit 1
  fi
  # 3. Gain < +5.0pp fails (N=300, b=14, c=0 => +4.67pp)
  make_fixture "$tmp/low_delta.json" 300 14 0
  if verify_scorecard "$tmp/low_delta.json" >/dev/null 2>&1; then
    echo "SELF-TEST FAIL: +4.67pp gain accepted (must require >= +5.0pp)" >&2; exit 1
  fi
  # 4. High p-value fails (N=300, b=40, c=25 => +5.0pp, z=1.86, p=0.031 >= 0.01)
  make_fixture "$tmp/high_p.json" 300 40 25
  if verify_scorecard "$tmp/high_p.json" >/dev/null 2>&1; then
    echo "SELF-TEST FAIL: p=0.031 accepted (must require p < 0.01)" >&2; exit 1
  fi
  # 5. Exact small-sample binomial pass (N=300, b=18, c=1 => +5.67pp, disc=19 < 25, p=3.8e-5 < 0.01)
  make_fixture "$tmp/exact_pass.json" 300 18 1
  verify_scorecard "$tmp/exact_pass.json" >/dev/null || {
    echo "SELF-TEST FAIL: exact binomial valid gain rejected" >&2; exit 1
  }
  # 6. Normal approx pass (N=300, b=45, c=15 => +10.0pp, disc=60 >= 25, z=3.87, p=5.4e-5 < 0.01)
  make_fixture "$tmp/norm_pass.json" 300 45 15
  verify_scorecard "$tmp/norm_pass.json" >/dev/null || {
    echo "SELF-TEST FAIL: normal approx valid gain rejected" >&2; exit 1
  }
  echo "SELF-TEST OK: verify-self-play-scorecard assertions passed (6/6)"
  exit 0
fi

[ -n "$SCORECARD" ] || { echo "verify-self-play-scorecard: <scorecard.json> required" >&2; exit 2; }
verify_scorecard "$SCORECARD"
