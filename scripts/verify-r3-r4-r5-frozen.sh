#!/usr/bin/env bash
# Zero-Python verifier for the frozen R3/R4/R5 benchmark sets, R5 absolute
# limits, R4 result tables, and quiet-host loadavg gating.
#
# Usage:
#   scripts/verify-r3-r4-r5-frozen.sh --check [REPO_ROOT]
#   scripts/verify-r3-r4-r5-frozen.sh --check-quiet-host [--loadavg-override VAL]
#   scripts/verify-r3-r4-r5-frozen.sh --check [REPO_ROOT] --check-quiet-host [--loadavg-override VAL]
#   scripts/verify-r3-r4-r5-frozen.sh --self-test
set -euo pipefail
export LC_ALL=C
unset CDPATH

TMPDIR_WORK=""
cleanup() {
  if [ -n "${TMPDIR_WORK:-}" ]; then
    chmod -R -- u+rwx "${TMPDIR_WORK:?}" 2>/dev/null || true
    rm -rf -- "${TMPDIR_WORK:?}"
  fi
}
trap 'cleanup' EXIT

R5_ABSOLUTE_HEADER='# The longest a program may take in machine code, for R5: arch, program, ms.'

usage() {
  printf 'usage: %s --self-test | [--check [--] [REPO_ROOT]] [--check-quiet-host [--loadavg-override VAL]]\n' "$0" >&2
  return 2
}

# Prefix relative paths with ./ in-shell (never via $(...)) so awk never
# misinterprets leading '-' as an option or '=' as a variable assignment.
awk_safe_path() {
  local raw="$1"
  local outvar="$2"
  case "$raw" in
    /*) printf -v "$outvar" '%s' "$raw" ;;
    *) printf -v "$outvar" './%s' "$raw" ;;
  esac
}

make_work_dir() {
  local outvar="$1"
  local tmp_base="${TMPDIR:-/tmp}"
  local created=""
  case "$tmp_base" in
    /*) ;;
    *) tmp_base="./${tmp_base}" ;;
  esac
  created="$(mktemp -d -- "${tmp_base}/verify-r3-r4-r5-frozen.XXXXXX")" || return 1
  created="$(cd -- "$created" && pwd)" || return 1
  printf -v "$outvar" '%s' "$created"
}

# Walk every path component of relpath under repo_root and fail if any
# intermediate directory or leaf is a symlink.
reject_symlink_components() {
  local repo_root="$1"
  local relpath="$2"
  local label="$3"
  local cur="$repo_root"
  local part=""
  local -a parts=()
  IFS='/' read -r -a parts <<< "$relpath"
  for part in "${parts[@]}"; do
    cur="${cur}/${part}"
    if [ -L "$cur" ]; then
      printf 'verify-r3-r4-r5-frozen: %s: symlink not allowed in path: %q\n' "$label" "$relpath" >&2
      return 1
    fi
  done
}

validate_quiet_loadavg() {
  local val="$1"
  if [ -z "$val" ] || [[ "$val" == *$'\n'* ]] || [[ "$val" == *$'\r'* ]]; then
    printf 'verify-r3-r4-r5-frozen: invalid 1-min loadavg (empty or multiline): %q\n' "$val" >&2
    return 1
  fi
  if (( ${#val} > 16 )) || [[ ! "$val" =~ ^0(\.[0-9]+)?$ ]]; then
    printf 'verify-r3-r4-r5-frozen: host not quiet or invalid 1-min loadavg (must be decimal < 1.0): %q\n' "$val" >&2
    return 1
  fi
  printf 'verify-r3-r4-r5-frozen: quiet-host OK (1-min loadavg=%s < 1.0)\n' "$val"
}

check_quiet_host() {
  local has_override="$1"
  local override_val="$2"
  local loadavg=""

  if [ "$has_override" -eq 1 ]; then
    loadavg="$override_val"
  else
    if [ ! -r /proc/loadavg ]; then
      printf 'verify-r3-r4-r5-frozen: cannot read /proc/loadavg\n' >&2
      return 1
    fi
    local line=""
    IFS= read -r line < /proc/loadavg || true
    loadavg="${line%%[[:space:]]*}"
  fi

  validate_quiet_loadavg "$loadavg"
}

verify_frozen_manifest() {
  local repo_root="$1"
  local rel_manifest="$2"
  local required_entry="${3:-}"
  local manifest_path="${repo_root}/${rel_manifest}"
  local awk_manifest=""
  local line=""
  local relpath=""
  local target=""
  local entry_count=0
  local sub_manifest=""
  local cd_root=""

  reject_symlink_components "$repo_root" "$rel_manifest" "$rel_manifest" || return 1

  if [ ! -f "$manifest_path" ] || [ ! -r "$manifest_path" ]; then
    printf 'verify-r3-r4-r5-frozen: missing or unreadable manifest: %q\n' "$manifest_path" >&2
    return 1
  fi
  if [ ! -s "$manifest_path" ]; then
    printf 'verify-r3-r4-r5-frozen: empty manifest (anti-vacuity): %q\n' "$manifest_path" >&2
    return 1
  fi

  awk_safe_path "$manifest_path" awk_manifest

  FNAME="$rel_manifest" REQ_ENTRY="$required_entry" awk '
  function fail(msg) {
    printf("verify-r3-r4-r5-frozen: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    req_entry = ENVIRON["REQ_ENTRY"]
    req_found = 0
    aborted = 0
    count = 0
  }
  {
    if ($0 ~ /[\000-\011\013-\037\177]/) fail("control character or tab not allowed")
    if (length($0) < 67 || substr($0, 65, 2) != "  " || substr($0, 1, 64) !~ /^[0-9a-f]+$/ || substr($0, 67, 1) ~ /[[:space:]]/) {
      fail("invalid sha256 manifest line format")
    }
    relpath = substr($0, 67)
    if (relpath ~ /[[:space:]]$/) fail("trailing whitespace in path")
    if (index(relpath, "\\") > 0) fail("backslash not allowed in path")
    if (substr(relpath, 1, 1) == "/") fail("absolute path not allowed: " relpath)
    if (relpath == "-" || substr(relpath, 1, 1) == "-") fail("dash-prefixed path not allowed: " relpath)
    if (relpath == ".." || relpath ~ /^\.\.\// || relpath ~ /\/\.\.\// || relpath ~ /\/\.\.$/) {
      fail("path traversal not allowed: " relpath)
    }
    if (relpath == "." || relpath ~ /^\.\// || relpath ~ /\/\.\// || relpath ~ /\/\.$/ || relpath ~ /\/\//) {
      fail("non-canonical path segment not allowed: " relpath)
    }
    if (relpath in seen) fail("duplicate manifest entry: " relpath)
    seen[relpath] = 1
    if (req_entry != "" && relpath == req_entry) req_found = 1
    count++
  }
  END {
    if (aborted) exit 1
    if (count < 1) {
      printf("verify-r3-r4-r5-frozen: %s: zero manifest entries (anti-vacuity)\n", fname) > "/dev/stderr"
      exit 1
    }
    if (req_entry != "" && req_found == 0) {
      printf("verify-r3-r4-r5-frozen: %s: missing required manifest entry: %s\n", fname, req_entry) > "/dev/stderr"
      exit 1
    }
  }
  ' "$awk_manifest" || return 1

  while IFS= read -r line || [ -n "$line" ]; do
    relpath="${line:66}"
    reject_symlink_components "$repo_root" "$relpath" "$rel_manifest" || return 1
    target="${repo_root}/${relpath}"
    if [ ! -f "$target" ]; then
      printf 'verify-r3-r4-r5-frozen: %s: missing or non-regular frozen file: %q\n' "$rel_manifest" "$relpath" >&2
      return 1
    fi
    entry_count=$((entry_count + 1))
  done < "$manifest_path"

  if [ "$entry_count" -lt 1 ]; then
    printf 'verify-r3-r4-r5-frozen: %s: zero manifest entries (anti-vacuity)\n' "$rel_manifest" >&2
    return 1
  fi

  awk_safe_path "$repo_root" cd_root
  awk_safe_path "$rel_manifest" sub_manifest
  if ! (cd -- "$cd_root" && sha256sum --check --strict --quiet -- "$sub_manifest" </dev/null); then
    printf 'verify-r3-r4-r5-frozen: sha256sum verification failed for %s\n' "$rel_manifest" >&2
    return 1
  fi

  printf 'verify-r3-r4-r5-frozen: manifest OK (%s: %d files)\n' "$rel_manifest" "$entry_count"
}

# Verify that every .rs and .ruchy program file in the specified directories
# is covered by the given FROZEN.sha256 manifest (detects extra unreviewed files).
verify_frozen_dir_coverage() {
  local repo_root="$1"
  local rel_manifest="$2"
  shift 2
  local manifest_path="${repo_root}/${rel_manifest}"
  local awk_manifest=""
  local rel_dir=""
  local dir_path=""
  local f=""
  local base=""
  local rel_f=""

  awk_safe_path "$manifest_path" awk_manifest

  for rel_dir in "$@"; do
    dir_path="${repo_root}/${rel_dir}"
    reject_symlink_components "$repo_root" "$rel_dir" "$rel_manifest" || return 1
    if [ ! -e "$dir_path" ]; then
      continue
    fi
    if [ ! -d "$dir_path" ] || [ ! -r "$dir_path" ] || [ ! -x "$dir_path" ]; then
      printf 'verify-r3-r4-r5-frozen: %s: non-directory or unreadable frozen-set path: %q\n' "$rel_manifest" "$rel_dir" >&2
      return 1
    fi
    for f in "${dir_path}"/*.rs "${dir_path}"/.*.rs "${dir_path}"/.rs "${dir_path}"/*.ruchy "${dir_path}"/.*.ruchy "${dir_path}"/.ruchy; do
      if [ ! -e "$f" ] && [ ! -L "$f" ]; then
        continue
      fi
      base="${f##*/}"
      rel_f="${rel_dir}/${base}"
      if ! TARGET_PATH="$rel_f" awk '
        BEGIN { target = ENVIRON["TARGET_PATH"]; found = 0 }
        { if (substr($0, 67) == target) { found = 1; exit 0 } }
        END { if (!found) exit 1 }
      ' "$awk_manifest"; then
        printf 'verify-r3-r4-r5-frozen: %s: unlisted frozen-set file: %q\n' "$rel_manifest" "$rel_f" >&2
        return 1
      fi
    done
  done
}

verify_r5_absolute_tsv() {
  local repo_root="$1"
  local rel_file="bench/r5/absolute.tsv"
  local file_path="${repo_root}/${rel_file}"
  local awk_file=""

  reject_symlink_components "$repo_root" "$rel_file" "$rel_file" || return 1

  if [ ! -f "$file_path" ] || [ ! -r "$file_path" ]; then
    printf 'verify-r3-r4-r5-frozen: missing or unreadable file: %q\n' "$file_path" >&2
    return 1
  fi
  if [ ! -s "$file_path" ]; then
    printf 'verify-r3-r4-r5-frozen: empty file (anti-vacuity): %q\n' "$file_path" >&2
    return 1
  fi

  awk_safe_path "$file_path" awk_file

  FNAME="$rel_file" EXP_HDR="$R5_ABSOLUTE_HEADER" awk -F '\t' '
  function fail(msg) {
    printf("verify-r3-r4-r5-frozen: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    exp_hdr = ENVIRON["EXP_HDR"]
    aborted = 0
    rows = 0
  }
  {
    if ($0 ~ /[\000-\010\013-\037\177]/) fail("control character not allowed")
    if ($0 == "") fail("blank line not allowed")
    if (NR == 1) {
      if ($0 != exp_hdr) fail("unexpected header line on line 1")
      next
    }
    if (substr($0, 1, 1) == "#") next
    if (NF != 3) fail("expected exactly 3 tab-separated columns, got " NF)
    if ($1 !~ /^(aarch64|x86_64)$/) fail("invalid arch identifier: " $1)
    if ($2 !~ /^[A-Za-z0-9_-]+$/) fail("invalid benchmark identifier: " $2)
    if ($3 !~ /^[0-9]+(\.[0-9]+)?$/ || length($3) > 15 || ($3 + 0) <= 0) {
      fail("limit ms must be a positive finite decimal: " $3)
    }
    key = $1 "\t" $2
    if (key in seen) fail("duplicate benchmark limit: " $1 " " $2)
    seen[key] = 1
    rows++
  }
  END {
    if (aborted) exit 1
    if (rows < 1) {
      printf("verify-r3-r4-r5-frozen: %s: zero data rows (anti-vacuity)\n", fname) > "/dev/stderr"
      exit 1
    }
    printf("verify-r3-r4-r5-frozen: absolute.tsv OK (%s: %d rows)\n", fname, rows)
  }
  ' "$awk_file"
}

verify_r4_results_dir() {
  local repo_root="$1"
  local rel_dir="bench/r4/results"
  local results_dir="${repo_root}/${rel_dir}"
  local file_count=0
  local f=""
  local awk_f=""
  local base=""

  reject_symlink_components "$repo_root" "$rel_dir" "$rel_dir" || return 1

  if [ ! -d "$results_dir" ] || [ ! -r "$results_dir" ] || [ ! -x "$results_dir" ]; then
    printf 'verify-r3-r4-r5-frozen: missing or unreadable results directory: %q\n' "$results_dir" >&2
    return 1
  fi

  for f in "${results_dir}"/*.tsv "${results_dir}"/.*.tsv "${results_dir}"/.tsv; do
    if [ ! -e "$f" ] && [ ! -L "$f" ]; then
      continue
    fi
    if [ -L "$f" ]; then
      printf 'verify-r3-r4-r5-frozen: symlink not allowed in results directory: %q\n' "$f" >&2
      return 1
    fi
    if [ ! -f "$f" ] || [ ! -r "$f" ]; then
      printf 'verify-r3-r4-r5-frozen: non-regular or unreadable results file: %q\n' "$f" >&2
      return 1
    fi
    if [ ! -s "$f" ]; then
      printf 'verify-r3-r4-r5-frozen: empty results file (anti-vacuity): %q\n' "$f" >&2
      return 1
    fi

    base="${f##*/}"
    awk_safe_path "$f" awk_f

    FNAME="${rel_dir}/${base}" awk -F '\t' '
    function fail(msg) {
      printf("verify-r3-r4-r5-frozen: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
      aborted = 1
      exit 1
    }
    BEGIN {
      fname = ENVIRON["FNAME"]
      aborted = 0
      expected_nf = 0
      data_rows = 0
    }
    {
      if ($0 ~ /[\000-\010\013-\037\177]/) fail("control character not allowed")
      if ($0 == "") fail("blank line not allowed")
      if (substr($0, 1, 1) == "#") next
      if (expected_nf == 0) {
        if (NF < 2) fail("header must have at least 2 tab-separated columns, got " NF)
        for (i = 1; i <= NF; i++) {
          if ($i ~ /^[[:space:]]*$/) fail("empty or whitespace-only header column at index " i)
        }
        expected_nf = NF
        next
      }
      if (NF != expected_nf) fail("inconsistent column count: expected " expected_nf ", got " NF)
      for (i = 1; i <= NF; i++) {
        if ($i ~ /^[[:space:]]*$/) fail("empty or whitespace-only cell at column " i)
      }
      data_rows++
    }
    END {
      if (aborted) exit 1
      if (expected_nf == 0) {
        printf("verify-r3-r4-r5-frozen: %s: missing header row (anti-vacuity)\n", fname) > "/dev/stderr"
        exit 1
      }
      if (data_rows < 1) {
        printf("verify-r3-r4-r5-frozen: %s: zero data rows (anti-vacuity)\n", fname) > "/dev/stderr"
        exit 1
      }
    }
    ' "$awk_f" || return 1

    file_count=$((file_count + 1))
  done

  if [ "$file_count" -lt 1 ]; then
    printf 'verify-r3-r4-r5-frozen: zero .tsv files in %q (anti-vacuity)\n' "$results_dir" >&2
    return 1
  fi

  printf 'verify-r3-r4-r5-frozen: r4 results OK (%d files)\n' "$file_count"
}

check_repo() {
  local repo_root="$1"
  if [ ! -d "$repo_root" ]; then
    printf 'verify-r3-r4-r5-frozen: repo root is not a directory: %q\n' "$repo_root" >&2
    return 1
  fi
  verify_frozen_manifest "$repo_root" "bench/r4/FROZEN.sha256" || return 1
  verify_frozen_dir_coverage "$repo_root" "bench/r4/FROZEN.sha256" "bench/r4" "bench/r4/track2" || return 1
  verify_frozen_manifest "$repo_root" "bench/r5/FROZEN.sha256" "bench/r5/absolute.tsv" || return 1
  verify_frozen_dir_coverage "$repo_root" "bench/r5/FROZEN.sha256" "bench/r5" || return 1
  verify_r5_absolute_tsv "$repo_root" || return 1
  verify_r4_results_dir "$repo_root" || return 1
}

create_valid_fixture() {
  local dst="$1"
  mkdir -p -- "${dst}/bench/r4/results" "${dst}/bench/r5" "${dst}/corpus"
  printf 'fn main() { println!("1"); }\n' > "${dst}/bench/r4/dot-small.rs"
  printf 'fun main() { println(1) }\n' > "${dst}/bench/r4/dot-small.ruchy"
  printf 'fn main() { println!("2"); }\n' > "${dst}/bench/r5/sieve.rs"
  printf 'fun main() { println(2) }\n' > "${dst}/corpus/calls.ruchy"
  {
    printf '%s\n' "$R5_ABSOLUTE_HEADER"
    printf '# Frozen from a quiet host, a tenth more than it took there.\n'
    printf 'aarch64\tcalls\t5.24\n'
    printf 'aarch64\tsieve\t2.14\n'
  } > "${dst}/bench/r5/absolute.tsv"
  {
    printf '# sample r4 results\n'
    printf 'track\tprogram\treference\treference s\temitted s\tratio\n'
    printf '1\tdot-small\tdot-small\t0.2200\t0.2200\t1.000\n'
  } > "${dst}/bench/r4/results/sample.tsv"

  (cd -- "$dst" && sha256sum -- bench/r4/dot-small.rs bench/r4/dot-small.ruchy > bench/r4/FROZEN.sha256)
  (cd -- "$dst" && sha256sum -- bench/r5/absolute.tsv bench/r5/sieve.rs corpus/calls.ruchy > bench/r5/FROZEN.sha256)
}

run_self_test() {
  make_work_dir TMPDIR_WORK
  local pass=0
  local fail=0

  expect_pass() {
    local name="$1"
    shift
    if "$@" >/dev/null 2>&1; then
      pass=$((pass + 1))
    else
      printf 'SELF-TEST FAIL (expected pass): %s\n' "$name" >&2
      fail=$((fail + 1))
    fi
  }

  expect_fail() {
    local name="$1"
    shift
    if "$@" >/dev/null 2>&1; then
      printf 'SELF-TEST FAIL (expected fail): %s\n' "$name" >&2
      fail=$((fail + 1))
    else
      pass=$((pass + 1))
    fi
  }

  local base="${TMPDIR_WORK}/base"
  create_valid_fixture "$base"
  expect_pass "valid fixture" check_repo "$base"

  # 1. Corrupted sha256 digest (r4)
  local t_corrupt_r4="${TMPDIR_WORK}/corrupt_r4"
  cp -a -- "$base" "$t_corrupt_r4"
  printf 'mutated\n' >> "${t_corrupt_r4}/bench/r4/dot-small.rs"
  expect_fail "corrupted sha256 digest (r4)" check_repo "$t_corrupt_r4"

  # 2. Corrupted sha256 digest (r5)
  local t_corrupt_r5="${TMPDIR_WORK}/corrupt_r5"
  cp -a -- "$base" "$t_corrupt_r5"
  printf 'mutated\n' >> "${t_corrupt_r5}/bench/r5/sieve.rs"
  expect_fail "corrupted sha256 digest (r5)" check_repo "$t_corrupt_r5"

  # 3. Missing frozen file
  local t_missing="${TMPDIR_WORK}/missing_file"
  cp -a -- "$base" "$t_missing"
  rm -f -- "${t_missing}/bench/r4/dot-small.ruchy"
  expect_fail "missing frozen file" check_repo "$t_missing"

  # 4. Empty FROZEN.sha256 (anti-vacuity)
  local t_empty_manifest="${TMPDIR_WORK}/empty_manifest"
  cp -a -- "$base" "$t_empty_manifest"
  : > "${t_empty_manifest}/bench/r4/FROZEN.sha256"
  expect_fail "empty FROZEN.sha256 (anti-vacuity)" check_repo "$t_empty_manifest"

  # 5. Path traversal ../ in FROZEN.sha256
  local t_trav="${TMPDIR_WORK}/traversal"
  cp -a -- "$base" "$t_trav"
  printf '0000000000000000000000000000000000000000000000000000000000000000  ../escape.rs\n' >> "${t_trav}/bench/r4/FROZEN.sha256"
  expect_fail "path traversal in FROZEN.sha256" check_repo "$t_trav"

  # 6. Absolute path in FROZEN.sha256
  local t_abs="${TMPDIR_WORK}/abs_path"
  cp -a -- "$base" "$t_abs"
  printf '0000000000000000000000000000000000000000000000000000000000000000  /etc/hosts\n' >> "${t_abs}/bench/r4/FROZEN.sha256"
  expect_fail "absolute path in FROZEN.sha256" check_repo "$t_abs"

  # 7. Duplicate entry in FROZEN.sha256
  local t_dup_m="${TMPDIR_WORK}/dup_manifest"
  local first_line=""
  cp -a -- "$base" "$t_dup_m"
  IFS= read -r first_line < "${t_dup_m}/bench/r4/FROZEN.sha256"
  printf '%s\n' "$first_line" >> "${t_dup_m}/bench/r4/FROZEN.sha256"
  expect_fail "duplicate entry in FROZEN.sha256" check_repo "$t_dup_m"

  # 8. Dash/stdin '-' entry in FROZEN.sha256
  local t_dash_entry="${TMPDIR_WORK}/dash_entry"
  cp -a -- "$base" "$t_dash_entry"
  printf 'arbitrary\n' > "${t_dash_entry}/-"
  printf 'e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  -\n' >> "${t_dash_entry}/bench/r4/FROZEN.sha256"
  expect_fail "stdin dash entry in FROZEN.sha256" check_repo "$t_dash_entry"

  # 9. TAB in FROZEN.sha256 path
  local t_tab_entry="${TMPDIR_WORK}/tab_entry"
  cp -a -- "$base" "$t_tab_entry"
  printf '0000000000000000000000000000000000000000000000000000000000000000  bench/r4/a\tb.rs\n' >> "${t_tab_entry}/bench/r4/FROZEN.sha256"
  expect_fail "TAB in FROZEN.sha256 path" check_repo "$t_tab_entry"

  # 10. Intermediate directory symlink escape in FROZEN.sha256
  local t_sym_dir="${TMPDIR_WORK}/sym_dir"
  local outside_dir="${TMPDIR_WORK}/outside_dir"
  cp -a -- "$base" "$t_sym_dir"
  mkdir -p -- "$outside_dir"
  printf 'fn main() {}\n' > "${outside_dir}/escape.rs"
  ln -s -- "$outside_dir" "${t_sym_dir}/bench/r4/linkdir"
  (cd -- "$t_sym_dir" && sha256sum -- bench/r4/linkdir/escape.rs >> bench/r4/FROZEN.sha256)
  expect_fail "intermediate directory symlink in FROZEN.sha256" check_repo "$t_sym_dir"

  # 11. Extra unlisted .rs file in bench/r4
  local t_unlisted="${TMPDIR_WORK}/unlisted_r4"
  cp -a -- "$base" "$t_unlisted"
  printf 'fn main() {}\n' > "${t_unlisted}/bench/r4/unreviewed.rs"
  expect_fail "unlisted file in bench/r4" check_repo "$t_unlisted"

  # 12. bench/r5/absolute.tsv omitted from bench/r5/FROZEN.sha256
  local t_no_abs_hash="${TMPDIR_WORK}/no_abs_hash"
  cp -a -- "$base" "$t_no_abs_hash"
  (cd -- "$t_no_abs_hash" && sha256sum -- bench/r5/sieve.rs corpus/calls.ruchy > bench/r5/FROZEN.sha256)
  expect_fail "bench/r5/absolute.tsv omitted from r5 FROZEN.sha256" check_repo "$t_no_abs_hash"

  # Helper to rewrite absolute.tsv and refresh r5 FROZEN.sha256 so absolute.tsv
  # schema failures are tested independently of sha256sum.
  refresh_r5_manifest() {
    local d="$1"
    (cd -- "$d" && sha256sum -- bench/r5/absolute.tsv bench/r5/sieve.rs corpus/calls.ruchy > bench/r5/FROZEN.sha256)
  }

  # 13. Malformed absolute.tsv: non-numeric ms
  local t_abs_nan="${TMPDIR_WORK}/abs_nonnum"
  cp -a -- "$base" "$t_abs_nan"
  printf 'aarch64\tloop\tabc\n' >> "${t_abs_nan}/bench/r5/absolute.tsv"
  refresh_r5_manifest "$t_abs_nan"
  expect_fail "absolute.tsv non-numeric ms" check_repo "$t_abs_nan"

  # 14. Malformed absolute.tsv: zero ms
  local t_abs_zero="${TMPDIR_WORK}/abs_zero"
  cp -a -- "$base" "$t_abs_zero"
  printf 'aarch64\tloop\t0.00\n' >> "${t_abs_zero}/bench/r5/absolute.tsv"
  refresh_r5_manifest "$t_abs_zero"
  expect_fail "absolute.tsv zero ms" check_repo "$t_abs_zero"

  # 15. Malformed absolute.tsv: negative ms
  local t_abs_neg="${TMPDIR_WORK}/abs_neg"
  cp -a -- "$base" "$t_abs_neg"
  printf 'aarch64\tloop\t-1.25\n' >> "${t_abs_neg}/bench/r5/absolute.tsv"
  refresh_r5_manifest "$t_abs_neg"
  expect_fail "absolute.tsv negative ms" check_repo "$t_abs_neg"

  # 16. Malformed absolute.tsv: duplicate benchmark name
  local t_abs_dup="${TMPDIR_WORK}/abs_dup"
  cp -a -- "$base" "$t_abs_dup"
  printf 'aarch64\tcalls\t6.00\n' >> "${t_abs_dup}/bench/r5/absolute.tsv"
  refresh_r5_manifest "$t_abs_dup"
  expect_fail "absolute.tsv duplicate benchmark" check_repo "$t_abs_dup"

  # 17. Malformed absolute.tsv: header-only / zero data rows (anti-vacuity)
  local t_abs_empty="${TMPDIR_WORK}/abs_empty"
  cp -a -- "$base" "$t_abs_empty"
  printf '%s\n' "$R5_ABSOLUTE_HEADER" > "${t_abs_empty}/bench/r5/absolute.tsv"
  refresh_r5_manifest "$t_abs_empty"
  expect_fail "absolute.tsv zero data rows (anti-vacuity)" check_repo "$t_abs_empty"

  # 18. Malformed absolute.tsv: control character (CR)
  local t_abs_ctrl="${TMPDIR_WORK}/abs_ctrl"
  cp -a -- "$base" "$t_abs_ctrl"
  printf 'aarch64\tloop\t5.00\r\n' >> "${t_abs_ctrl}/bench/r5/absolute.tsv"
  refresh_r5_manifest "$t_abs_ctrl"
  expect_fail "absolute.tsv control character" check_repo "$t_abs_ctrl"

  # 19. Malformed results/*.tsv: inconsistent column count
  local t_res_cols="${TMPDIR_WORK}/res_cols"
  cp -a -- "$base" "$t_res_cols"
  printf '1\tdot-small\tdot-small\t0.2200\n' >> "${t_res_cols}/bench/r4/results/sample.tsv"
  expect_fail "results/*.tsv inconsistent column count" check_repo "$t_res_cols"

  # 20. Malformed results/*.tsv: zero files (anti-vacuity)
  local t_res_none="${TMPDIR_WORK}/res_none"
  cp -a -- "$base" "$t_res_none"
  rm -f -- "${t_res_none}/bench/r4/results/sample.tsv"
  expect_fail "results/*.tsv zero files (anti-vacuity)" check_repo "$t_res_none"

  # 21. Malformed results/*.tsv: header-only (anti-vacuity)
  local t_res_hdr="${TMPDIR_WORK}/res_hdr"
  cp -a -- "$base" "$t_res_hdr"
  printf 'track\tprogram\n' > "${t_res_hdr}/bench/r4/results/sample.tsv"
  expect_fail "results/*.tsv zero data rows (anti-vacuity)" check_repo "$t_res_hdr"

  # 22. Malformed results/*.tsv: whitespace-only cell
  local t_res_ws="${TMPDIR_WORK}/res_ws"
  cp -a -- "$base" "$t_res_ws"
  printf '1\tdot-small\t   \t0.2200\t0.2200\t1.000\n' >> "${t_res_ws}/bench/r4/results/sample.tsv"
  expect_fail "results/*.tsv whitespace-only cell" check_repo "$t_res_ws"

  # 23. Dangling symlink in bench/r4/results/*.tsv
  local t_res_dangling="${TMPDIR_WORK}/res_dangling"
  cp -a -- "$base" "$t_res_dangling"
  ln -s -- "/nonexistent/target.tsv" "${t_res_dangling}/bench/r4/results/dangling.tsv"
  expect_fail "results/*.tsv dangling symlink" check_repo "$t_res_dangling"

  # 24-33. --check-quiet-host CLI tests
  expect_fail "quiet-host empty override" bash -- "$0" --check-quiet-host --loadavg-override ""
  expect_fail "quiet-host 1.00 override" bash -- "$0" --check-quiet-host --loadavg-override "1.00"
  expect_fail "quiet-host 2.5 override" bash -- "$0" --check-quiet-host --loadavg-override "2.5"
  expect_fail "quiet-host -0.1 override" bash -- "$0" --check-quiet-host --loadavg-override "-0.1"
  expect_fail "quiet-host multiline override" bash -- "$0" --check-quiet-host --loadavg-override $'0.5\n0.1'
  expect_fail "quiet-host non-numeric override" bash -- "$0" --check-quiet-host --loadavg-override "abc"
  expect_fail "quiet-host NaN override" bash -- "$0" --check-quiet-host --loadavg-override "NaN"
  expect_fail "quiet-host missing override arg" bash -- "$0" --check-quiet-host --loadavg-override
  expect_fail "quiet-host duplicate override" bash -- "$0" --check-quiet-host --loadavg-override "9.99" --loadavg-override "0.10"
  expect_pass "quiet-host 0.42 override" bash -- "$0" --check-quiet-host --loadavg-override "0.42"

  # 34. Dash-prefixed TMPDIR (exercises make_work_dir), dash-prefixed repo path,
  #     hidden dotfiles, dangling track2 symlink, and OLDPWD ('-') / CDPATH immunity
  local script_dir=""
  local safe_script_dir=""
  local script_abs=""
  script_dir="$(dirname -- "$0")"
  awk_safe_path "$script_dir" safe_script_dir
  script_abs="$(cd -- "$safe_script_dir" && pwd)/$(basename -- "$0")"
  local dash_parent="${TMPDIR_WORK}/dash_host"
  mkdir -p -- "${dash_parent}/-dash-tmp"
  local dash_repo="${dash_parent}/-dash-repo"
  cp -a -- "$base" "$dash_repo"
  test_dash_tmpdir() {
    (
      local safe_dir=""
      awk_safe_path "$1" safe_dir
      cd -- "$safe_dir" || exit 1
      export TMPDIR="-dash-tmp"
      local wd=""
      make_work_dir wd || exit 1
      [ -d "$wd" ] || exit 1
      rm -rf -- "${wd:?}"
    )
  }
  expect_pass "dash-prefixed TMPDIR (make_work_dir)" test_dash_tmpdir "$dash_parent"
  test_dash_repo() {
    (
      local safe_dir=""
      awk_safe_path "$1" safe_dir
      cd -- "$safe_dir" || exit 1
      bash -- "$2" --check -- -dash-repo
    )
  }
  expect_pass "dash-prefixed repo path" test_dash_repo "$dash_parent" "$script_abs"

  # 35. Hidden dotfiles (.hidden.rs and literal .rs) in bench/r4
  local t_hidden_rs="${TMPDIR_WORK}/hidden_rs"
  cp -a -- "$base" "$t_hidden_rs"
  printf 'fn main() {}\n' > "${t_hidden_rs}/bench/r4/.hidden.rs"
  expect_fail "hidden dotfile in bench/r4" check_repo "$t_hidden_rs"

  local t_literal_rs="${TMPDIR_WORK}/literal_rs"
  cp -a -- "$base" "$t_literal_rs"
  printf 'fn main() {}\n' > "${t_literal_rs}/bench/r4/.rs"
  expect_fail "literal .rs dotfile in bench/r4" check_repo "$t_literal_rs"

  # 36. Hidden malformed dotfiles (.bad.tsv and literal .tsv) in bench/r4/results
  local t_hidden_tsv="${TMPDIR_WORK}/hidden_tsv"
  cp -a -- "$base" "$t_hidden_tsv"
  printf 'bad_only_one_col\n' > "${t_hidden_tsv}/bench/r4/results/.bad.tsv"
  expect_fail "hidden malformed dotfile in bench/r4/results" check_repo "$t_hidden_tsv"

  local t_literal_tsv="${TMPDIR_WORK}/literal_tsv"
  cp -a -- "$base" "$t_literal_tsv"
  printf 'bad_only_one_col\n' > "${t_literal_tsv}/bench/r4/results/.tsv"
  expect_fail "literal .tsv malformed dotfile in bench/r4/results" check_repo "$t_literal_tsv"

  # 37. Dangling symlink and non-directory/unreadable frozen-set dir checks
  local t_dangling_track2="${TMPDIR_WORK}/dangling_track2"
  cp -a -- "$base" "$t_dangling_track2"
  ln -s -- "/nonexistent/track2" "${t_dangling_track2}/bench/r4/track2"
  expect_fail "dangling symlink at bench/r4/track2" check_repo "$t_dangling_track2"

  local t_unreadable_dir="${TMPDIR_WORK}/unreadable_r4"
  cp -a -- "$base" "$t_unreadable_dir"
  printf 'fn main() {}\n' > "${t_unreadable_dir}/bench/r4/unlisted.rs"
  chmod -- 0111 "${t_unreadable_dir}/bench/r4"
  expect_fail "unreadable (0111) bench/r4 directory" check_repo "$t_unreadable_dir"
  chmod -- 0755 "${t_unreadable_dir}/bench/r4"

  # 38. OLDPWD ('-') hijack immunity: ./- has corrupted file while OLDPWD is clean
  local t_oldpwd_host="${TMPDIR_WORK}/oldpwd_host"
  mkdir -p -- "$t_oldpwd_host"
  cp -a -- "$base" "${t_oldpwd_host}/-"
  printf 'corrupted\n' >> "${t_oldpwd_host}/-/bench/r4/dot-small.rs"
  test_oldpwd_hijack() {
    (
      local safe_base=""
      local safe_host=""
      awk_safe_path "$1" safe_base
      awk_safe_path "$2" safe_host
      cd -- "$safe_base" || exit 1
      cd -- "$safe_host" || exit 1
      bash -- "$3" --check -- -
    )
  }
  expect_fail "OLDPWD '-' hijack immunity" test_oldpwd_hijack "$base" "$t_oldpwd_host" "$script_abs"

  # 39. CDPATH hijack immunity: ./target is corrupted while CDPATH/target is clean
  local t_cdpath_good="${TMPDIR_WORK}/cdpath_good"
  local t_cdpath_bad="${TMPDIR_WORK}/cdpath_bad"
  mkdir -p -- "$t_cdpath_good" "$t_cdpath_bad"
  cp -a -- "$base" "${t_cdpath_good}/target"
  cp -a -- "$base" "${t_cdpath_bad}/target"
  printf 'corrupted\n' >> "${t_cdpath_bad}/target/bench/r4/dot-small.rs"
  test_cdpath_hijack() {
    (
      local safe_bad=""
      awk_safe_path "$2" safe_bad
      cd -- "$safe_bad" || exit 1
      CDPATH="$1" bash -- "$3" --check target
    )
  }
  expect_fail "CDPATH hijack immunity" test_cdpath_hijack "$t_cdpath_good" "$t_cdpath_bad" "$script_abs"

  # 40. '='-containing filename in bench/r4/results/
  local t_eq="${TMPDIR_WORK}/eq_name"
  cp -a -- "$base" "$t_eq"
  cp -- "${t_eq}/bench/r4/results/sample.tsv" "${t_eq}/bench/r4/results/host=quiet.tsv"
  expect_pass "equals-containing filename" check_repo "$t_eq"

  # 41. Combined --check + --check-quiet-host
  expect_pass "combined --check and --check-quiet-host" bash -- "$0" --check -- "$base" --check-quiet-host --loadavg-override "0.42"

  if [ "$fail" -ne 0 ]; then
    printf 'verify-r3-r4-r5-frozen: self-test FAILED (%d passed, %d failed)\n' "$pass" "$fail" >&2
    return 1
  fi
  printf 'verify-r3-r4-r5-frozen: self-test OK (%d/%d passed)\n' "$pass" "$pass"
}

main() {
  if [ "$#" -eq 0 ]; then
    usage
  fi

  local do_self_test=0
  local do_check=0
  local do_quiet_host=0
  local has_repo_root=0
  local repo_root="."
  local has_loadavg_override=0
  local loadavg_override=""

  while [ "$#" -gt 0 ]; do
    case "$1" in
      --self-test)
        do_self_test=1
        shift
        ;;
      --check)
        do_check=1
        shift
        if [ "$#" -gt 0 ] && [ "$1" = "--" ]; then
          shift
          if [ "$#" -eq 0 ]; then
            printf 'verify-r3-r4-r5-frozen: --check -- requires a REPO_ROOT\n' >&2
            usage
          fi
          if [ "$has_repo_root" -eq 1 ]; then
            printf 'verify-r3-r4-r5-frozen: duplicate REPO_ROOT argument: %q\n' "$1" >&2
            usage
          fi
          repo_root="$1"
          has_repo_root=1
          shift
        elif [ "$#" -gt 0 ] && [[ "$1" != -* ]]; then
          if [ "$has_repo_root" -eq 1 ]; then
            printf 'verify-r3-r4-r5-frozen: duplicate REPO_ROOT argument: %q\n' "$1" >&2
            usage
          fi
          repo_root="$1"
          has_repo_root=1
          shift
        fi
        ;;
      --check-quiet-host)
        do_quiet_host=1
        shift
        ;;
      --loadavg-override)
        if [ "$#" -lt 2 ]; then
          printf 'verify-r3-r4-r5-frozen: --loadavg-override requires a value\n' >&2
          return 1
        fi
        if [ "$has_loadavg_override" -eq 1 ]; then
          printf 'verify-r3-r4-r5-frozen: duplicate --loadavg-override argument\n' >&2
          usage
        fi
        has_loadavg_override=1
        loadavg_override="$2"
        shift 2
        ;;
      -h|--help)
        usage || return 0
        ;;
      *)
        printf 'verify-r3-r4-r5-frozen: unknown argument: %q\n' "$1" >&2
        usage
        ;;
    esac
  done

  if [ "$do_self_test" -eq 1 ]; then
    if [ "$do_check" -eq 1 ] || [ "$do_quiet_host" -eq 1 ] || [ "$has_loadavg_override" -eq 1 ]; then
      printf 'verify-r3-r4-r5-frozen: --self-test cannot be combined with other modes\n' >&2
      usage
    fi
    run_self_test
    return $?
  fi

  if [ "$has_loadavg_override" -eq 1 ] && [ "$do_quiet_host" -eq 0 ]; then
    printf 'verify-r3-r4-r5-frozen: --loadavg-override requires --check-quiet-host\n' >&2
    usage
  fi

  if [ "$do_check" -eq 0 ] && [ "$do_quiet_host" -eq 0 ]; then
    usage
  fi

  if [ "$do_check" -eq 1 ]; then
    check_repo "$repo_root"
  fi
  if [ "$do_quiet_host" -eq 1 ]; then
    check_quiet_host "$has_loadavg_override" "$loadavg_override"
  fi
}

main "$@"
