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

# Require POSIX trailing LF on every validated text file.
check_trailing_newline() {
  local display_name="$1"
  local safe_path="$2"
  local nl_count=""
  nl_count="$(tail -c 1 -- "$safe_path" | wc -l)"
  nl_count="${nl_count//[[:space:]]/}"
  if [ "$nl_count" != "1" ]; then
    printf 'verify-aprender-leaves-audit: %s: missing trailing newline\n' "$display_name" >&2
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
  check_trailing_newline "$raw_file" "$safe_file" || return 1

  # shellcheck disable=SC2016
  FNAME="$raw_file" "$RESOLVED_AWK_BIN" '
  function fail(msg) {
    printf("verify-aprender-leaves-audit: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  function is_nonneg_int(s) {
    # Bound to <= 8 digits (<= 99,999,999) so 5-crate sums (< 5e8) stay well inside
    # 32-bit signed integers and exact IEEE 754 doubles across awk, gawk, and mawk.
    return (s ~ /^(0|[1-9][0-9]*)$/ && length(s) <= 8)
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
      fail("total_fns must be a bounded non-negative integer: " total_s)
    }
    if (!is_nonneg_int(expr_s)) {
      fail("expressible_now must be a bounded non-negative integer: " expr_s)
    }
    if (!is_nonneg_int(mut_s)) {
      fail("blocked_mut_slice must be a bounded non-negative integer: " mut_s)
    }
    if (!is_nonneg_int(gen_s)) {
      fail("blocked_generics must be a bounded non-negative integer: " gen_s)
    }
    if (!is_nonneg_int(other_s)) {
      fail("blocked_other must be a bounded non-negative integer: " other_s)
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
    if (status == "shipped_pilot" && expr <= 0) {
      fail("shipped_pilot requires expressible_now > 0 for crate: " crate)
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
  local raw_guide="$1"
  local raw_tsv="$2"
  set_awk_path "$raw_guide"
  local safe_guide="$AWK_PATH"
  set_awk_path "$raw_tsv"
  local safe_tsv="$AWK_PATH"

  check_regular_file_no_symlink "audit guide" "$safe_guide" || return 1
  check_no_nul_bytes "$raw_guide" "$safe_guide" || return 1
  check_trailing_newline "$raw_guide" "$safe_guide" || return 1

  # shellcheck disable=SC2016
  FNAME="$raw_guide" "$RESOLVED_AWK_BIN" '
  function fail(msg) {
    printf("verify-aprender-leaves-audit: %s:%d: %s\n", fname, FNR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  function trim(s) {
    sub(/^[[:space:]]+/, "", s)
    sub(/[[:space:]]+$/, "", s)
    return s
  }
  function unwrap_ticks(s) {
    s = trim(s)
    if (length(s) >= 2 && substr(s, 1, 1) == "`" && substr(s, length(s), 1) == "`") {
      return substr(s, 2, length(s) - 2)
    }
    return s
  }
  function unwrap_bold(s) {
    s = trim(s)
    if (length(s) >= 4 && substr(s, 1, 2) == "**" && substr(s, length(s) - 1, 2) == "**") {
      return substr(s, 3, length(s) - 4)
    }
    return s
  }
  function is_sep_cell(s) {
    s = trim(s)
    return (s ~ /^:?---+:$|^:?---+$/)
  }
  function count_fence_prefix(s, ch,    k) {
    k = 0
    while (k < length(s) && substr(s, k + 1, 1) == ch) {
      k++
    }
    return k
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    aborted = 0
    guide_lines = 0
    in_fence = 0
    fence_char = ""
    fence_len = 0
    in_policy_quote = 0
    policy_text = ""
    has_disclaimer = 0
    inv_state = 0
    seen_inv_table = 0
    seen_total_row = 0
    sum_tot = 0; sum_expr = 0; sum_mut = 0; sum_gen = 0; sum_other = 0
    expected_md_hdr = "crate\ttotal_fns\texpressible_now\tblocked_mut_slice\tblocked_generics\tblocked_other\tpilot_status"
    req[1] = "aprender-fft"
    req[2] = "aprender-rand"
    req[3] = "aprender-solve"
    req[4] = "aprender-sparse"
    req[5] = "aprender-tensor"
  }
  NR == FNR {
    if (FNR == 1) next
    split($0, t, "\t")
    c = t[1]
    tsv_row[c] = t[2] "\t" t[3] "\t" t[4] "\t" t[5] "\t" t[6] "\t" t[7]
    sum_tot += t[2] + 0
    sum_expr += t[3] + 0
    sum_mut += t[4] + 0
    sum_gen += t[5] + 0
    sum_other += t[6] + 0
    next
  }
  {
    guide_lines++
    if ($0 ~ /\r/) {
      fail("carriage return (CR/CRLF) is forbidden")
    }
    if ($0 ~ /[\001-\010\013-\037\177]/) {
      fail("forbidden control character")
    }
    raw_line = $0

    # Track CommonMark fenced code blocks (0-3 leading spaces, exact char & length >= opening).
    # Use count_fence_prefix instead of /^ ? ? ?/ so mawk strips up to 3 spaces identically to gawk.
    lead_sp = count_fence_prefix(raw_line, " ")
    if (lead_sp <= 3) {
      fline = substr(raw_line, lead_sp + 1)
    } else {
      fline = raw_line
    }
    if (!in_fence) {
      bt_run = count_fence_prefix(fline, "`")
      tl_run = count_fence_prefix(fline, "~")
      if (bt_run >= 3) {
        bt_rest = substr(fline, bt_run + 1)
        # CommonMark 4.5: backtick fence info string must not contain backticks.
        if (index(bt_rest, "`") == 0) {
          in_fence = 1
          fence_char = "`"
          fence_len = bt_run
          in_policy_quote = 0
          if (inv_state == 1) fail("inventory Markdown table missing separator row")
          if (inv_state == 2) inv_state = 3
          next
        }
      } else if (tl_run >= 3) {
        in_fence = 1
        fence_char = "~"
        fence_len = tl_run
        in_policy_quote = 0
        if (inv_state == 1) fail("inventory Markdown table missing separator row")
        if (inv_state == 2) inv_state = 3
        next
      }
    } else {
      close_run = count_fence_prefix(fline, fence_char)
      if (close_run >= fence_len && substr(fline, close_run + 1) ~ /^[ \t]*$/) {
        in_fence = 0
        fence_char = ""
        fence_len = 0
      }
      next
    }

    if (index(raw_line, "<!--") > 0) {
      fail("HTML comments are forbidden in audit guide")
    }

    for (i = 1; i <= 5; i++) {
      if (index(raw_line, req[i]) > 0) {
        seen[req[i]] = 1
      }
    }

    # Verify the explicit policy blockquote itself (never mutating $0).
    if (raw_line ~ /^>[[:space:]]*\*\*No-unprofiled-speed-promise policy:\*\*/) {
      in_policy_quote = 1
      policy_text = raw_line
    } else if (in_policy_quote) {
      if (raw_line ~ /^>/) {
        qline = raw_line
        sub(/^>[[:space:]]*/, "", qline)
        policy_text = policy_text " " qline
      } else {
        in_policy_quote = 0
      }
    }
    if (in_policy_quote) {
      low_pol = tolower(policy_text)
      gsub(/\*\*/, "", low_pol)
      if (index(low_pol, "no unprofiled speed promise is made for any crate") > 0) {
        has_disclaimer = 1
      }
    }

    # Strict Markdown inventory table parsing (no leading/trailing whitespace, exact header & rows).
    if (raw_line ~ /^[[:space:]]*\|/) {
      if (raw_line ~ /^[[:space:]]+\|/) {
        fail("leading whitespace is forbidden on Markdown table row")
      }
      if (raw_line ~ /[[:space:]]+$/) {
        fail("trailing whitespace is forbidden on Markdown table row")
      }
      if (raw_line !~ /^\|.*\|$/) {
        fail("malformed Markdown table row (must end with |)")
      }
      line = raw_line
      sub(/^\|/, "", line)
      sub(/\|$/, "", line)
      n = split(line, cols, "|")
      if (n == 7) {
        hdr_sig = unwrap_ticks(cols[1]) "\t" unwrap_ticks(cols[2]) "\t" unwrap_ticks(cols[3]) "\t" unwrap_ticks(cols[4]) "\t" unwrap_ticks(cols[5]) "\t" unwrap_ticks(cols[6]) "\t" unwrap_ticks(cols[7])
        if (hdr_sig == expected_md_hdr) {
          if (seen_inv_table) {
            fail("duplicate 7-column inventory Markdown table")
          }
          seen_inv_table = 1
          inv_state = 1
          next
        }
        if (inv_state == 1) {
          for (j = 1; j <= 7; j++) {
            if (!is_sep_cell(cols[j])) {
              fail("invalid Markdown separator row in inventory table")
            }
          }
          inv_state = 2
          next
        }
        if (inv_state == 2) {
          if (seen_total_row) {
            fail("unexpected row after Total row in Markdown inventory table")
          }
          c1_raw = trim(cols[1])
          if (c1_raw ~ /^`.*`$/) {
            c1 = unwrap_ticks(c1_raw)
            if (!(c1 in tsv_row)) {
              fail("unexpected crate row in Markdown inventory table: " c1)
            }
            if (c1 in table_seen) {
              fail("duplicate Markdown inventory table row for crate: " c1)
            }
            c7_raw = trim(cols[7])
            if (c7_raw !~ /^`.*`$/) {
              fail("pilot_status cell must be wrapped in balanced backticks for " c1)
            }
            got = trim(cols[2]) "\t" trim(cols[3]) "\t" trim(cols[4]) "\t" trim(cols[5]) "\t" trim(cols[6]) "\t" unwrap_ticks(c7_raw)
            if (got != tsv_row[c1]) {
              fail("Markdown table row does not match TSV for " c1 ": got [" got "] expected [" tsv_row[c1] "]")
            }
            table_seen[c1] = 1
            next
          }
          if (c1_raw == "**Total**") {
            for (i = 1; i <= 5; i++) {
              if (!(req[i] in table_seen)) {
                fail("Markdown inventory Total row must appear after all 5 crate rows (missing " req[i] ")")
              }
            }
            for (j = 2; j <= 6; j++) {
              cell_j = trim(cols[j])
              if (cell_j !~ /^\*\*.*\*\*$/) {
                fail("Markdown inventory Total count cell must be wrapped in balanced **...**")
              }
            }
            c7_tot = trim(cols[7])
            if (c7_tot != "—" && c7_tot != "-") {
              fail("Markdown inventory Total row column 7 must be em-dash or hyphen, got: " c7_tot)
            }
            want_tot = sprintf("%.0f\t%.0f\t%.0f\t%.0f\t%.0f", sum_tot, sum_expr, sum_mut, sum_gen, sum_other)
            got_tot = unwrap_bold(cols[2]) "\t" unwrap_bold(cols[3]) "\t" unwrap_bold(cols[4]) "\t" unwrap_bold(cols[5]) "\t" unwrap_bold(cols[6])
            if (got_tot != want_tot) {
              fail("Markdown table Total row does not match TSV totals: got [" got_tot "] expected [" want_tot "]")
            }
            seen_total_row = 1
            next
          }
          fail("unexpected row in Markdown inventory table: " c1_raw)
        }
        # Outside the canonical inventory table, reject any stray 7-column row referencing an audited crate.
        for (i = 1; i <= 5; i++) {
          if (index(cols[1], req[i]) > 0) {
            fail("unexpected 7-column crate row outside canonical inventory table: " req[i])
          }
        }
      } else if (inv_state == 1 || inv_state == 2) {
        fail("expected 7 columns in Markdown inventory table row")
      }
    } else {
      if (inv_state == 1) {
        fail("inventory Markdown table missing separator row")
      }
      if (inv_state == 2) {
        inv_state = 3
      }
    }
  }
  END {
    if (aborted) exit 1
    if (guide_lines == 0) {
      printf("verify-aprender-leaves-audit: %s: empty guide file\n", fname) > "/dev/stderr"
      exit 1
    }
    if (in_fence) {
      printf("verify-aprender-leaves-audit: %s: unclosed fenced code block\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!seen_inv_table) {
      printf("verify-aprender-leaves-audit: %s: guide is missing canonical 7-column inventory Markdown table header\n", fname) > "/dev/stderr"
      exit 1
    }
    for (i = 1; i <= 5; i++) {
      if (!(req[i] in seen)) {
        printf("verify-aprender-leaves-audit: %s: guide does not mention required crate: %s\n", fname, req[i]) > "/dev/stderr"
        exit 1
      }
      if (!(req[i] in table_seen)) {
        printf("verify-aprender-leaves-audit: %s: guide Markdown table missing row for crate: %s\n", fname, req[i]) > "/dev/stderr"
        exit 1
      }
    }
    if (!seen_total_row) {
      printf("verify-aprender-leaves-audit: %s: guide Markdown table missing Total row\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_disclaimer) {
      printf("verify-aprender-leaves-audit: %s: guide is missing explicit no-unprofiled-speed-promise policy blockquote\n", fname) > "/dev/stderr"
      exit 1
    }
  }
  ' "$safe_tsv" "$safe_guide"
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
  check_guide_file "$guide_path" "$tsv_path" || return 1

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
aprender-tensor	36	0	1	0	35	audited_profile_first
EOF
  cat > "$root/docs/guides/aprender-leaves-replace-audit.md" <<'EOF'
# Fixture Audit Guide

> **No-unprofiled-speed-promise policy:** **No unprofiled speed promise is
> made for any crate or function listed below.**

| `crate` | `total_fns` | `expressible_now` | `blocked_mut_slice` | `blocked_generics` | `blocked_other` | `pilot_status` |
|---|---:|---:|---:|---:|---:|---|
| `aprender-fft` | 55 | 3 | 28 | 0 | 24 | `shipped_pilot` |
| `aprender-rand` | 29 | 0 | 10 | 0 | 19 | `audited_profile_first` |
| `aprender-solve` | 55 | 6 | 17 | 0 | 32 | `audited_profile_first` |
| `aprender-sparse` | 97 | 1 | 21 | 41 | 34 | `audited_profile_first` |
| `aprender-tensor` | 36 | 0 | 1 | 0 | 35 | `audited_profile_first` |
| **Total** | **272** | **10** | **77** | **41** | **144** | — |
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
  TMPDIR_WORK="$(cd -- "$TMPDIR_WORK" && pwd -P)"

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

    # 13. Huge integer exceeding IEEE 754 double exact range (2^53+1)
    local f_huge="$base/huge-int"
    write_valid_fixture "$f_huge"
    "$RESOLVED_AWK_BIN" 'BEGIN { FS=OFS="\t" } $1=="aprender-fft" { $2="9007199254740993"; $3="9007199254740992"; $4="0"; $5="0"; $6="0" } { print }' \
      "$f_ok/bench/caps/aprender-leaves-audit.tsv" > "$f_huge/bench/caps/aprender-leaves-audit.tsv"
    assert_fail "[$a] IEEE 754 double overflow integer" check_repo "$f_huge"

    # 14. total_fns == 0
    local f_zero_tot="$base/zero-tot"
    write_valid_fixture "$f_zero_tot"
    "$RESOLVED_AWK_BIN" 'BEGIN { FS=OFS="\t" } $1=="aprender-tensor" { $2="0"; $3="0"; $4="0"; $5="0"; $6="0" } { print }' \
      "$f_ok/bench/caps/aprender-leaves-audit.tsv" > "$f_zero_tot/bench/caps/aprender-leaves-audit.tsv"
    assert_fail "[$a] total_fns == 0" check_repo "$f_zero_tot"

    # 15. Invalid pilot_status
    local f_bad_status="$base/bad-status"
    write_valid_fixture "$f_bad_status"
    "$RESOLVED_AWK_BIN" 'BEGIN { FS=OFS="\t" } $1=="aprender-rand" { $7="fast_promised" } { print }' \
      "$f_ok/bench/caps/aprender-leaves-audit.tsv" > "$f_bad_status/bench/caps/aprender-leaves-audit.tsv"
    assert_fail "[$a] invalid pilot_status" check_repo "$f_bad_status"

    # 16. shipped_pilot with expressible_now == 0 rejected
    local f_pilot_zero="$base/pilot-zero"
    write_valid_fixture "$f_pilot_zero"
    "$RESOLVED_AWK_BIN" 'BEGIN { FS=OFS="\t" } $1=="aprender-rand" { $7="shipped_pilot" } { print }' \
      "$f_ok/bench/caps/aprender-leaves-audit.tsv" > "$f_pilot_zero/bench/caps/aprender-leaves-audit.tsv"
    assert_fail "[$a] shipped_pilot with expressible_now == 0" check_repo "$f_pilot_zero"

    # 17. CRLF in TSV
    local f_crlf_tsv="$base/crlf-tsv"
    write_valid_fixture "$f_crlf_tsv"
    "$RESOLVED_AWK_BIN" '{ printf "%s\r\n", $0 }' \
      "$f_ok/bench/caps/aprender-leaves-audit.tsv" > "$f_crlf_tsv/bench/caps/aprender-leaves-audit.tsv"
    assert_fail "[$a] CRLF in TSV" check_repo "$f_crlf_tsv"

    # 18. Control character in TSV
    local f_ctrl_tsv="$base/ctrl-tsv"
    write_valid_fixture "$f_ctrl_tsv"
    "$RESOLVED_AWK_BIN" 'NR==2 { printf "%s\007\n", $0; next } { print }' \
      "$f_ok/bench/caps/aprender-leaves-audit.tsv" > "$f_ctrl_tsv/bench/caps/aprender-leaves-audit.tsv"
    assert_fail "[$a] control char in TSV" check_repo "$f_ctrl_tsv"

    # 19. NUL byte in TSV
    local f_nul_tsv="$base/nul-tsv"
    write_valid_fixture "$f_nul_tsv"
    cp -- "$f_ok/bench/caps/aprender-leaves-audit.tsv" "$f_nul_tsv/bench/caps/aprender-leaves-audit.tsv"
    printf '\000' >> "$f_nul_tsv/bench/caps/aprender-leaves-audit.tsv"
    assert_fail "[$a] NUL byte in TSV" check_repo "$f_nul_tsv"

    # 20. Missing trailing newline in TSV
    local f_nonl_tsv="$base/nonl-tsv"
    write_valid_fixture "$f_nonl_tsv"
    "$RESOLVED_AWK_BIN" 'NR > 1 { printf "\n" } { printf "%s", $0 }' \
      "$f_ok/bench/caps/aprender-leaves-audit.tsv" > "$f_nonl_tsv/bench/caps/aprender-leaves-audit.tsv"
    assert_fail "[$a] missing trailing newline in TSV" check_repo "$f_nonl_tsv"

    # 21. Missing guide
    local f_miss_guide="$base/miss-guide"
    write_valid_fixture "$f_miss_guide"
    rm -f -- "$f_miss_guide/docs/guides/aprender-leaves-replace-audit.md"
    assert_fail "[$a] missing guide" check_repo "$f_miss_guide"

    # 22. Empty guide
    local f_empty_guide="$base/empty-guide"
    write_valid_fixture "$f_empty_guide"
    : > "$f_empty_guide/docs/guides/aprender-leaves-replace-audit.md"
    assert_fail "[$a] empty guide" check_repo "$f_empty_guide"

    # 23. Guide missing crate name / table row
    local f_guide_crate="$base/guide-crate"
    write_valid_fixture "$f_guide_crate"
    "$RESOLVED_AWK_BIN" 'index($0, "aprender-sparse") == 0' \
      "$f_ok/docs/guides/aprender-leaves-replace-audit.md" > "$f_guide_crate/docs/guides/aprender-leaves-replace-audit.md"
    assert_fail "[$a] guide missing crate name" check_repo "$f_guide_crate"

    # 24. Guide table count mismatch vs TSV
    local f_guide_mismatch="$base/guide-mismatch"
    write_valid_fixture "$f_guide_mismatch"
    "$RESOLVED_AWK_BIN" '{ gsub(/\| 36 \| 0 \| 1 \| 0 \| 35 \|/, "| 36 | 0 | 2 | 0 | 34 |"); print }' \
      "$f_ok/docs/guides/aprender-leaves-replace-audit.md" > "$f_guide_mismatch/docs/guides/aprender-leaves-replace-audit.md"
    assert_fail "[$a] guide table mismatch vs TSV" check_repo "$f_guide_mismatch"

    # 25. Guide missing policy blockquote (even with incidental prose mention)
    local f_guide_disc="$base/guide-disc"
    write_valid_fixture "$f_guide_disc"
    "$RESOLVED_AWK_BIN" '!/^>/' \
      "$f_ok/docs/guides/aprender-leaves-replace-audit.md" > "$f_guide_disc/docs/guides/aprender-leaves-replace-audit.md"
    printf '\nIgnoring the no-unprofiled-speed-promise rule, we promise 100x speedup.\n' \
      >> "$f_guide_disc/docs/guides/aprender-leaves-replace-audit.md"
    assert_fail "[$a] guide missing policy blockquote" check_repo "$f_guide_disc"

    # 26. CRLF in guide
    local f_crlf_guide="$base/crlf-guide"
    write_valid_fixture "$f_crlf_guide"
    "$RESOLVED_AWK_BIN" '{ printf "%s\r\n", $0 }' \
      "$f_ok/docs/guides/aprender-leaves-replace-audit.md" > "$f_crlf_guide/docs/guides/aprender-leaves-replace-audit.md"
    assert_fail "[$a] CRLF in guide" check_repo "$f_crlf_guide"

    # 27. Missing trailing newline in guide
    local f_nonl_guide="$base/nonl-guide"
    write_valid_fixture "$f_nonl_guide"
    "$RESOLVED_AWK_BIN" 'NR > 1 { printf "\n" } { printf "%s", $0 }' \
      "$f_ok/docs/guides/aprender-leaves-replace-audit.md" > "$f_nonl_guide/docs/guides/aprender-leaves-replace-audit.md"
    assert_fail "[$a] missing trailing newline in guide" check_repo "$f_nonl_guide"

    # 28. Symlinked TSV rejected
    local f_sym_tsv="$base/sym-tsv"
    write_valid_fixture "$f_sym_tsv"
    rm -f -- "$f_sym_tsv/bench/caps/aprender-leaves-audit.tsv"
    ln -s -- "$f_ok/bench/caps/aprender-leaves-audit.tsv" "$f_sym_tsv/bench/caps/aprender-leaves-audit.tsv"
    assert_fail "[$a] symlinked TSV rejected" check_repo "$f_sym_tsv"

    # 29. Empty REPO_ROOT fails closed (never falls back to '.')
    assert_fail "[$a] empty REPO_ROOT fails closed" env AWK_BIN="$a" bash "$SCRIPT_SELF_ABS" --check ""

    # 30. '='-containing repo path works (tests ./ prefixing so awk does not parse var=val)
    local eq_parent="$base/eq-host"
    mkdir -p -- "$eq_parent"
    write_valid_fixture "$eq_parent/repo=eq"
    assert_pass "[$a] equals-in-path relative check" bash -c 'cd -- "$1" && AWK_BIN="$2" bash "$3" --check "repo=eq"' _ "$eq_parent" "$a" "$SCRIPT_SELF_ABS"

    # 31. Swapped Markdown inventory table header rejected
    local f_swap_hdr="$base/swap-hdr"
    write_valid_fixture "$f_swap_hdr"
    "$RESOLVED_AWK_BIN" '{ gsub(/\| `total_fns` \| `expressible_now` \|/, "| `expressible_now` | `total_fns` |"); print }' \
      "$f_ok/docs/guides/aprender-leaves-replace-audit.md" > "$f_swap_hdr/docs/guides/aprender-leaves-replace-audit.md"
    assert_fail "[$a] swapped Markdown table header rejected" check_repo "$f_swap_hdr"

    # 32. Bogus extra row in inventory table rejected
    local f_bogus_row="$base/bogus-row"
    write_valid_fixture "$f_bogus_row"
    "$RESOLVED_AWK_BIN" '/\*\*Total\*\*/ { print "| `aprender-fake` | 999 | 999 | 0 | 0 | 0 | `shipped_pilot` |" } { print }' \
      "$f_ok/docs/guides/aprender-leaves-replace-audit.md" > "$f_bogus_row/docs/guides/aprender-leaves-replace-audit.md"
    assert_fail "[$a] bogus extra row in inventory table rejected" check_repo "$f_bogus_row"

    # 33. Tampered Total column 7 rejected
    local f_tot_c7="$base/tot-c7"
    write_valid_fixture "$f_tot_c7"
    "$RESOLVED_AWK_BIN" '{ gsub(/\| \*\*144\*\* \| — \|/, "| **144** | 100x_promised |"); print }' \
      "$f_ok/docs/guides/aprender-leaves-replace-audit.md" > "$f_tot_c7/docs/guides/aprender-leaves-replace-audit.md"
    assert_fail "[$a] tampered Total col 7 rejected" check_repo "$f_tot_c7"

    # 34. Trailing space on Markdown table row rejected
    local f_trail_sp="$base/trail-sp"
    write_valid_fixture "$f_trail_sp"
    cp -- "$f_ok/docs/guides/aprender-leaves-replace-audit.md" "$f_trail_sp/docs/guides/aprender-leaves-replace-audit.md"
    printf '| `aprender-fft` | 999 | 999 | 0 | 0 | 0 | `shipped_pilot` | \n' \
      >> "$f_trail_sp/docs/guides/aprender-leaves-replace-audit.md"
    assert_fail "[$a] trailing space tampered table row rejected" check_repo "$f_trail_sp"

    # 35. Unbalanced Markdown delimiter rejected
    local f_unbal="$base/unbal"
    write_valid_fixture "$f_unbal"
    "$RESOLVED_AWK_BIN" '{ gsub(/`aprender-fft`/, "`aprender-fft"); print }' \
      "$f_ok/docs/guides/aprender-leaves-replace-audit.md" > "$f_unbal/docs/guides/aprender-leaves-replace-audit.md"
    assert_fail "[$a] unbalanced backtick delimiter rejected" check_repo "$f_unbal"

    # 36. Policy blockquote inside fenced code block rejected
    local f_fence_disc="$base/fence-disc"
    write_valid_fixture "$f_fence_disc"
    (
      printf '# Fixture Audit Guide\n\n```markdown\n'
      printf '> **No-unprofiled-speed-promise policy:** **No unprofiled speed promise is\n'
      printf '> made for any crate or function listed below.**\n'
      printf '```\n\n'
      "$RESOLVED_AWK_BIN" '/^\|/' "$f_ok/docs/guides/aprender-leaves-replace-audit.md"
    ) > "$f_fence_disc/docs/guides/aprender-leaves-replace-audit.md"
    assert_fail "[$a] fenced policy blockquote rejected" check_repo "$f_fence_disc"

    # 37. Table inside policy blockquote rejected (no $0 mutation leak)
    local f_quote_tbl="$base/quote-tbl"
    write_valid_fixture "$f_quote_tbl"
    (
      printf '# Fixture Audit Guide\n\n'
      printf '> **No-unprofiled-speed-promise policy:** **No unprofiled speed promise is\n'
      printf '> made for any crate or function listed below.**\n'
      "$RESOLVED_AWK_BIN" '/^\|/ { print "> " $0 }' "$f_ok/docs/guides/aprender-leaves-replace-audit.md"
    ) > "$f_quote_tbl/docs/guides/aprender-leaves-replace-audit.md"
    assert_fail "[$a] table inside policy blockquote rejected" check_repo "$f_quote_tbl"

    # 38. 4-backtick outer fence with nested 3-backtick line cannot hide policy/table
    local f_fence4="$base/fence4"
    write_valid_fixture "$f_fence4"
    (
      printf '# Fixture Audit Guide\n\n\140\140\140\140markdown\n\140\140\140\n'
      printf '> **No-unprofiled-speed-promise policy:** **No unprofiled speed promise is\n'
      printf '> made for any crate or function listed below.**\n\n'
      "$RESOLVED_AWK_BIN" '/^\|/' "$f_ok/docs/guides/aprender-leaves-replace-audit.md"
      printf '\140\140\140\140\n'
    ) > "$f_fence4/docs/guides/aprender-leaves-replace-audit.md"
    assert_fail "[$a] 4-backtick fence bypass rejected" check_repo "$f_fence4"

    # 39. Inline triple-backtick span cannot swallow subsequent tampered table
    local f_inline_bt="$base/inline-bt"
    write_valid_fixture "$f_inline_bt"
    cp -- "$f_ok/docs/guides/aprender-leaves-replace-audit.md" "$f_inline_bt/docs/guides/aprender-leaves-replace-audit.md"
    printf '\n\140\140\140inline\140\140\140\n| \140aprender-fft\140 | 999 | 999 | 0 | 0 | 0 | \140shipped_pilot\140 |\n' \
      >> "$f_inline_bt/docs/guides/aprender-leaves-replace-audit.md"
    assert_fail "[$a] inline triple-backtick span bypass rejected" check_repo "$f_inline_bt"

    # 40. Leading-space Markdown table row rejected
    local f_lead_sp="$base/lead-sp"
    write_valid_fixture "$f_lead_sp"
    cp -- "$f_ok/docs/guides/aprender-leaves-replace-audit.md" "$f_lead_sp/docs/guides/aprender-leaves-replace-audit.md"
    printf ' | `aprender-fft` | 999 | 999 | 0 | 0 | 0 | `shipped_pilot` |\n' \
      >> "$f_lead_sp/docs/guides/aprender-leaves-replace-audit.md"
    assert_fail "[$a] leading-space table row rejected" check_repo "$f_lead_sp"

    # 41. HTML comment hiding rejected
    local f_html_cmt="$base/html-cmt"
    write_valid_fixture "$f_html_cmt"
    (
      printf '# Fixture Audit Guide\n\n<!--\n'
      "$RESOLVED_AWK_BIN" 'NR > 1' "$f_ok/docs/guides/aprender-leaves-replace-audit.md"
      printf -- '-->\n'
    ) > "$f_html_cmt/docs/guides/aprender-leaves-replace-audit.md"
    assert_fail "[$a] HTML comment hiding rejected" check_repo "$f_html_cmt"

    # 42. Total row before crate rows rejected
    local f_tot_early="$base/tot-early"
    write_valid_fixture "$f_tot_early"
    "$RESOLVED_AWK_BIN" '
      /^\|---/ { print; print "| **Total** | **272** | **10** | **77** | **41** | **144** | — |"; next }
      index($0, "**Total**") > 0 { next }
      { print }
    ' "$f_ok/docs/guides/aprender-leaves-replace-audit.md" > "$f_tot_early/docs/guides/aprender-leaves-replace-audit.md"
    assert_fail "[$a] Total row before crate rows rejected" check_repo "$f_tot_early"

    # 43. 2-space and 3-space indented CommonMark fences cannot hide policy/table (mawk portability)
    local f_indent_hide="$base/indent-hide"
    write_valid_fixture "$f_indent_hide"
    (
      printf '# Fixture Audit Guide\n\n   \140\140\140markdown\n'
      printf '> **No-unprofiled-speed-promise policy:** **No unprofiled speed promise is\n'
      printf '> made for any crate or function listed below.**\n\n'
      "$RESOLVED_AWK_BIN" '/^\|/' "$f_ok/docs/guides/aprender-leaves-replace-audit.md"
      printf '   \140\140\140\n'
    ) > "$f_indent_hide/docs/guides/aprender-leaves-replace-audit.md"
    assert_fail "[$a] 3-space indented fence hiding policy/table rejected" check_repo "$f_indent_hide"

    # 44. Valid 3-space indented fenced code block containing HTML comment is allowed
    local f_indent_ok="$base/indent-ok"
    write_valid_fixture "$f_indent_ok"
    cp -- "$f_ok/docs/guides/aprender-leaves-replace-audit.md" "$f_indent_ok/docs/guides/aprender-leaves-replace-audit.md"
    printf '\n   ~~~sh\n<!-- literal example inside indented fence -->\n   ~~~\n' \
      >> "$f_indent_ok/docs/guides/aprender-leaves-replace-audit.md"
    assert_pass "[$a] valid 3-space indented fence with HTML comment allowed" check_repo "$f_indent_ok"

    # 45. Relative dash-prefixed TMPDIR works on --self-test (actually exercises mktemp -d + cleanup)
    if [ -z "${_AUDIT_NESTED_TMPDIR_TEST:-}" ]; then
      local dash_tmp="$base/-dash-tmp"
      mkdir -p -- "$dash_tmp"
      assert_pass "[$a] relative dash-prefixed TMPDIR on --self-test" \
        bash -c 'cd -- "$1" && _AUDIT_NESTED_TMPDIR_TEST=1 TMPDIR="-dash-tmp" AWK_BIN="$2" bash "$3" --self-test' \
        _ "$base" "$a" "$SCRIPT_SELF_ABS"
    fi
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
      local root="${2-.}"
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
