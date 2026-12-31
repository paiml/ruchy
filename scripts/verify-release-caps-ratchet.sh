#!/usr/bin/env bash
# Zero-Python verifier for bench/caps/limits.tsv schema, nightly quiet-host
# loadavg gating, and the +1% release-cut caps ratchet (paiml/ruchy#675).
#
# Usage:
#   scripts/verify-release-caps-ratchet.sh --self-test
#   scripts/verify-release-caps-ratchet.sh --check-limits <limits.tsv>
#   scripts/verify-release-caps-ratchet.sh --ratchet <old_limits.tsv> <measured.tsv> \
#       [--loadavg <val>] [--allow-loosen <ruling-ref>]
set -euo pipefail

SELF_TEST_TMP_DIR=""
EXPECTED_HEADER='# <machine>	<measure>	<limit>; see README.md'

usage() {
  printf 'usage: %s --self-test | --check-limits <limits.tsv> | --ratchet <old.tsv> <measured.tsv> [--loadavg <val>] [--allow-loosen <ref>]\n' "$0" >&2
  return 2
}

check_loadavg() {
  local val="$1"
  if ! printf '%s' "$val" | grep -Eq '^[0-9]+(\.[0-9]+)?$'; then
    printf 'verify-release-caps-ratchet: invalid non-numeric --loadavg: %s\n' "$val" >&2
    return 1
  fi
  if ! awk -v v="$val" 'BEGIN { exit !((v + 0.0) < 1.0) }'; then
    printf 'verify-release-caps-ratchet: host not quiet (--loadavg %s >= 1.0)\n' "$val" >&2
    return 1
  fi
}

check_limits_tsv() {
  local file="$1"
  local require_header="${2:-1}"

  if [ ! -f "$file" ]; then
    printf 'verify-release-caps-ratchet: missing file: %s\n' "$file" >&2
    return 1
  fi
  if [ ! -s "$file" ]; then
    printf 'verify-release-caps-ratchet: empty file (anti-vacuity): %s\n' "$file" >&2
    return 1
  fi

  awk -F '\t' -v req_hdr="$require_header" -v exp_hdr="$EXPECTED_HEADER" -v fname="$file" '
  function fail(msg) {
    printf("verify-release-caps-ratchet: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    bad = 1
    exit 1
  }
  BEGIN {
    bad = 0
    rows = 0
  }
  {
    if ($0 ~ /[\x00-\x08\x0b-\x1f\x7f]/) fail("control character not allowed")
    if ($0 == "") fail("blank line not allowed")
    if (NR == 1 && substr($0, 1, 1) == "#") {
      if (req_hdr == 1 && $0 != exp_hdr) fail("unexpected header line")
      next
    }
    if (NR == 1 && req_hdr == 1) fail("missing required header on line 1")
    if (substr($0, 1, 1) == "#") fail("comment line only permitted on line 1")
    if (NF != 3) fail("expected exactly 3 tab-separated columns, got " NF)
    if ($1 !~ /^[A-Za-z0-9_.-]+$/) fail("invalid machine identifier: " $1)
    if ($2 !~ /^[A-Za-z0-9_.-]+$/) fail("invalid measure identifier: " $2)
    if ($3 !~ /^[1-9][0-9]*$/ || length($3) > 15) fail("limit must be a positive integer (<=15 digits): " $3)
    key = $1 "\t" $2
    if (key in seen) fail("duplicate key: " $1 " " $2)
    seen[key] = 1
    rows++
  }
  END {
    if (bad) exit 1
    if (rows == 0) {
      printf("verify-release-caps-ratchet: %s: zero data rows (anti-vacuity)\n", fname) > "/dev/stderr"
      exit 1
    }
    printf("verify-release-caps-ratchet: limits OK (%s: %d rows)\n", fname, rows)
  }
  ' "$file"
}

run_ratchet() {
  local old_file="$1"
  local meas_file="$2"
  local loadavg="$3"
  local allow_loosen="$4"

  if [ -n "$loadavg" ]; then
    check_loadavg "$loadavg" || return 1
  fi
  if [ -n "$allow_loosen" ]; then
    if ! printf '%s' "$allow_loosen" | grep -Eq '^[!-~]+$'; then
      printf 'verify-release-caps-ratchet: invalid --allow-loosen ruling reference: %s\n' "$allow_loosen" >&2
      return 1
    fi
  fi

  check_limits_tsv "$old_file" 1 >/dev/null || return 1
  check_limits_tsv "$meas_file" 0 >/dev/null || return 1

  awk -F '\t' -v allow_ref="$allow_loosen" '
  function ceil_plus_1pct(m) {
    return m + int((m + 99) / 100)
  }
  FNR == NR {
    if (FNR == 1 && substr($0, 1, 1) == "#") next
    key = $1 "\t" $2
    old_val[key] = $3 + 0
    old_keys[++n_old] = key
    next
  }
  {
    if (FNR == 1 && substr($0, 1, 1) == "#") next
    key = $1 "\t" $2
    meas_val[key] = $3 + 0
    if (!(key in old_val)) {
      printf("verify-release-caps-ratchet: unexpected extra key in measured TSV: %s %s\n", $1, $2) > "/dev/stderr"
      err = 1
    }
  }
  END {
    if (err) exit 1
    tightened = 0
    held = 0
    loosened = 0
    for (i = 1; i <= n_old; i++) {
      key = old_keys[i]
      if (!(key in meas_val)) {
        printf("verify-release-caps-ratchet: missing key in measured TSV: %s\n", key) > "/dev/stderr"
        err = 1
        continue
      }
      o = old_val[key]
      m = meas_val[key]
      cand = ceil_plus_1pct(m)
      if (cand > o) {
        loosened++
        if (allow_ref == "") {
          printf("verify-release-caps-ratchet: unapproved loosening for %s (old=%.0f measured=%.0f candidate=%.0f)\n",
            key, o, m, cand) > "/dev/stderr"
          err = 1
        } else {
          printf("verify-release-caps-ratchet: AUDIT loosen (%s): %s old=%.0f measured=%.0f candidate=%.0f\n",
            allow_ref, key, o, m, cand)
        }
      } else if (cand < o) {
        tightened++
      } else {
        held++
      }
    }
    if (err) exit 1
    if (loosened > 0) {
      printf("verify-release-caps-ratchet: ratchet OK with ruling %s (%d tightened, %d held, %d loosened)\n",
        allow_ref, tightened, held, loosened)
    } else {
      printf("verify-release-caps-ratchet: ratchet OK (%d tightened, %d held, 0 loosened)\n",
        tightened, held)
    }
  }
  ' "$old_file" "$meas_file"
}

expect_fail() {
  local label="$1"
  shift
  if "$@" >/dev/null 2>&1; then
    printf 'self-test FAIL (%s): expected failure but succeeded\n' "$label" >&2
    return 1
  fi
  SELF_TEST_PASS=$((SELF_TEST_PASS + 1))
}

expect_pass() {
  local label="$1"
  shift
  if ! "$@" >/dev/null 2>&1; then
    printf 'self-test FAIL (%s): expected pass but failed\n' "$label" >&2
    return 1
  fi
  SELF_TEST_PASS=$((SELF_TEST_PASS + 1))
}

run_self_test() {
  SELF_TEST_TMP_DIR="$(mktemp -d)"
  trap 'if [ -n "${SELF_TEST_TMP_DIR:-}" ]; then rm -rf "${SELF_TEST_TMP_DIR}"; fi' EXIT
  SELF_TEST_PASS=0

  local base_old="${SELF_TEST_TMP_DIR}/old.tsv"
  printf '%s\nx86_64\tbinary-bytes\t5000000\nx86_64\tbuild-ruchy\t15000000000\ngithub\tlongest-ci-job-seconds\t240\n' \
    "$EXPECTED_HEADER" >"$base_old"

  local tight_meas="${SELF_TEST_TMP_DIR}/tight.tsv"
  printf 'x86_64\tbinary-bytes\t4800000\nx86_64\tbuild-ruchy\t14500000000\ngithub\tlongest-ci-job-seconds\t200\n' \
    >"$tight_meas"

  local loose_meas="${SELF_TEST_TMP_DIR}/loose.tsv"
  printf 'x86_64\tbinary-bytes\t5100000\nx86_64\tbuild-ruchy\t14500000000\ngithub\tlongest-ci-job-seconds\t200\n' \
    >"$loose_meas"

  # 1. missing file -> fail
  expect_fail "missing-file" check_limits_tsv "${SELF_TEST_TMP_DIR}/nope.tsv" 1

  # 2. empty file (anti-vacuity) -> fail
  local empty_f="${SELF_TEST_TMP_DIR}/empty.tsv"
  : >"$empty_f"
  expect_fail "empty-file" check_limits_tsv "$empty_f" 1

  # 3. header-only file (anti-vacuity) -> fail
  local hdr_only="${SELF_TEST_TMP_DIR}/hdr-only.tsv"
  printf '%s\n' "$EXPECTED_HEADER" >"$hdr_only"
  expect_fail "header-only" check_limits_tsv "$hdr_only" 1

  # 4. malformed non-numeric row -> fail
  local bad_num="${SELF_TEST_TMP_DIR}/bad-num.tsv"
  printf '%s\nx86_64\tbinary-bytes\tabc\n' "$EXPECTED_HEADER" >"$bad_num"
  expect_fail "non-numeric-limit" check_limits_tsv "$bad_num" 1

  # 5. wrong column count -> fail
  local bad_cols="${SELF_TEST_TMP_DIR}/bad-cols.tsv"
  printf '%s\nx86_64\tbinary-bytes\n' "$EXPECTED_HEADER" >"$bad_cols"
  expect_fail "wrong-columns" check_limits_tsv "$bad_cols" 1

  # 6. duplicate key -> fail
  local dup_f="${SELF_TEST_TMP_DIR}/dup.tsv"
  printf '%s\nx86_64\tbinary-bytes\t5000000\nx86_64\tbinary-bytes\t4900000\n' "$EXPECTED_HEADER" >"$dup_f"
  expect_fail "duplicate-key" check_limits_tsv "$dup_f" 1

  # 7. missing header -> fail
  local no_hdr="${SELF_TEST_TMP_DIR}/no-hdr.tsv"
  printf 'x86_64\tbinary-bytes\t5000000\n' >"$no_hdr"
  expect_fail "missing-header" check_limits_tsv "$no_hdr" 1

  # 8-10. noisy or invalid loadavg -> fail
  expect_fail "loadavg-1.00" run_ratchet "$base_old" "$tight_meas" "1.00" ""
  expect_fail "loadavg-1.50" run_ratchet "$base_old" "$tight_meas" "1.50" ""
  expect_fail "loadavg-non-numeric" run_ratchet "$base_old" "$tight_meas" "abc" ""

  # 11-12. mismatched key sets -> fail
  local missing_key="${SELF_TEST_TMP_DIR}/missing-key.tsv"
  printf 'x86_64\tbinary-bytes\t4800000\ngithub\tlongest-ci-job-seconds\t200\n' >"$missing_key"
  expect_fail "missing-key" run_ratchet "$base_old" "$missing_key" "0.25" ""

  local extra_key="${SELF_TEST_TMP_DIR}/extra-key.tsv"
  printf 'x86_64\tbinary-bytes\t4800000\nx86_64\tbuild-ruchy\t14500000000\ngithub\tlongest-ci-job-seconds\t200\nx86_64\textra-cap\t10\n' >"$extra_key"
  expect_fail "extra-key" run_ratchet "$base_old" "$extra_key" "0.25" ""

  # 13. unapproved loosening -> fail
  expect_fail "unapproved-loosen" run_ratchet "$base_old" "$loose_meas" "0.25" ""

  # 14. approved loosening with --allow-loosen -> pass
  expect_pass "approved-loosen" run_ratchet "$base_old" "$loose_meas" "0.25" "owner-ruling-2026-12-31"

  # 15. clean tightening within +1% on quiet host -> pass
  expect_pass "clean-tighten" run_ratchet "$base_old" "$tight_meas" "0.42" ""

  # 16. valid limits TSV -> pass
  expect_pass "valid-limits" check_limits_tsv "$base_old" 1

  printf 'verify-release-caps-ratchet: --self-test PASS (%d/%d cases)\n' "$SELF_TEST_PASS" "$SELF_TEST_PASS"
}

main() {
  if [ "$#" -lt 1 ]; then
    usage
  fi
  local mode="$1"
  shift
  case "$mode" in
    --self-test)
      [ "$#" -eq 0 ] || usage
      run_self_test
      ;;
    --check-limits)
      [ "$#" -eq 1 ] || usage
      check_limits_tsv "$1" 1
      ;;
    --ratchet)
      [ "$#" -ge 2 ] || usage
      local old_f="$1"
      local meas_f="$2"
      shift 2
      local loadavg=""
      local allow_loosen=""
      while [ "$#" -gt 0 ]; do
        case "$1" in
          --loadavg)
            [ "$#" -ge 2 ] || usage
            loadavg="$2"
            shift 2
            ;;
          --allow-loosen)
            [ "$#" -ge 2 ] || usage
            [ -n "$2" ] || { printf 'verify-release-caps-ratchet: --allow-loosen requires a non-empty ruling ref\n' >&2; return 1; }
            allow_loosen="$2"
            shift 2
            ;;
          *)
            usage
            ;;
        esac
      done
      run_ratchet "$old_f" "$meas_f" "$loadavg" "$allow_loosen"
      ;;
    *)
      usage
      ;;
  esac
}

main "$@"
