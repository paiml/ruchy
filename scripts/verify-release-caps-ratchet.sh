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
export LC_ALL=C

SELF_TEST_TMP_DIR=""
EXPECTED_HEADER='# <machine>	<measure>	<limit>; see README.md'

usage() {
  printf 'usage: %s --self-test | --check-limits <limits.tsv> | --ratchet <old.tsv> <measured.tsv> [--loadavg <val>] [--allow-loosen <ref>]\n' "$0" >&2
  return 2
}

check_loadavg() {
  local val="$1"
  if [[ "$val" == *$'\n'* ]] || [[ ! "$val" =~ ^0(\.[0-9]+)?$ ]]; then
    printf 'verify-release-caps-ratchet: invalid or non-quiet --loadavg (must be decimal < 1.0): %q\n' "$val" >&2
    return 1
  fi
}

check_allow_loosen() {
  local ref="$1"
  if [[ "$ref" == *$'\n'* ]] || [[ ! "$ref" =~ ^[A-Za-z0-9][!-~]*$ ]]; then
    printf 'verify-release-caps-ratchet: invalid --allow-loosen ruling reference: %q\n' "$ref" >&2
    return 1
  fi
}

check_limits_tsv() {
  local file="$1"
  local require_header="${2:-1}"

  if [ ! -f "$file" ]; then
    printf 'verify-release-caps-ratchet: missing file: %q\n' "$file" >&2
    return 1
  fi
  if [ ! -s "$file" ]; then
    printf 'verify-release-caps-ratchet: empty file (anti-vacuity): %q\n' "$file" >&2
    return 1
  fi

  local awk_path
  case "$file" in
    /*) awk_path="$file" ;;
    *) awk_path="./$file" ;;
  esac

  REQ_HDR="$require_header" EXP_HDR="$EXPECTED_HEADER" FNAME="$file" awk -F '\t' '
  function fail(msg) {
    printf("verify-release-caps-ratchet: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    bad = 1
    exit 1
  }
  BEGIN {
    req_hdr = ENVIRON["REQ_HDR"] + 0
    exp_hdr = ENVIRON["EXP_HDR"]
    fname = ENVIRON["FNAME"]
    bad = 0
    rows = 0
  }
  {
    if ($0 ~ /[\000-\010\013-\037\177]/) fail("control character not allowed")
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
  ' "$awk_path"
}

run_ratchet() {
  local old_file="$1"
  local meas_file="$2"
  local has_loadavg="$3"
  local loadavg="$4"
  local has_loosen="$5"
  local allow_loosen="$6"

  if [ "$has_loadavg" -eq 1 ]; then
    check_loadavg "$loadavg" || return 1
  fi
  if [ "$has_loosen" -eq 1 ]; then
    check_allow_loosen "$allow_loosen" || return 1
  fi

  check_limits_tsv "$old_file" 1 >/dev/null || return 1
  check_limits_tsv "$meas_file" 0 >/dev/null || return 1

  local old_awk meas_awk
  case "$old_file" in
    /*) old_awk="$old_file" ;;
    *) old_awk="./$old_file" ;;
  esac
  case "$meas_file" in
    /*) meas_awk="$meas_file" ;;
    *) meas_awk="./$meas_file" ;;
  esac

  ALLOW_REF="$allow_loosen" awk -F '\t' '
  function ceil_plus_1pct(m) {
    return m + int((m + 99) / 100)
  }
  BEGIN {
    allow_ref = ENVIRON["ALLOW_REF"]
    n_old = 0
    err = 0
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
  ' "$old_awk" "$meas_awk"
}

expect_fail() {
  local label="$1"
  shift
  SELF_TEST_TOTAL=$((SELF_TEST_TOTAL + 1))
  if "$@" >/dev/null 2>&1; then
    printf 'self-test FAIL (%s): expected failure but succeeded\n' "$label" >&2
    return 1
  fi
  SELF_TEST_PASS=$((SELF_TEST_PASS + 1))
}

expect_pass() {
  local label="$1"
  shift
  SELF_TEST_TOTAL=$((SELF_TEST_TOTAL + 1))
  if ! "$@" >/dev/null 2>&1; then
    printf 'self-test FAIL (%s): expected pass but failed\n' "$label" >&2
    return 1
  fi
  SELF_TEST_PASS=$((SELF_TEST_PASS + 1))
}

run_self_test() {
  SELF_TEST_TMP_DIR="$(mktemp -d)"
  trap 'if [ -n "${SELF_TEST_TMP_DIR:-}" ]; then rm -rf -- "${SELF_TEST_TMP_DIR:?}"; fi' EXIT
  SELF_TEST_PASS=0
  SELF_TEST_TOTAL=0

  local base_old="${SELF_TEST_TMP_DIR}/old.tsv"
  printf '%s\nx86_64\tbinary-bytes\t5000000\nx86_64\tbuild-ruchy\t15000000000\ngithub\tlongest-ci-job-seconds\t240\n' \
    "$EXPECTED_HEADER" >"$base_old"

  local tight_meas="${SELF_TEST_TMP_DIR}/tight.tsv"
  printf 'x86_64\tbinary-bytes\t4800000\nx86_64\tbuild-ruchy\t14500000000\ngithub\tlongest-ci-job-seconds\t200\n' \
    >"$tight_meas"

  local loose_meas="${SELF_TEST_TMP_DIR}/loose.tsv"
  printf 'x86_64\tbinary-bytes\t5100000\nx86_64\tbuild-ruchy\t14500000000\ngithub\tlongest-ci-job-seconds\t200\n' \
    >"$loose_meas"

  # 1-7. limits TSV schema & anti-vacuity checks via main()
  expect_fail "missing-file" main --check-limits "${SELF_TEST_TMP_DIR}/nope.tsv"

  local empty_f="${SELF_TEST_TMP_DIR}/empty.tsv"
  : >"$empty_f"
  expect_fail "empty-file" main --check-limits "$empty_f"

  local hdr_only="${SELF_TEST_TMP_DIR}/hdr-only.tsv"
  printf '%s\n' "$EXPECTED_HEADER" >"$hdr_only"
  expect_fail "header-only" main --check-limits "$hdr_only"

  local bad_num="${SELF_TEST_TMP_DIR}/bad-num.tsv"
  printf '%s\nx86_64\tbinary-bytes\tabc\n' "$EXPECTED_HEADER" >"$bad_num"
  expect_fail "non-numeric-limit" main --check-limits "$bad_num"

  local bad_cols="${SELF_TEST_TMP_DIR}/bad-cols.tsv"
  printf '%s\nx86_64\tbinary-bytes\n' "$EXPECTED_HEADER" >"$bad_cols"
  expect_fail "wrong-columns" main --check-limits "$bad_cols"

  local dup_f="${SELF_TEST_TMP_DIR}/dup.tsv"
  printf '%s\nx86_64\tbinary-bytes\t5000000\nx86_64\tbinary-bytes\t4900000\n' "$EXPECTED_HEADER" >"$dup_f"
  expect_fail "duplicate-key" main --check-limits "$dup_f"

  local no_hdr="${SELF_TEST_TMP_DIR}/no-hdr.tsv"
  printf 'x86_64\tbinary-bytes\t5000000\n' >"$no_hdr"
  expect_fail "missing-header" main --check-limits "$no_hdr"

  # 8. CRLF / control character rejection
  local crlf_f="${SELF_TEST_TMP_DIR}/crlf.tsv"
  printf '%s\r\nx86_64\tbinary-bytes\t5000000\r\n' "$EXPECTED_HEADER" >"$crlf_f"
  expect_fail "crlf-control-char" main --check-limits "$crlf_f"

  # 9-16. CLI --loadavg fail-closed checks via main()
  expect_fail "loadavg-empty" main --ratchet "$base_old" "$tight_meas" --loadavg ""
  expect_fail "loadavg-1.00" main --ratchet "$base_old" "$tight_meas" --loadavg "1.00"
  expect_fail "loadavg-1.50" main --ratchet "$base_old" "$tight_meas" --loadavg "1.50"
  expect_fail "loadavg-negative" main --ratchet "$base_old" "$tight_meas" --loadavg "-0.5"
  expect_fail "loadavg-leading-zero" main --ratchet "$base_old" "$tight_meas" --loadavg "01.0"
  expect_fail "loadavg-non-numeric" main --ratchet "$base_old" "$tight_meas" --loadavg "abc"
  expect_fail "loadavg-multiline" main --ratchet "$base_old" "$tight_meas" --loadavg $'NaN\n0.5'
  expect_fail "loadavg-duplicate" main --ratchet "$base_old" "$tight_meas" --loadavg "0.2" --loadavg "0.3"

  # 17-20. CLI --allow-loosen validation via main()
  expect_fail "loosen-empty" main --ratchet "$base_old" "$loose_meas" --allow-loosen ""
  expect_fail "loosen-multiline" main --ratchet "$base_old" "$loose_meas" --allow-loosen $'ref\nINJECT'
  expect_fail "loosen-leading-dash" main --ratchet "$base_old" "$loose_meas" --allow-loosen "--badflag"
  expect_fail "loosen-duplicate" main --ratchet "$base_old" "$loose_meas" --allow-loosen "r1" --allow-loosen "r2"

  # 21-22. mismatched key sets -> fail
  local missing_key="${SELF_TEST_TMP_DIR}/missing-key.tsv"
  printf 'x86_64\tbinary-bytes\t4800000\ngithub\tlongest-ci-job-seconds\t200\n' >"$missing_key"
  expect_fail "missing-key" main --ratchet "$base_old" "$missing_key" --loadavg "0.25"

  local extra_key="${SELF_TEST_TMP_DIR}/extra-key.tsv"
  printf 'x86_64\tbinary-bytes\t4800000\nx86_64\tbuild-ruchy\t14500000000\ngithub\tlongest-ci-job-seconds\t200\nx86_64\textra-cap\t10\n' >"$extra_key"
  expect_fail "extra-key" main --ratchet "$base_old" "$extra_key" --loadavg "0.25"

  # 23. unapproved loosening -> fail
  expect_fail "unapproved-loosen" main --ratchet "$base_old" "$loose_meas" --loadavg "0.25"

  # 24-25. ceil(m * 1.01) exact boundary arithmetic (m=1->2, 99->100, 100->101, 101->103, 15036227250->15186589523)
  local boundary_old="${SELF_TEST_TMP_DIR}/boundary-old.tsv"
  printf '%s\nx86_64\tm1\t2\nx86_64\tm99\t100\nx86_64\tm100\t101\nx86_64\tm101\t103\nx86_64\tbig\t15186589523\n' \
    "$EXPECTED_HEADER" >"$boundary_old"
  local boundary_meas="${SELF_TEST_TMP_DIR}/boundary-meas.tsv"
  printf 'x86_64\tm1\t1\nx86_64\tm99\t99\nx86_64\tm100\t100\nx86_64\tm101\t101\nx86_64\tbig\t15036227250\n' \
    >"$boundary_meas"
  expect_pass "ceil-boundary-exact-hold" main --ratchet "$boundary_old" "$boundary_meas" --loadavg "0.0"

  local boundary_tight_fail="${SELF_TEST_TMP_DIR}/boundary-old-minus1.tsv"
  printf '%s\nx86_64\tm1\t2\nx86_64\tm99\t100\nx86_64\tm100\t101\nx86_64\tm101\t102\nx86_64\tbig\t15186589523\n' \
    "$EXPECTED_HEADER" >"$boundary_tight_fail"
  expect_fail "ceil-boundary-101-needs-103" main --ratchet "$boundary_tight_fail" "$boundary_meas" --loadavg "0.0"

  # 26-28. relative filenames containing '=' and '-' (awk operand injection hardening)
  local eq_file="${SELF_TEST_TMP_DIR}/var=val.tsv"
  local dash_file="${SELF_TEST_TMP_DIR}/-"
  local bad_eq_file="${SELF_TEST_TMP_DIR}/bad=0"
  cp -- "$base_old" "$eq_file"
  cp -- "$base_old" "$dash_file"
  printf '%s\nx86_64\tbinary-bytes\tNOT_A_NUM\n' "$EXPECTED_HEADER" >"$bad_eq_file"
  run_in_dir_check() {
    local d="$1" f="$2" inp="$3"
    (cd -- "$d" && main --check-limits "$f" <"$inp")
  }
  expect_pass "relative-filename-with-equals" run_in_dir_check "$SELF_TEST_TMP_DIR" "var=val.tsv" "/dev/null"
  expect_pass "relative-filename-dash" run_in_dir_check "$SELF_TEST_TMP_DIR" "-" "/dev/null"
  expect_fail "relative-corrupt-equals-with-valid-stdin" run_in_dir_check "$SELF_TEST_TMP_DIR" "bad=0" "old.tsv"

  # 29-31. approved loosening, clean tightening, valid limits -> pass
  expect_pass "approved-loosen" main --ratchet "$base_old" "$loose_meas" --loadavg "0.25" --allow-loosen "owner-ruling-2026-12-31"
  expect_pass "clean-tighten" main --ratchet "$base_old" "$tight_meas" --loadavg "0.42"
  expect_pass "valid-limits" main --check-limits "$base_old"

  if [ "$SELF_TEST_PASS" -ne "$SELF_TEST_TOTAL" ]; then
    printf 'verify-release-caps-ratchet: --self-test FAIL (%d/%d cases)\n' "$SELF_TEST_PASS" "$SELF_TEST_TOTAL" >&2
    return 1
  fi
  printf 'verify-release-caps-ratchet: --self-test PASS (%d/%d cases)\n' "$SELF_TEST_PASS" "$SELF_TEST_TOTAL"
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
      local has_loadavg=0
      local loadavg=""
      local has_loosen=0
      local allow_loosen=""
      while [ "$#" -gt 0 ]; do
        case "$1" in
          --loadavg)
            [ "$#" -ge 2 ] || usage
            if [ "$has_loadavg" -eq 1 ]; then
              printf 'verify-release-caps-ratchet: duplicate --loadavg flag\n' >&2
              return 1
            fi
            [ -n "$2" ] || { printf 'verify-release-caps-ratchet: --loadavg requires a non-empty value\n' >&2; return 1; }
            has_loadavg=1
            loadavg="$2"
            shift 2
            ;;
          --allow-loosen)
            [ "$#" -ge 2 ] || usage
            if [ "$has_loosen" -eq 1 ]; then
              printf 'verify-release-caps-ratchet: duplicate --allow-loosen flag\n' >&2
              return 1
            fi
            [ -n "$2" ] || { printf 'verify-release-caps-ratchet: --allow-loosen requires a non-empty ruling ref\n' >&2; return 1; }
            has_loosen=1
            allow_loosen="$2"
            shift 2
            ;;
          *)
            usage
            ;;
        esac
      done
      run_ratchet "$old_f" "$meas_f" "$has_loadavg" "$loadavg" "$has_loosen" "$allow_loosen"
      ;;
    *)
      usage
      ;;
  esac
}

main "$@"
