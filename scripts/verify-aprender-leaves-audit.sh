#!/usr/bin/env bash
# Zero-Python fail-closed verifier for bench/caps/aprender-leaves-audit.tsv and
# docs/guides/aprender-leaves-replace-audit.md (paiml/ruchy#678).
#
# Usage:
#   scripts/verify-aprender-leaves-audit.sh --check [REPO_ROOT]
#   scripts/verify-aprender-leaves-audit.sh --self-test
set -euo pipefail
export LC_ALL=C
unset CDPATH

TMPDIR_WORK=""
cleanup() {
  if [ -n "${TMPDIR_WORK:-}" ]; then
    rm -rf -- "${TMPDIR_WORK:?}"
  fi
}
trap 'cleanup' EXIT

AWK_BIN_EXPLICIT=""
if [ "${AWK_BIN+set}" = "set" ]; then
  AWK_BIN_EXPLICIT="1"
else
  AWK_BIN="awk"
fi
AWK_PATH=""
RESOLVED_AWK_BIN=""
SCRIPT_SELF_ABS=""

usage() {
  printf 'usage: %s --check [REPO_ROOT] | --self-test\n' "$0" >&2
  return 2
}

# Prefix relative paths with ./ in-shell (never via $(...) which strips trailing \n)
# so awk never interprets a filename containing '=' as a variable assignment or '-' as stdin.
set_awk_path() {
  local raw="$1"
  case "$raw" in
    /*|./*) AWK_PATH="$raw" ;;
    *) AWK_PATH="./$raw" ;;
  esac
}

validate_path_arg() {
  local label="$1"
  local raw="$2"
  if [ -z "$raw" ]; then
    printf 'verify-aprender-leaves-audit: empty %s argument\n' "$label" >&2
    return 1
  fi
  if [[ "$raw" == *$'\n'* ]] || [[ "$raw" == *$'\r'* ]]; then
    printf 'verify-aprender-leaves-audit: %s argument must not contain CR or LF\n' "$label" >&2
    return 1
  fi
  if [[ ! "$raw" =~ ^[[:print:]]+$ ]]; then
    printf 'verify-aprender-leaves-audit: %s argument contains non-printable characters\n' "$label" >&2
    return 1
  fi
}

validate_awk_bin() {
  local bin="$1"
  if [ -z "$bin" ]; then
    printf 'verify-aprender-leaves-audit: AWK_BIN must not be empty\n' >&2
    return 1
  fi
  if [[ "$bin" == *$'\n'* ]] || [[ "$bin" == *$'\r'* ]]; then
    printf 'verify-aprender-leaves-audit: AWK_BIN must not contain CR or LF\n' >&2
    return 1
  fi
  if [[ ! "$bin" =~ ^[[:print:]]+$ ]]; then
    printf 'verify-aprender-leaves-audit: AWK_BIN contains non-printable characters\n' >&2
    return 1
  fi
  case "$bin" in
    ..|../*|*/..|*/../*)
      printf 'verify-aprender-leaves-audit: AWK_BIN must not contain .. path traversal: %s\n' "$bin" >&2
      return 1
      ;;
    /*) ;;
    */*)
      printf 'verify-aprender-leaves-audit: relative path AWK_BIN is forbidden: %s\n' "$bin" >&2
      return 1
      ;;
  esac
  local resolved=""
  if ! resolved="$(type -P -- "$bin" 2>/dev/null)" || [ -z "$resolved" ]; then
    printf 'verify-aprender-leaves-audit: awk binary not found as external executable: %s\n' "$bin" >&2
    return 1
  fi
  case "$resolved" in
    ..|../*|*/..|*/../*)
      printf 'verify-aprender-leaves-audit: resolved AWK_BIN contains .. traversal: %s\n' "$resolved" >&2
      return 1
      ;;
    /*) ;;
    *)
      printf 'verify-aprender-leaves-audit: resolved AWK_BIN must be an absolute path: %s\n' "$resolved" >&2
      return 1
      ;;
  esac
  if [ ! -f "$resolved" ] || [ ! -x "$resolved" ]; then
    printf 'verify-aprender-leaves-audit: awk binary is not an executable file: %s\n' "$bin" >&2
    return 1
  fi
  local probe=""
  if ! probe="$("$resolved" 'BEGIN { printf "%s", "audit-awk-ok"; exit 0 }' < /dev/null 2>/dev/null)" || [ "$probe" != "audit-awk-ok" ]; then
    printf 'verify-aprender-leaves-audit: AWK_BIN failed awk interpreter probe: %s\n' "$bin" >&2
    return 1
  fi
  if "$resolved" 'BEGIN { exit 1 }' < /dev/null >/dev/null 2>&1; then
    printf 'verify-aprender-leaves-audit: AWK_BIN failed non-zero exit probe: %s\n' "$bin" >&2
    return 1
  fi
  RESOLVED_AWK_BIN="$resolved"
}

# Reject NUL bytes before awk sees the file (mawk truncates lines at NUL).
check_no_nul_bytes() {
  local display_name="$1"
  local safe_path="$2"
  local raw_bytes clean_bytes
  raw_bytes="$(wc -c < "$safe_path")"
  clean_bytes="$(tr -d '\000' < "$safe_path" | wc -c)"
  raw_bytes="${raw_bytes//[[:space:]]/}"
  clean_bytes="${clean_bytes//[[:space:]]/}"
  if [ "$raw_bytes" != "$clean_bytes" ]; then
    printf 'verify-aprender-leaves-audit: %s: contains NUL byte\n' "$display_name" >&2
    return 1
  fi
}

check_regular_dir_no_symlink() {
  local label="$1"
  local path="$2"
  if [ -L "$path" ]; then
    printf 'verify-aprender-leaves-audit: %s must not be a symlink: %s\n' "$label" "$path" >&2
    return 1
  fi
  if [ ! -d "$path" ]; then
    printf 'verify-aprender-leaves-audit: missing %s directory: %s\n' "$label" "$path" >&2
    return 1
  fi
}

check_regular_file_no_symlink() {
  local label="$1"
  local path="$2"
  if [ -L "$path" ]; then
    printf 'verify-aprender-leaves-audit: %s must not be a symlink: %s\n' "$label" "$path" >&2
    return 1
  fi
  if [ ! -f "$path" ] || [ ! -r "$path" ]; then
    printf 'verify-aprender-leaves-audit: missing or unreadable %s: %s\n' "$label" "$path" >&2
    return 1
  fi
  if [ ! -s "$path" ]; then
    printf 'verify-aprender-leaves-audit: %s is empty: %s\n' "$label" "$path" >&2
    return 1
  fi
}

check_tsv_file() {
  local raw_file="$1"
  set_awk_path "$raw_file"
  local safe_file="$AWK_PATH"

  check_regular_file_no_symlink "audit TSV" "$safe_file" || return 1
  check_no_nul_bytes "$raw_file" "$safe_file" || return 1

  # shellcheck disable=SC2016
  FNAME="$raw_file" "$RESOLVED_AWK_BIN" '
  function fail(msg) {
    printf("verify-aprender-leaves-audit: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  function is_nonneg_int(s) {
    return (s ~ /^(0|[1-9][0-9]*)$/)
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    aborted = 0
    rows = 0
    expected_header = "crate\ttotal_fns\texpressible_now\tblocked_mut_slice\tblocked_generics\tblocked_other\tpilot_status"
    req[1] = "aprender-fft"
    req[2] = "aprender-rand"
    req[3] = "aprender-solve"
    req[4] = "aprender-sparse"
    req[5] = "aprender-tensor"
    for (i = 1; i <= 5; i++) {
      required[req[i]] = 1
    }
    FS = "\t"
  }
  {
    if ($0 ~ /\r/) {
      fail("carriage return (CR/CRLF) is forbidden")
    }
    if ($0 ~ /[\001-\010\013-\037\177]/) {
      fail("forbidden control character")
    }
    tab_line = $0
    tab_count = gsub(/\t/, "\t", tab_line)
    if (NR == 1) {
      if ($0 != expected_header || tab_count != 6) {
        fail("invalid TSV header (expected exact 7-column aprender-leaves-audit header)")
      }
      next
    }
    if (tab_count != 6 || NF != 7) {
      fail("expected exactly 7 tab-separated columns")
    }
    crate = $1
    total_s = $2
    expr_s = $3
    mut_s = $4
    gen_s = $5
    other_s = $6
    status = $7

    if (!(crate in required)) {
      fail("unexpected crate name: " crate)
    }
    if (crate in seen) {
      fail("duplicate crate row: " crate)
    }
    seen[crate] = 1

    if (!is_nonneg_int(total_s)) {
      fail("total_fns must be a non-negative integer: " total_s)
    }
    if (!is_nonneg_int(expr_s)) {
      fail("expressible_now must be a non-negative integer: " expr_s)
    }
    if (!is_nonneg_int(mut_s)) {
      fail("blocked_mut_slice must be a non-negative integer: " mut_s)
    }
    if (!is_nonneg_int(gen_s)) {
      fail("blocked_generics must be a non-negative integer: " gen_s)
    }
    if (!is_nonneg_int(other_s)) {
      fail("blocked_other must be a non-negative integer: " other_s)
    }

    total = total_s + 0
    expr = expr_s + 0
    mut_c = mut_s + 0
    gen_c = gen_s + 0
    other_c = other_s + 0

    if (total <= 0) {
      fail("total_fns must be > 0 for crate: " crate)
    }
    if (expr + mut_c + gen_c + other_c != total) {
      fail(sprintf("sum invariant violated for %s: %d + %d + %d + %d != %d", crate, expr, mut_c, gen_c, other_c, total))
    }
    if (status != "shipped_pilot" && status != "audited_profile_first") {
      fail("invalid pilot_status (expected shipped_pilot or audited_profile_first): " status)
    }
    rows++
  }
  END {
    if (aborted) exit 1
    if (NR == 0) {
      printf("verify-aprender-leaves-audit: %s: empty TSV file\n", fname) > "/dev/stderr"
      exit 1
    }
    if (rows == 0) {
      printf("verify-aprender-leaves-audit: %s: TSV has header but zero data rows\n", fname) > "/dev/stderr"
      exit 1
    }
    for (i = 1; i <= 5; i++) {
      if (!(req[i] in seen)) {
        printf("verify-aprender-leaves-audit: %s: missing required crate row: %s\n", fname, req[i]) > "/dev/stderr"
        exit 1
      }
    }
  }
  ' "$safe_file"
}

check_guide_file() {
  local raw_file="$1"
  set_awk_path "$raw_file"
  local safe_file="$AWK_PATH"

  check_regular_file_no_symlink "audit guide" "$safe_file" || return 1
  check_no_nul_bytes "$raw_file" "$safe_file" || return 1

  # shellcheck disable=SC2016
  FNAME="$raw_file" "$RESOLVED_AWK_BIN" '
  function fail(msg) {
    printf("verify-aprender-leaves-audit: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    aborted = 0
    has_disclaimer = 0
    req[1] = "aprender-fft"
    req[2] = "aprender-rand"
    req[3] = "aprender-solve"
    req[4] = "aprender-sparse"
    req[5] = "aprender-tensor"
  }
  {
    if ($0 ~ /\r/) {
      fail("carriage return (CR/CRLF) is forbidden")
    }
    if ($0 ~ /[\001-\010\013-\037\177]/) {
      fail("forbidden control character")
    }
    for (i = 1; i <= 5; i++) {
      if (index($0, req[i]) > 0) {
        seen[req[i]] = 1
      }
    }
    low = tolower($0)
    if (index(low, "no unprofiled speed promise") > 0 || index(low, "no-unprofiled-speed-promise") > 0) {
      has_disclaimer = 1
    }
  }
  END {
    if (aborted) exit 1
    if (NR == 0) {
      printf("verify-aprender-leaves-audit: %s: empty guide file\n", fname) > "/dev/stderr"
      exit 1
    }
    for (i = 1; i <= 5; i++) {
      if (!(req[i] in seen)) {
        printf("verify-aprender-leaves-audit: %s: guide does not mention required crate: %s\n", fname, req[i]) > "/dev/stderr"
        exit 1
      }
    }
    if (!has_disclaimer) {
      printf("verify-aprender-leaves-audit: %s: guide is missing explicit no-unprofiled-speed-promise disclaimer\n", fname) > "/dev/stderr"
      exit 1
    }
  }
  ' "$safe_file"
}

check_repo() {
  local root="$1"
  validate_path_arg "REPO_ROOT" "$root" || return 1
  if [ ! -d "$root" ]; then
    printf 'verify-aprender-leaves-audit: repo root not found: %s\n' "$root" >&2
    return 1
  fi
  local bench_dir="$root/bench"
  local caps_dir="$root/bench/caps"
  local tsv_path="$root/bench/caps/aprender-leaves-audit.tsv"
  local docs_dir="$root/docs"
  local guides_dir="$root/docs/guides"
  local guide_path="$root/docs/guides/aprender-leaves-replace-audit.md"

  check_regular_dir_no_symlink "bench" "$bench_dir" || return 1
  check_regular_dir_no_symlink "bench/caps" "$caps_dir" || return 1
  check_regular_dir_no_symlink "docs" "$docs_dir" || return 1
  check_regular_dir_no_symlink "docs/guides" "$guides_dir" || return 1

  check_tsv_file "$tsv_path" || return 1
  check_guide_file "$guide_path" || return 1

  printf 'verify-aprender-leaves-audit: OK (%s)\n' "$root"
}

write_valid_fixture() {
  local root="$1"
  mkdir -p -- "$root/bench/caps" "$root/docs/guides"
  cat > "$root/bench/caps/aprender-leaves-audit.tsv" <<'EOF'
crate	total_fns	expressible_now	blocked_mut_slice	blocked_generics	blocked_other	pilot_status
aprender-fft	55	3	28	0	24	shipped_pilot
aprender-rand	29	0	10	0	19	audited_profile_first
aprender-solve	55	6	17	0	32	audited_profile_first
aprender-sparse	97	1	21	41	34	audited_profile_first
aprender-tensor	36	0	2	0	34	audited_profile_first
EOF
  cat > "$root/docs/guides/aprender-leaves-replace-audit.md" <<'EOF'
# Fixture Audit Guide

No unprofiled speed promise is made for any crate.

Crates audited:
- aprender-fft
- aprender-rand
- aprender-solve
- aprender-sparse
- aprender-tensor
EOF
}

resolve_self_abs() {
  local raw="$0"
  local dir base
  dir="$(dirname -- "$raw")"
  base="$(basename -- "$raw")"
  dir="$(cd -- "$dir" && pwd -P)"
  SCRIPT_SELF_ABS="$dir/$base"
}

# shellcheck disable=SC2016
run_self_test() {
  resolve_self_abs
  local pass_count=0
  local fail_count=0

  local awk_list=()
  if [ -n "$AWK_BIN_EXPLICIT" ]; then
    awk_list=("$AWK_BIN")
  else
    local cand=""
    for cand in awk gawk mawk; do
      if type -P -- "$cand" >/dev/null 2>&1; then
        awk_list+=("$cand")
      fi
    done
    if [ "${#awk_list[@]}" -eq 0 ]; then
      printf 'verify-aprender-leaves-audit: no awk binary found for self-test\n' >&2
      return 1
    fi
  fi

  local tmp_base="${TMPDIR:-/tmp}"
  case "$tmp_base" in
    /*|./*) ;;
    *) tmp_base="./$tmp_base" ;;
  esac
  TMPDIR_WORK="$(mktemp -d -- "${tmp_base%/}/verify-aprender-leaves-audit.XXXXXX")"

  assert_pass() {
    local desc="$1"
    shift
    if "$@" >/dev/null 2>&1; then
      pass_count=$((pass_count + 1))
    else
      printf 'SELF-TEST FAIL (expected PASS): %s\n' "$desc" >&2
      fail_count=$((fail_count + 1))
    fi
  }

  assert_fail() {
    local desc="$1"
    shift
    if "$@" >/dev/null 2>&1; then
      printf 'SELF-TEST FAIL (expected FAIL): %s\n' "$desc" >&2
      fail_count=$((fail_count + 1))
    else
      pass_count=$((pass_count + 1))
    fi
  }

  local a=""
  for a in "${awk_list[@]}"; do
    validate_awk_bin "$a"

    local base="$TMPDIR_WORK/case-$a"
    mkdir -p -- "$base"

    # 1. Valid fixture passes
    local f_ok="$base/ok"
    write_valid_fixture "$f_ok"
    assert_pass "[$a] valid fixture" check_repo "$f_ok"

    # 2. Missing TSV
    local f_miss_tsv="$base/miss-tsv"
    write_valid_fixture "$f_miss_tsv"
    rm -f -- "$f_miss_tsv/bench/caps/aprender-leaves-audit.tsv"
    assert_fail "[$a] missing TSV" check_repo "$f_miss_tsv"

    # 3. Empty TSV (anti-vacuity)
    local f_empty_tsv="$base/empty-tsv"
    write_valid_fixture "$f_empty_tsv"
    : > "$f_empty_tsv/bench/caps/aprender-leaves-audit.tsv"
    assert_fail "[$a] empty TSV" check_repo "$f_empty_tsv"

    # 4. Header-only TSV (anti-vacuity)
    local f_hdr_only="$base/hdr-only"
    write_valid_fixture "$f_hdr_only"
    head -n 1 "$f_ok/bench/caps/aprender-leaves-audit.tsv" > "$f_hdr_only/bench/caps/aprender-leaves-audit.tsv"
    assert_fail "[$a] header-only TSV" check_repo "$f_hdr_only"

    # 5. Bad header
    local f_bad_hdr="$base/bad-hdr"
    write_valid_fixture "$f_bad_hdr"
    "$RESOLVED_AWK_BIN" 'NR==1 { print "crate\ttotal\texpressible_now\tblocked_mut_slice\tblocked_generics\tblocked_other\tpilot_status"; next } { print }' \
      "$f_ok/bench/caps/aprender-leaves-audit.tsv" > "$f_bad_hdr/bench/caps/aprender-leaves-audit.tsv"
    assert_fail "[$a] bad header" check_repo "$f_bad_hdr"

    # 6. Missing required crate
    local f_miss_crate="$base/miss-crate"
    write_valid_fixture "$f_miss_crate"
    "$RESOLVED_AWK_BIN" '$1 != "aprender-tensor"' \
      "$f_ok/bench/caps/aprender-leaves-audit.tsv" > "$f_miss_crate/bench/caps/aprender-leaves-audit.tsv"
    assert_fail "[$a] missing required crate" check_repo "$f_miss_crate"

    # 7. Duplicate crate
    local f_dup_crate="$base/dup-crate"
    write_valid_fixture "$f_dup_crate"
    cp -- "$f_ok/bench/caps/aprender-leaves-audit.tsv" "$f_dup_crate/bench/caps/aprender-leaves-audit.tsv"
    printf 'aprender-fft\t55\t3\t28\t0\t24\tshipped_pilot\n' >> "$f_dup_crate/bench/caps/aprender-leaves-audit.tsv"
    assert_fail "[$a] duplicate crate" check_repo "$f_dup_crate"

    # 8. Unexpected crate
    local f_extra_crate="$base/extra-crate"
    write_valid_fixture "$f_extra_crate"
    cp -- "$f_ok/bench/caps/aprender-leaves-audit.tsv" "$f_extra_crate/bench/caps/aprender-leaves-audit.tsv"
    printf 'aprender-unknown\t10\t1\t2\t3\t4\taudited_profile_first\n' >> "$f_extra_crate/bench/caps/aprender-leaves-audit.tsv"
    assert_fail "[$a] unexpected crate" check_repo "$f_extra_crate"

    # 9. Broken sum invariant
    local f_bad_sum="$base/bad-sum"
    write_valid_fixture "$f_bad_sum"
    "$RESOLVED_AWK_BIN" 'BEGIN { FS=OFS="\t" } $1=="aprender-fft" { $3="4" } { print }' \
      "$f_ok/bench/caps/aprender-leaves-audit.tsv" > "$f_bad_sum/bench/caps/aprender-leaves-audit.tsv"
    assert_fail "[$a] broken sum invariant" check_repo "$f_bad_sum"

    # 10. Negative count
    local f_neg="$base/neg"
    write_valid_fixture "$f_neg"
    "$RESOLVED_AWK_BIN" 'BEGIN { FS=OFS="\t" } $1=="aprender-fft" { $3="-1"; $6="28" } { print }' \
      "$f_ok/bench/caps/aprender-leaves-audit.tsv" > "$f_neg/bench/caps/aprender-leaves-audit.tsv"
    assert_fail "[$a] negative count" check_repo "$f_neg"

    # 11. Non-integer count
    local f_nonint="$base/nonint"
    write_valid_fixture "$f_nonint"
    "$RESOLVED_AWK_BIN" 'BEGIN { FS=OFS="\t" } $1=="aprender-fft" { $3="3.0" } { print }' \
      "$f_ok/bench/caps/aprender-leaves-audit.tsv" > "$f_nonint/bench/caps/aprender-leaves-audit.tsv"
    assert_fail "[$a] non-integer count" check_repo "$f_nonint"

    # 12. Leading-zero count
    local f_leadzero="$base/leadzero"
    write_valid_fixture "$f_leadzero"
    "$RESOLVED_AWK_BIN" 'BEGIN { FS=OFS="\t" } $1=="aprender-fft" { $3="03" } { print }' \
      "$f_ok/bench/caps/aprender-leaves-audit.tsv" > "$f_leadzero/bench/caps/aprender-leaves-audit.tsv"
    assert_fail "[$a] leading-zero count" check_repo "$f_leadzero"

    # 13. total_fns == 0
    local f_zero_tot="$base/zero-tot"
    write_valid_fixture "$f_zero_tot"
    "$RESOLVED_AWK_BIN" 'BEGIN { FS=OFS="\t" } $1=="aprender-tensor" { $2="0"; $3="0"; $4="0"; $5="0"; $6="0" } { print }' \
      "$f_ok/bench/caps/aprender-leaves-audit.tsv" > "$f_zero_tot/bench/caps/aprender-leaves-audit.tsv"
    assert_fail "[$a] total_fns == 0" check_repo "$f_zero_tot"

    # 14. Invalid pilot_status
    local f_bad_status="$base/bad-status"
    write_valid_fixture "$f_bad_status"
    "$RESOLVED_AWK_BIN" 'BEGIN { FS=OFS="\t" } $1=="aprender-rand" { $7="fast_promised" } { print }' \
      "$f_ok/bench/caps/aprender-leaves-audit.tsv" > "$f_bad_status/bench/caps/aprender-leaves-audit.tsv"
    assert_fail "[$a] invalid pilot_status" check_repo "$f_bad_status"

    # 15. CRLF in TSV
    local f_crlf_tsv="$base/crlf-tsv"
    write_valid_fixture "$f_crlf_tsv"
    "$RESOLVED_AWK_BIN" '{ printf "%s\r\n", $0 }' \
      "$f_ok/bench/caps/aprender-leaves-audit.tsv" > "$f_crlf_tsv/bench/caps/aprender-leaves-audit.tsv"
    assert_fail "[$a] CRLF in TSV" check_repo "$f_crlf_tsv"

    # 16. Control character in TSV
    local f_ctrl_tsv="$base/ctrl-tsv"
    write_valid_fixture "$f_ctrl_tsv"
    "$RESOLVED_AWK_BIN" 'NR==2 { printf "%s\007\n", $0; next } { print }' \
      "$f_ok/bench/caps/aprender-leaves-audit.tsv" > "$f_ctrl_tsv/bench/caps/aprender-leaves-audit.tsv"
    assert_fail "[$a] control char in TSV" check_repo "$f_ctrl_tsv"

    # 17. NUL byte in TSV
    local f_nul_tsv="$base/nul-tsv"
    write_valid_fixture "$f_nul_tsv"
    cp -- "$f_ok/bench/caps/aprender-leaves-audit.tsv" "$f_nul_tsv/bench/caps/aprender-leaves-audit.tsv"
    printf '\000' >> "$f_nul_tsv/bench/caps/aprender-leaves-audit.tsv"
    assert_fail "[$a] NUL byte in TSV" check_repo "$f_nul_tsv"

    # 18. Missing guide
    local f_miss_guide="$base/miss-guide"
    write_valid_fixture "$f_miss_guide"
    rm -f -- "$f_miss_guide/docs/guides/aprender-leaves-replace-audit.md"
    assert_fail "[$a] missing guide" check_repo "$f_miss_guide"

    # 19. Empty guide
    local f_empty_guide="$base/empty-guide"
    write_valid_fixture "$f_empty_guide"
    : > "$f_empty_guide/docs/guides/aprender-leaves-replace-audit.md"
    assert_fail "[$a] empty guide" check_repo "$f_empty_guide"

    # 20. Guide missing crate name
    local f_guide_crate="$base/guide-crate"
    write_valid_fixture "$f_guide_crate"
    "$RESOLVED_AWK_BIN" 'index($0, "aprender-sparse") == 0' \
      "$f_ok/docs/guides/aprender-leaves-replace-audit.md" > "$f_guide_crate/docs/guides/aprender-leaves-replace-audit.md"
    assert_fail "[$a] guide missing crate name" check_repo "$f_guide_crate"

    # 21. Guide missing no-unprofiled-speed-promise disclaimer
    local f_guide_disc="$base/guide-disc"
    write_valid_fixture "$f_guide_disc"
    "$RESOLVED_AWK_BIN" 'index(tolower($0), "no unprofiled speed promise") == 0' \
      "$f_ok/docs/guides/aprender-leaves-replace-audit.md" > "$f_guide_disc/docs/guides/aprender-leaves-replace-audit.md"
    assert_fail "[$a] guide missing disclaimer" check_repo "$f_guide_disc"

    # 22. CRLF in guide
    local f_crlf_guide="$base/crlf-guide"
    write_valid_fixture "$f_crlf_guide"
    "$RESOLVED_AWK_BIN" '{ printf "%s\r\n", $0 }' \
      "$f_ok/docs/guides/aprender-leaves-replace-audit.md" > "$f_crlf_guide/docs/guides/aprender-leaves-replace-audit.md"
    assert_fail "[$a] CRLF in guide" check_repo "$f_crlf_guide"

    # 23. Symlinked TSV rejected
    local f_sym_tsv="$base/sym-tsv"
    write_valid_fixture "$f_sym_tsv"
    rm -f -- "$f_sym_tsv/bench/caps/aprender-leaves-audit.tsv"
    ln -s -- "$f_ok/bench/caps/aprender-leaves-audit.tsv" "$f_sym_tsv/bench/caps/aprender-leaves-audit.tsv"
    assert_fail "[$a] symlinked TSV rejected" check_repo "$f_sym_tsv"

    # 24. Dash-prefixed TMPDIR works (including relative dash-prefixed TMPDIR on --check)
    local dash_tmp="$base/-dash-tmp"
    mkdir -p -- "$dash_tmp"
    assert_pass "[$a] dash-prefixed TMPDIR" bash -c 'cd -- "$1" && TMPDIR="-dash-tmp" AWK_BIN="$2" bash "$3" --check "$4"' _ "$base" "$a" "$SCRIPT_SELF_ABS" "$f_ok"

    # 25. '='-containing repo path works (tests ./ prefixing so awk does not parse var=val)
    local eq_parent="$base/eq-host"
    mkdir -p -- "$eq_parent"
    write_valid_fixture "$eq_parent/repo=eq"
    assert_pass "[$a] equals-in-path relative check" bash -c 'cd -- "$1" && AWK_BIN="$2" bash "$3" --check "repo=eq"' _ "$eq_parent" "$a" "$SCRIPT_SELF_ABS"
  done

  if [ "$fail_count" -ne 0 ]; then
    printf 'verify-aprender-leaves-audit: self-test FAILED (%d passed, %d failed)\n' "$pass_count" "$fail_count" >&2
    return 1
  fi
  printf 'verify-aprender-leaves-audit: self-test PASSED (%d/%d assertions across %d awk implementation(s))\n' \
    "$pass_count" "$pass_count" "${#awk_list[@]}"
}

main() {
  if [ "$#" -lt 1 ]; then
    usage
  fi
  case "$1" in
    --check)
      if [ "$#" -gt 2 ]; then
        usage
      fi
      validate_awk_bin "$AWK_BIN"
      local root="${2:-.}"
      check_repo "$root"
      ;;
    --self-test)
      if [ "$#" -ne 1 ]; then
        usage
      fi
      run_self_test
      ;;
    *)
      usage
      ;;
  esac
}

main "$@"
