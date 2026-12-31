#!/usr/bin/env bash
# Zero-Python verifier for bench/caps/tdg-hotspots.tsv (paiml/ruchy#625).
#
# Enforces non-regression ceilings on structural complexity metrics for
# tracked Rust source hotspots using deterministic bash + awk.
#
# Usage:
#   scripts/verify-tdg-hotspots.sh --self-test
#   scripts/verify-tdg-hotspots.sh --check [TSV_PATH] [REPO_ROOT]
set -euo pipefail
export LC_ALL=C

TMPDIR_WORK=""
EXPECTED_HEADER=$'file\tmax_total_lines\tmax_code_lines\tmax_fn_count\tmax_fn_lines\tmax_branch_points'
DEFAULT_TSV="bench/caps/tdg-hotspots.tsv"
DEFAULT_ROOT="."

cleanup_tmpdir() {
  if [ -n "${TMPDIR_WORK:-}" ]; then
    rm -rf -- "${TMPDIR_WORK:?}"
    TMPDIR_WORK=""
  fi
}

usage() {
  printf 'usage: %s --self-test | --check [TSV_PATH] [REPO_ROOT]\n' "$0" >&2
  return 2
}

validate_cli_path() {
  local label="$1"
  local val="$2"
  if [ -z "$val" ]; then
    printf 'verify-tdg-hotspots: %s must not be empty\n' "$label" >&2
    return 1
  fi
  case "$val" in
    *[[:cntrl:]]*)
      printf 'verify-tdg-hotspots: %s contains disallowed control character: %q\n' "$label" "$val" >&2
      return 1
      ;;
  esac
}

validate_tsv_schema() {
  local tsv_path="$1"

  if [ ! -f "$tsv_path" ]; then
    printf 'verify-tdg-hotspots: missing table: %q\n' "$tsv_path" >&2
    return 1
  fi
  if [ ! -r "$tsv_path" ]; then
    printf 'verify-tdg-hotspots: unreadable table: %q\n' "$tsv_path" >&2
    return 1
  fi
  if [ ! -s "$tsv_path" ]; then
    printf 'verify-tdg-hotspots: empty table (anti-vacuity): %q\n' "$tsv_path" >&2
    return 1
  fi

  local awk_tsv
  case "$tsv_path" in
    /*) awk_tsv="$tsv_path" ;;
    *) awk_tsv="./$tsv_path" ;;
  esac

  EXP_HDR="$EXPECTED_HEADER" FNAME="$tsv_path" awk -F '\t' '
  function fail(msg) {
    printf("verify-tdg-hotspots: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  function is_nonneg_int(s) {
    return (s ~ /^(0|[1-9][0-9]*)$/ && length(s) <= 15)
  }
  function is_pos_int(s) {
    return (s ~ /^[1-9][0-9]*$/ && length(s) <= 15)
  }
  function valid_rel_path(p) {
    if (p == "") return 0
    if (substr(p, 1, 1) == "/") return 0
    if (substr(p, length(p), 1) == "/") return 0
    if (index(p, "//") > 0) return 0
    if (p !~ /^[A-Za-z0-9_.\/=-]+$/) return 0
    if (p ~ /(^|\/)\.\.?(\/|$)/) return 0
    return 1
  }
  BEGIN {
    exp_hdr = ENVIRON["EXP_HDR"]
    fname = ENVIRON["FNAME"]
    aborted = 0
    rows = 0
  }
  {
    if ($0 ~ /[\000-\010\013-\037\177]/) fail("control character not allowed")
    if ($0 == "") fail("blank line not allowed")
    if (NR == 1) {
      if ($0 != exp_hdr) fail("unexpected header line")
      next
    }
    if (NF != 6) fail("expected exactly 6 tab-separated columns, got " NF)
    if (!valid_rel_path($1)) fail("invalid or unsafe relative file path: " $1)
    if ($1 in seen) fail("duplicate file entry: " $1)
    seen[$1] = 1
    if (!is_pos_int($2)) fail("max_total_lines must be a positive integer: " $2)
    if (!is_nonneg_int($3)) fail("max_code_lines must be a non-negative integer: " $3)
    if (!is_nonneg_int($4)) fail("max_fn_count must be a non-negative integer: " $4)
    if (!is_nonneg_int($5)) fail("max_fn_lines must be a non-negative integer: " $5)
    if (!is_nonneg_int($6)) fail("max_branch_points must be a non-negative integer: " $6)
    rows++
  }
  END {
    if (aborted) exit 1
    if (rows == 0) {
      printf("verify-tdg-hotspots: %s: zero data rows (anti-vacuity)\n", fname) > "/dev/stderr"
      exit 1
    }
  }
  ' "$awk_tsv"
}

check_no_symlink_components() {
  local root_prefix="$1"
  local rel_file="$2"
  local rem="$rel_file"
  local cur="$root_prefix"
  local seg=""

  while [ -n "$rem" ]; do
    case "$rem" in
      */*)
        seg="${rem%%/*}"
        rem="${rem#*/}"
        ;;
      *)
        seg="$rem"
        rem=""
        ;;
    esac
    if [ "$cur" = "/" ]; then
      cur="/${seg}"
    else
      cur="${cur}/${seg}"
    fi
    if [ -L "$cur" ]; then
      return 1
    fi
  done
  return 0
}

measure_rust_file() {
  local target_path="$1"

  local awk_target
  case "$target_path" in
    /*) awk_target="$target_path" ;;
    *) awk_target="./$target_path" ;;
  esac

  awk '
  function strip_code(line,    i, n, c, c2, out, k, h, prev, m, rest) {
    n = length(line)
    out = ""
    i = 1
    while (i <= n) {
      c = substr(line, i, 1)
      c2 = substr(line, i, 2)

      if (block_depth > 0) {
        if (c2 == "/*") {
          block_depth++
          i += 2
          continue
        }
        if (c2 == "*/") {
          block_depth--
          out = out " "
          i += 2
          continue
        }
        i++
        continue
      }

      if (in_raw) {
        if (c == "\"") {
          m = 0
          while (m < raw_hashes && i + 1 + m <= n && substr(line, i + 1 + m, 1) == "#") {
            m++
          }
          if (m == raw_hashes) {
            in_raw = 0
            raw_hashes = 0
            out = out " "
            i += 1 + m
            continue
          }
        }
        i++
        continue
      }

      if (in_str) {
        if (c == "\\") {
          i += 2
          continue
        }
        if (c == "\"") {
          in_str = 0
          out = out " "
        }
        i++
        continue
      }

      if (c2 == "//") {
        break
      }
      if (c2 == "/*") {
        block_depth = 1
        out = out " "
        i += 2
        continue
      }

      # Raw string literal: r"...", r#"..."#, br#"..."#, cr#"..."#
      if (c == "r") {
        prev = (i > 1) ? substr(line, i - 1, 1) : ""
        if (prev == "" || prev !~ /[A-Za-z0-9_]/ || ((prev == "b" || prev == "c") && (i == 2 || substr(line, i - 2, 1) !~ /[A-Za-z0-9_]/))) {
          k = i + 1
          h = 0
          while (k <= n && substr(line, k, 1) == "#") {
            h++
            k++
          }
          if (k <= n && substr(line, k, 1) == "\"") {
            in_raw = 1
            raw_hashes = h
            saw_lit = 1
            out = out " "
            i = k + 1
            continue
          }
        }
      }

      if (c == "\"") {
        in_str = 1
        saw_lit = 1
        out = out " "
        i++
        continue
      }

      if (c == "\047") {
        if (substr(line, i + 1, 1) == "\\") {
          # Skip escaped char after backslash (escaped quote, backslash, or unicode escape)
          k = i + 3
          while (k <= n && k <= i + 32 && substr(line, k, 1) != "\047") {
            k++
          }
          if (k <= n && substr(line, k, 1) == "\047") {
            saw_lit = 1
            out = out " "
            i = k + 1
            continue
          }
        } else if (i + 2 <= n && substr(line, i + 2, 1) == "\047") {
          saw_lit = 1
          out = out " "
          i += 3
          continue
        } else {
          rest = substr(line, i + 1, 5)
          if (rest ~ /^[\302-\337][\200-\277]\047/) {
            saw_lit = 1
            out = out " "
            i += 4
            continue
          } else if (rest ~ /^[\340-\357][\200-\277][\200-\277]\047/) {
            saw_lit = 1
            out = out " "
            i += 5
            continue
          } else if (rest ~ /^[\360-\364][\200-\277][\200-\277][\200-\277]\047/) {
            saw_lit = 1
            out = out " "
            i += 6
            continue
          }
        }
      }

      out = out c
      i++
    }
    return out
  }
  function count_branches(s,    t, c) {
    c = 0
    t = s
    c += gsub(/&&/, " ", t)
    c += gsub(/\|\|/, " ", t)
    c += gsub(/\?/, " ", t)
    t = " " t " "
    while (match(t, /[^A-Za-z0-9_.#](if|match|while|for|loop)[^A-Za-z0-9_]/)) {
      c++
      t = substr(t, RSTART + RLENGTH - 1)
    }
    return c
  }
  BEGIN {
    code_lines = 0
    fn_count = 0
    max_fn = 0
    branches = 0
    in_fn = 0
    fn_opened = 0
    depth = 0
    sig_paren = 0
    sig_bracket = 0
    sig_angle = 0
    sig_brace = 0
    fn_start = 0
    in_str = 0
    in_raw = 0
    raw_hashes = 0
    block_depth = 0
  }
  {
    sub(/\r$/, "")
    started_in_lit = (in_str || in_raw)
    saw_lit = 0

    trimmed = $0
    sub(/^[ \t]+/, "", trimmed)

    clean = strip_code($0)
    clean_trim = clean
    gsub(/[ \t]+/, "", clean_trim)

    if (started_in_lit || saw_lit) {
      code_lines++
    } else if (trimmed != "" && substr(trimmed, 1, 2) != "//" && clean_trim != "") {
      code_lines++
    }

    branches += count_branches(clean)

    scan_line = clean
    if (!started_in_lit) {
      fn_cand = clean
      sub(/^[ \t]+/, "", fn_cand)
      while (fn_cand ~ /^#\[[^]]*\][ \t]*/) {
        sub(/^#\[[^]]*\][ \t]*/, "", fn_cand)
      }
      if (fn_cand ~ /^(pub(\([^)]*\))?[ \t]+)?(const[ \t]+)?(async[ \t]+)?(unsafe[ \t]+)?(extern[ \t]+)?fn[ \t]+(r#)?[A-Za-z_][A-Za-z0-9_]*([ \t]*[(<]|[ \t]*$)/) {
        fn_count++
        if (!in_fn) {
          in_fn = 1
          fn_opened = 0
          depth = 0
          sig_paren = 0
          sig_bracket = 0
          sig_angle = 0
          sig_brace = 0
          fn_start = NR
          scan_line = fn_cand
        }
      }
    }

    if (in_fn) {
      n = length(scan_line)
      for (i = 1; i <= n; i++) {
        ch = substr(scan_line, i, 1)
        if (!fn_opened) {
          if (sig_brace > 0) {
            if (ch == "{") {
              sig_brace++
            } else if (ch == "}") {
              sig_brace--
            }
          } else if (ch == "(") {
            sig_paren++
          } else if (ch == ")" && sig_paren > 0) {
            sig_paren--
          } else if (ch == "[") {
            sig_bracket++
          } else if (ch == "]" && sig_bracket > 0) {
            sig_bracket--
          } else if (ch == "<" && sig_paren == 0 && sig_bracket == 0) {
            sig_angle++
          } else if (ch == ">" && sig_paren == 0 && sig_bracket == 0 && sig_angle > 0) {
            prev_ch = (i > 1) ? substr(scan_line, i - 1, 1) : ""
            if (prev_ch != "-" && prev_ch != "=") {
              sig_angle--
            }
          } else if (ch == "{") {
            if (sig_paren == 0 && sig_bracket == 0 && sig_angle == 0) {
              fn_opened = 1
              depth = 1
            } else {
              sig_brace = 1
            }
          } else if (ch == ";" && sig_paren == 0 && sig_bracket == 0 && sig_angle == 0) {
            span = NR - fn_start + 1
            if (span > max_fn) max_fn = span
            in_fn = 0
            break
          }
        } else {
          if (ch == "{") {
            depth++
          } else if (ch == "}") {
            depth--
            if (depth <= 0) {
              span = NR - fn_start + 1
              if (span > max_fn) max_fn = span
              in_fn = 0
              fn_opened = 0
              depth = 0
              break
            }
          }
        }
      }
    }
  }
  END {
    if (in_fn) {
      span = NR - fn_start + 1
      if (span > max_fn) max_fn = span
    }
    printf "%d\t%d\t%d\t%d\t%d\n", NR, code_lines, fn_count, max_fn, branches
  }
  ' "$awk_target"
}

run_check() {
  local tsv_path="$1"
  local repo_root="$2"

  validate_cli_path "TSV_PATH" "$tsv_path" || return 1
  validate_cli_path "REPO_ROOT" "$repo_root" || return 1

  if [ ! -d "$repo_root" ]; then
    printf 'verify-tdg-hotspots: missing repo root directory: %q\n' "$repo_root" >&2
    return 1
  fi

  validate_tsv_schema "$tsv_path" || return 1

  local root_prefix
  case "$repo_root" in
    /*) root_prefix="${repo_root%/}" ;;
    *) root_prefix="./${repo_root%/}" ;;
  esac
  if [ -z "$root_prefix" ]; then
    root_prefix="/"
  fi

  local checked=0
  local failures=0
  local line_no=0
  local rel_file max_total max_code max_fns max_fn_lines max_branches
  local target metrics m_total m_code m_fns m_fn_lines m_branches

  while IFS=$'\t' read -r rel_file max_total max_code max_fns max_fn_lines max_branches || [ -n "$rel_file" ]; do
    line_no=$((line_no + 1))
    if [ "$line_no" -eq 1 ]; then
      continue
    fi
    if [ "$root_prefix" = "/" ]; then
      target="/${rel_file}"
    else
      target="${root_prefix}/${rel_file}"
    fi
    if ! check_no_symlink_components "$root_prefix" "$rel_file"; then
      printf 'verify-tdg-hotspots: %s: symlink component not permitted\n' "$rel_file" >&2
      failures=$((failures + 1))
      continue
    fi
    if [ ! -f "$target" ] || [ ! -r "$target" ]; then
      printf 'verify-tdg-hotspots: %s: missing or unreadable target file\n' "$rel_file" >&2
      failures=$((failures + 1))
      continue
    fi

    if ! metrics="$(measure_rust_file "$target")"; then
      printf 'verify-tdg-hotspots: %s: measurement failed\n' "$rel_file" >&2
      failures=$((failures + 1))
      continue
    fi
    IFS=$'\t' read -r m_total m_code m_fns m_fn_lines m_branches <<<"$metrics"
    checked=$((checked + 1))

    if [ "$m_total" -gt "$max_total" ]; then
      printf 'verify-tdg-hotspots: FAIL %s: total_lines=%d exceeds max_total_lines=%d\n' \
        "$rel_file" "$m_total" "$max_total" >&2
      failures=$((failures + 1))
    fi
    if [ "$m_code" -gt "$max_code" ]; then
      printf 'verify-tdg-hotspots: FAIL %s: code_lines=%d exceeds max_code_lines=%d\n' \
        "$rel_file" "$m_code" "$max_code" >&2
      failures=$((failures + 1))
    fi
    if [ "$m_fns" -gt "$max_fns" ]; then
      printf 'verify-tdg-hotspots: FAIL %s: fn_count=%d exceeds max_fn_count=%d\n' \
        "$rel_file" "$m_fns" "$max_fns" >&2
      failures=$((failures + 1))
    fi
    if [ "$m_fn_lines" -gt "$max_fn_lines" ]; then
      printf 'verify-tdg-hotspots: FAIL %s: max_fn_lines=%d exceeds max_fn_lines=%d\n' \
        "$rel_file" "$m_fn_lines" "$max_fn_lines" >&2
      failures=$((failures + 1))
    fi
    if [ "$m_branches" -gt "$max_branches" ]; then
      printf 'verify-tdg-hotspots: FAIL %s: branch_points=%d exceeds max_branch_points=%d\n' \
        "$rel_file" "$m_branches" "$max_branches" >&2
      failures=$((failures + 1))
    fi
  done <"$tsv_path"

  if [ "$checked" -eq 0 ] && [ "$failures" -eq 0 ]; then
    printf 'verify-tdg-hotspots: zero files checked (anti-vacuity)\n' >&2
    return 1
  fi
  if [ "$failures" -gt 0 ]; then
    printf 'verify-tdg-hotspots: FAILED (%d violations across %d tracked files)\n' "$failures" "$checked" >&2
    return 1
  fi
  printf 'verify-tdg-hotspots: OK (%d files checked against %s)\n' "$checked" "$tsv_path"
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
  TMPDIR_WORK="$(mktemp -d)"
  trap 'cleanup_tmpdir' EXIT
  trap 'cleanup_tmpdir; trap - INT; kill -INT $$' INT
  trap 'cleanup_tmpdir; trap - TERM; kill -TERM $$' TERM
  trap 'cleanup_tmpdir; trap - HUP; kill -HUP $$' HUP
  SELF_TEST_PASS=0
  SELF_TEST_TOTAL=0

  local repo="${TMPDIR_WORK}/repo"
  mkdir -p -- "${repo}/src"

  # Sample Rust file with known exact metrics:
  # total_lines=12, code_lines=10, fn_count=2, max_fn_lines=7, branch_points=4 (if, &&, ||, ?)
  local sample="${repo}/src/sample.rs"
  printf '%s\n' \
    '// leading comment' \
    'pub fn alpha(x: i64, y: i64) -> Result<i64, i64> {' \
    '    if x > 0 && y > 0 || x == 42 {' \
    '        Ok(helper(x)?)' \
    '    } else {' \
    '        Err(0)' \
    '    }' \
    '}' \
    '' \
    'fn helper(v: i64) -> Result<i64, i64> {' \
    '    Ok(v + 1)' \
    '}' >"$sample"

  local good_tsv="${TMPDIR_WORK}/good.tsv"
  printf '%s\nsrc/sample.rs\t12\t10\t2\t7\t4\n' "$EXPECTED_HEADER" >"$good_tsv"

  # 1. Missing table
  expect_fail "missing-table" main --check "${TMPDIR_WORK}/does-not-exist.tsv" "$repo"

  # 2. Empty (0-byte) table anti-vacuity
  local empty_tsv="${TMPDIR_WORK}/empty.tsv"
  : >"$empty_tsv"
  expect_fail "empty-table" main --check "$empty_tsv" "$repo"

  # 3. Header-only (0-row) table anti-vacuity
  local hdr_only="${TMPDIR_WORK}/hdr-only.tsv"
  printf '%s\n' "$EXPECTED_HEADER" >"$hdr_only"
  expect_fail "zero-row-table" main --check "$hdr_only" "$repo"

  # 4. Bad header
  local bad_hdr="${TMPDIR_WORK}/bad-hdr.tsv"
  printf 'file\ttotal\tcode\tfns\tmax_fn\tbranches\nsrc/sample.rs\t12\t10\t2\t7\t4\n' >"$bad_hdr"
  expect_fail "bad-header" main --check "$bad_hdr" "$repo"

  # 5. Wrong column count
  local bad_cols="${TMPDIR_WORK}/bad-cols.tsv"
  printf '%s\nsrc/sample.rs\t12\t10\t2\t7\n' "$EXPECTED_HEADER" >"$bad_cols"
  expect_fail "wrong-columns" main --check "$bad_cols" "$repo"

  # 6. CRLF / control char in table
  local crlf_tsv="${TMPDIR_WORK}/crlf.tsv"
  printf '%s\r\nsrc/sample.rs\t12\t10\t2\t7\t4\r\n' "$EXPECTED_HEADER" >"$crlf_tsv"
  expect_fail "crlf-control-char" main --check "$crlf_tsv" "$repo"

  # 7-10. Non-integer, negative, leading-zero, and zero max_total_lines ceilings
  local non_int="${TMPDIR_WORK}/non-int.tsv"
  printf '%s\nsrc/sample.rs\tabc\t10\t2\t7\t4\n' "$EXPECTED_HEADER" >"$non_int"
  expect_fail "non-integer-ceiling" main --check "$non_int" "$repo"

  local neg_ceil="${TMPDIR_WORK}/neg-ceil.tsv"
  printf '%s\nsrc/sample.rs\t12\t-1\t2\t7\t4\n' "$EXPECTED_HEADER" >"$neg_ceil"
  expect_fail "negative-ceiling" main --check "$neg_ceil" "$repo"

  local lead_zero="${TMPDIR_WORK}/lead-zero.tsv"
  printf '%s\nsrc/sample.rs\t012\t10\t2\t7\t4\n' "$EXPECTED_HEADER" >"$lead_zero"
  expect_fail "leading-zero-ceiling" main --check "$lead_zero" "$repo"

  local zero_total="${TMPDIR_WORK}/zero-total.tsv"
  printf '%s\nsrc/sample.rs\t0\t10\t2\t7\t4\n' "$EXPECTED_HEADER" >"$zero_total"
  expect_fail "zero-total-lines-ceiling" main --check "$zero_total" "$repo"

  # 11. Duplicate file entry
  local dup_tsv="${TMPDIR_WORK}/dup.tsv"
  printf '%s\nsrc/sample.rs\t12\t10\t2\t7\t4\nsrc/sample.rs\t12\t10\t2\t7\t4\n' "$EXPECTED_HEADER" >"$dup_tsv"
  expect_fail "duplicate-file-entry" main --check "$dup_tsv" "$repo"

  # 12-14. Path traversal and absolute path rejection
  local trav1="${TMPDIR_WORK}/trav1.tsv"
  printf '%s\n../repo/src/sample.rs\t12\t10\t2\t7\t4\n' "$EXPECTED_HEADER" >"$trav1"
  expect_fail "path-traversal-leading" main --check "$trav1" "$repo"

  local trav2="${TMPDIR_WORK}/trav2.tsv"
  printf '%s\nsrc/../src/sample.rs\t12\t10\t2\t7\t4\n' "$EXPECTED_HEADER" >"$trav2"
  expect_fail "path-traversal-embedded" main --check "$trav2" "$repo"

  local abs_p="${TMPDIR_WORK}/abs.tsv"
  printf '%s\n/etc/hosts\t9999\t9999\t9999\t9999\t9999\n' "$EXPECTED_HEADER" >"$abs_p"
  expect_fail "absolute-path-rejected" main --check "$abs_p" "$repo"

  # 15. Missing target file
  local miss_target="${TMPDIR_WORK}/miss-target.tsv"
  printf '%s\nsrc/missing.rs\t12\t10\t2\t7\t4\n' "$EXPECTED_HEADER" >"$miss_target"
  expect_fail "missing-target-file" main --check "$miss_target" "$repo"

  # 16-17. Leaf symlink and intermediate directory symlink escape rejected
  ln -sfn -- "$sample" "${repo}/src/link.rs"
  local sym_tsv="${TMPDIR_WORK}/sym.tsv"
  printf '%s\nsrc/link.rs\t12\t10\t2\t7\t4\n' "$EXPECTED_HEADER" >"$sym_tsv"
  expect_fail "symlink-leaf-rejected" main --check "$sym_tsv" "$repo"

  local outside="${TMPDIR_WORK}/outside"
  mkdir -p -- "$outside"
  cp -- "$sample" "${outside}/escaped.rs"
  ln -sfn -- "$outside" "${repo}/esc"
  local dir_sym_tsv="${TMPDIR_WORK}/dir-sym.tsv"
  printf '%s\nesc/escaped.rs\t12\t10\t2\t7\t4\n' "$EXPECTED_HEADER" >"$dir_sym_tsv"
  expect_fail "symlink-parent-dir-rejected" main --check "$dir_sym_tsv" "$repo"

  # 18-22. Over-ceiling regression in each of the 5 metric columns individually
  local over_total="${TMPDIR_WORK}/over-total.tsv"
  printf '%s\nsrc/sample.rs\t11\t10\t2\t7\t4\n' "$EXPECTED_HEADER" >"$over_total"
  expect_fail "over-ceiling-total-lines" main --check "$over_total" "$repo"

  local over_code="${TMPDIR_WORK}/over-code.tsv"
  printf '%s\nsrc/sample.rs\t12\t9\t2\t7\t4\n' "$EXPECTED_HEADER" >"$over_code"
  expect_fail "over-ceiling-code-lines" main --check "$over_code" "$repo"

  local over_fns="${TMPDIR_WORK}/over-fns.tsv"
  printf '%s\nsrc/sample.rs\t12\t10\t1\t7\t4\n' "$EXPECTED_HEADER" >"$over_fns"
  expect_fail "over-ceiling-fn-count" main --check "$over_fns" "$repo"

  local over_maxfn="${TMPDIR_WORK}/over-maxfn.tsv"
  printf '%s\nsrc/sample.rs\t12\t10\t2\t6\t4\n' "$EXPECTED_HEADER" >"$over_maxfn"
  expect_fail "over-ceiling-max-fn-lines" main --check "$over_maxfn" "$repo"

  local over_branch="${TMPDIR_WORK}/over-branch.tsv"
  printf '%s\nsrc/sample.rs\t12\t10\t2\t7\t3\n' "$EXPECTED_HEADER" >"$over_branch"
  expect_fail "over-ceiling-branch-points" main --check "$over_branch" "$repo"

  # 23-24. Relative dash-prefixed TMPDIR and dash-prefixed TSV/repo paths
  local dash_dir="${TMPDIR_WORK}/-dash-tmp"
  mkdir -p -- "${dash_dir}/-repo/src"
  cp -- "$sample" "${dash_dir}/-repo/src/sample.rs"
  cp -- "$good_tsv" "${dash_dir}/-caps.tsv"
  run_in_dash_dir() {
    local base="$1"
    (cd -- "$base" && TMPDIR="-dash-tmp" main --check "-dash-tmp/-caps.tsv" "-dash-tmp/-repo")
  }
  expect_pass "dash-prefixed-tmpdir-and-paths" run_in_dash_dir "$TMPDIR_WORK"

  local dash_bad="${dash_dir}/-bad.tsv"
  cp -- "$over_total" "$dash_bad"
  run_in_dash_bad() {
    local base="$1"
    (cd -- "$base" && TMPDIR="-dash-tmp" main --check "-dash-tmp/-bad.tsv" "-dash-tmp/-repo")
  }
  expect_fail "dash-prefixed-over-ceiling-fails" run_in_dash_bad "$TMPDIR_WORK"

  # 25-27. '='-containing filenames (awk variable-assignment injection hardening)
  local eq_tsv="${TMPDIR_WORK}/var=val.tsv"
  local bad_eq_tsv="${TMPDIR_WORK}/bad=0"
  cp -- "$good_tsv" "$eq_tsv"
  printf '%s\nsrc/sample.rs\tNOT_INT\t10\t2\t7\t4\n' "$EXPECTED_HEADER" >"$bad_eq_tsv"
  cp -- "$sample" "${repo}/src/a=b.rs"
  local eq_target_tsv="${TMPDIR_WORK}/eq-target.tsv"
  printf '%s\nsrc/a=b.rs\t12\t10\t2\t7\t4\n' "$EXPECTED_HEADER" >"$eq_target_tsv"

  run_rel_check() {
    local d="$1" tsv="$2" r="$3" inp="$4"
    (cd -- "$d" && main --check "$tsv" "$r" <"$inp")
  }
  expect_pass "equals-in-tsv-filename" run_rel_check "$TMPDIR_WORK" "var=val.tsv" "repo" "/dev/null"
  expect_fail "equals-corrupt-tsv-with-valid-stdin" run_rel_check "$TMPDIR_WORK" "bad=0" "repo" "good.tsv"
  expect_pass "equals-in-target-filename" main --check "$eq_target_tsv" "$repo"

  # 28-33. No-trailing-newline TSV, explicit empty CLI args, and CLI newline rejection
  local no_nl_over="${TMPDIR_WORK}/no-nl-over.tsv"
  printf '%s\nsrc/sample.rs\t11\t10\t2\t7\t4' "$EXPECTED_HEADER" >"$no_nl_over"
  expect_fail "no-trailing-newline-over-ceiling" main --check "$no_nl_over" "$repo"

  local no_nl_ok="${TMPDIR_WORK}/no-nl-ok.tsv"
  printf '%s\nsrc/sample.rs\t12\t10\t2\t7\t4' "$EXPECTED_HEADER" >"$no_nl_ok"
  expect_pass "no-trailing-newline-exact-pass" main --check "$no_nl_ok" "$repo"

  expect_fail "cli-empty-tsv-arg" main --check "" "$repo"
  expect_fail "cli-empty-repo-arg" main --check "$good_tsv" ""
  expect_fail "cli-newline-in-tsv-path" main --check $'good.tsv\nextra' "$repo"
  expect_fail "cli-newline-in-repo-root" main --check "$good_tsv" $'repo\nextra'

  # 34-36. Metric edge cases: [u8; 4] & const-generic sigs, raw/C-raw strings, UTF-8 & escaped char literals, block comments, #[inline]/r# fn
  local tricky="${repo}/src/tricky.rs"
  local sq="'"
  printf '%s\n' \
    '/* block comment' \
    'fn fake() { if a && b }' \
    '*/' \
    'pub fn arr_ret() -> [u8; 4] {' \
    '    let a = r#"foo "if x && y {" bar"#;' \
    "    let b = (${sq}\\${sq}${sq}, ${sq}{${sq}, ${sq}é${sq}, ${sq}\"${sq});" \
    '    let c = "multi' \
    'if x && y || z' \
    'fn fake2() {}";' \
    '    let cr = cr#"raw c string \"#;' \
    '    let d = r"/\"; if a.len() > 0 { [0, 0, 0, 0] } else { [1, 1, 1, 1] }' \
    '}' \
    '#[inline] pub fn r#match<const N: usize = { 1 + 1 }>() -> usize {' \
    '    N' \
    '}' >"$tricky"
  # Expected: total=15, code=12 (lines 4..15), fn_count=2, max_fn_lines=9 (lines 4..12), branch_points=1
  local tricky_ok="${TMPDIR_WORK}/tricky-ok.tsv"
  printf '%s\nsrc/tricky.rs\t15\t12\t2\t9\t1\n' "$EXPECTED_HEADER" >"$tricky_ok"
  expect_pass "tricky-rust-metrics-exact" main --check "$tricky_ok" "$repo"

  local tricky_over_fn="${TMPDIR_WORK}/tricky-over-fn.tsv"
  printf '%s\nsrc/tricky.rs\t15\t12\t2\t8\t1\n' "$EXPECTED_HEADER" >"$tricky_over_fn"
  expect_fail "tricky-array-sig-max-fn-ratcheted" main --check "$tricky_over_fn" "$repo"

  local tricky_over_cnt="${TMPDIR_WORK}/tricky-over-cnt.tsv"
  printf '%s\nsrc/tricky.rs\t15\t12\t1\t9\t1\n' "$EXPECTED_HEADER" >"$tricky_over_cnt"
  expect_fail "tricky-inline-raw-ident-fn-counted" main --check "$tricky_over_cnt" "$repo"

  # 37-40. Adversarial signature & CRLF regressions: [u8; 1 << 4], const-generic { < / => }, #[attr(a < b)], CRLF .rs
  local sig_adv="${repo}/src/sig_adv.rs"
  printf '%s\n' \
    'pub fn buf_fn(x: [u8; 1 << 4]) -> usize {' \
    '    x.len()' \
    '}' \
    'pub fn cm<const N: usize = { match 1 { 0 => { 1 }, _ => if 1 < 2 { 3 } else { 4 } } }>() -> usize {' \
    '    let a = N;' \
    '    let b = a + 1;' \
    '    let c = b + 2;' \
    '    c' \
    '}' \
    '#[my_attr(a < b)] pub fn attr_fn() -> usize {' \
    '    1' \
    '}' >"$sig_adv"
  # Expected: total=12, code=12, fn_count=3, max_fn_lines=6 (cm lines 4..9), branch_points=2 (match + if on line 4)
  local sig_adv_ok="${TMPDIR_WORK}/sig-adv-ok.tsv"
  printf '%s\nsrc/sig_adv.rs\t12\t12\t3\t6\t2\n' "$EXPECTED_HEADER" >"$sig_adv_ok"
  expect_pass "adversarial-sig-exact" main --check "$sig_adv_ok" "$repo"

  local sig_adv_over="${TMPDIR_WORK}/sig-adv-over.tsv"
  printf '%s\nsrc/sig_adv.rs\t12\t12\t3\t5\t2\n' "$EXPECTED_HEADER" >"$sig_adv_over"
  expect_fail "adversarial-sig-max-fn-ratcheted" main --check "$sig_adv_over" "$repo"

  local crlf_rs="${repo}/src/crlf_src.rs"
  printf 'pub fn crlf_fn\r\n() -> usize {\r\n\r\n    1\r\n}\r\n' >"$crlf_rs"
  # Expected: total=5, code=4 (blank CRLF line excluded), fn_count=1, max_fn_lines=5, branch_points=0
  local crlf_rs_ok="${TMPDIR_WORK}/crlf-rs-ok.tsv"
  printf '%s\nsrc/crlf_src.rs\t5\t4\t1\t5\t0\n' "$EXPECTED_HEADER" >"$crlf_rs_ok"
  expect_pass "crlf-rust-source-exact" main --check "$crlf_rs_ok" "$repo"

  local crlf_rs_over="${TMPDIR_WORK}/crlf-rs-over.tsv"
  printf '%s\nsrc/crlf_src.rs\t5\t4\t1\t4\t0\n' "$EXPECTED_HEADER" >"$crlf_rs_over"
  expect_fail "crlf-rust-source-max-fn-ratcheted" main --check "$crlf_rs_over" "$repo"

  # 41-42. Exact-boundary pass and relaxed-ceiling pass
  expect_pass "exact-boundary-pass" main --check "$good_tsv" "$repo"

  local slack_tsv="${TMPDIR_WORK}/slack.tsv"
  printf '%s\nsrc/sample.rs\t20\t20\t5\t10\t10\n' "$EXPECTED_HEADER" >"$slack_tsv"
  expect_pass "under-ceiling-pass" main --check "$slack_tsv" "$repo"

  if [ "$SELF_TEST_PASS" -ne "$SELF_TEST_TOTAL" ]; then
    printf 'verify-tdg-hotspots: --self-test FAIL (%d/%d cases)\n' "$SELF_TEST_PASS" "$SELF_TEST_TOTAL" >&2
    return 1
  fi
  printf 'verify-tdg-hotspots: --self-test PASS (%d/%d cases)\n' "$SELF_TEST_PASS" "$SELF_TEST_TOTAL"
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
    --check)
      [ "$#" -le 2 ] || usage
      local tsv_path="${1-$DEFAULT_TSV}"
      local repo_root="${2-$DEFAULT_ROOT}"
      run_check "$tsv_path" "$repo_root"
      ;;
    *)
      usage
      ;;
  esac
}

main "$@"
