#!/usr/bin/env bash
# Zero-Python structural verifier for bench/kernels/*.ptx and fail-closed
# validator for GPU PTX timing receipt TSVs (paiml/ruchy#775, #678).
#
# Usage:
#   scripts/verify-ptx-timing-receipts.sh --check [REPO_ROOT]
#   scripts/verify-ptx-timing-receipts.sh --check-receipt <TSV_PATH>
#   scripts/verify-ptx-timing-receipts.sh --self-test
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
  printf 'usage: %s --check [REPO_ROOT] | --check-receipt <TSV_PATH> | --self-test\n' "$0" >&2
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
    printf 'verify-ptx-timing-receipts: empty %s argument\n' "$label" >&2
    return 1
  fi
  if [[ "$raw" == *$'\n'* ]] || [[ "$raw" == *$'\r'* ]]; then
    printf 'verify-ptx-timing-receipts: %s argument must not contain CR or LF\n' "$label" >&2
    return 1
  fi
  if [[ ! "$raw" =~ ^[[:print:]]+$ ]]; then
    printf 'verify-ptx-timing-receipts: %s argument contains non-printable characters\n' "$label" >&2
    return 1
  fi
}

validate_awk_bin() {
  local bin="$1"
  if [ -z "$bin" ]; then
    printf 'verify-ptx-timing-receipts: AWK_BIN must not be empty\n' >&2
    return 1
  fi
  if [[ "$bin" == *$'\n'* ]] || [[ "$bin" == *$'\r'* ]]; then
    printf 'verify-ptx-timing-receipts: AWK_BIN must not contain CR or LF\n' >&2
    return 1
  fi
  if [[ ! "$bin" =~ ^[[:print:]]+$ ]]; then
    printf 'verify-ptx-timing-receipts: AWK_BIN contains non-printable characters\n' >&2
    return 1
  fi
  case "$bin" in
    ..|../*|*/..|*/../*)
      printf 'verify-ptx-timing-receipts: AWK_BIN must not contain .. path traversal: %s\n' "$bin" >&2
      return 1
      ;;
    /*) ;;
    */*)
      printf 'verify-ptx-timing-receipts: relative path AWK_BIN is forbidden: %s\n' "$bin" >&2
      return 1
      ;;
  esac
  local resolved=""
  if ! resolved="$(type -P -- "$bin" 2>/dev/null)" || [ -z "$resolved" ]; then
    printf 'verify-ptx-timing-receipts: awk binary not found as external executable: %s\n' "$bin" >&2
    return 1
  fi
  case "$resolved" in
    ..|../*|*/..|*/../*)
      printf 'verify-ptx-timing-receipts: resolved AWK_BIN contains .. traversal: %s\n' "$resolved" >&2
      return 1
      ;;
    /*) ;;
    *)
      printf 'verify-ptx-timing-receipts: resolved AWK_BIN must be an absolute path: %s\n' "$resolved" >&2
      return 1
      ;;
  esac
  if [ ! -f "$resolved" ] || [ ! -x "$resolved" ]; then
    printf 'verify-ptx-timing-receipts: awk binary is not an executable file: %s\n' "$bin" >&2
    return 1
  fi
  local probe=""
  if ! probe="$("$resolved" 'BEGIN { printf "%s", "ptx-awk-ok"; exit 0 }' < /dev/null 2>/dev/null)" || [ "$probe" != "ptx-awk-ok" ]; then
    printf 'verify-ptx-timing-receipts: AWK_BIN failed awk interpreter probe: %s\n' "$bin" >&2
    return 1
  fi
  if "$resolved" 'BEGIN { exit 1 }' < /dev/null >/dev/null 2>&1; then
    printf 'verify-ptx-timing-receipts: AWK_BIN failed non-zero exit probe: %s\n' "$bin" >&2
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
    printf 'verify-ptx-timing-receipts: %s: contains NUL byte\n' "$display_name" >&2
    return 1
  fi
}

check_ptx_file() {
  local raw_file="$1"
  set_awk_path "$raw_file"
  local safe_file="$AWK_PATH"

  if [ -L "$safe_file" ]; then
    printf 'verify-ptx-timing-receipts: %s: symlinks are forbidden for PTX files\n' "$raw_file" >&2
    return 1
  fi
  if [ ! -f "$safe_file" ] || [ ! -r "$safe_file" ]; then
    printf 'verify-ptx-timing-receipts: %s: missing or unreadable PTX file\n' "$raw_file" >&2
    return 1
  fi
  if [ ! -s "$safe_file" ]; then
    printf 'verify-ptx-timing-receipts: %s: PTX file is empty\n' "$raw_file" >&2
    return 1
  fi
  check_no_nul_bytes "$raw_file" "$safe_file" || return 1

  # shellcheck disable=SC2016
  FNAME="$raw_file" "$AWK_BIN" '
  function fail(msg) {
    printf("verify-ptx-timing-receipts: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    aborted = 0
    in_block = 0
    has_version = 0
    has_target = 0
    has_address_size = 0
    entry_count = 0
  }
  {
    if ($0 ~ /[\000-\010\013-\037\177]/) {
      fail("disallowed control character or CR in PTX file")
    }
    line = ""
    n = length($0)
    i = 1
    while (i <= n) {
      c = substr($0, i, 1)
      nxt = (i < n) ? substr($0, i + 1, 1) : ""
      if (in_block) {
        if (c == "*" && nxt == "/") {
          in_block = 0
          i += 2
        } else {
          i++
        }
      } else {
        if (c == "/" && nxt == "/") {
          break
        } else if (c == "/" && nxt == "*") {
          in_block = 1
          line = line " "
          i += 2
        } else {
          line = line c
          i++
        }
      }
    }
    if (line ~ /^[[:space:]]*\.version[[:space:]]+[0-9]+\.[0-9]+[[:space:]]*$/) {
      has_version = 1
    }
    if (line ~ /^[[:space:]]*\.target[[:space:]]+sm_[0-9]+[a-z]?[[:space:]]*$/) {
      has_target = 1
    } else if (line ~ /^[[:space:]]*\.target[[:space:]]+sm_[0-9]+[a-z]?[[:space:]]*,/) {
      rest = line
      sub(/^[[:space:]]*\.target[[:space:]]+sm_[0-9]+[a-z]?[[:space:]]*,/, "", rest)
      nq = split(rest, quals, ",")
      qok = (nq >= 1)
      for (qi = 1; qi <= nq; qi++) {
        q = quals[qi]
        gsub(/^[[:space:]]+|[[:space:]]+$/, "", q)
        if (q !~ /^[A-Za-z0-9_]+$/) {
          qok = 0
          break
        }
      }
      if (qok) has_target = 1
    }
    if (line ~ /^[[:space:]]*\.address_size[[:space:]]+(32|64)[[:space:]]*$/) {
      has_address_size = 1
    }
    if (line ~ /^[[:space:]]*(\.visible[[:space:]]+)?\.entry[[:space:]]+[A-Za-z_][A-Za-z0-9_$]*([[:space:]]*\(|[[:space:]]*$)/) {
      entry_count++
    }
  }
  END {
    if (aborted) exit 1
    if (NR < 1) {
      printf("verify-ptx-timing-receipts: %s: PTX file has no lines\n", fname) > "/dev/stderr"
      exit 1
    }
    if (in_block) {
      printf("verify-ptx-timing-receipts: %s: unterminated /* block comment\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_version) {
      printf("verify-ptx-timing-receipts: %s: missing .version directive\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_target) {
      printf("verify-ptx-timing-receipts: %s: missing .target directive\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_address_size) {
      printf("verify-ptx-timing-receipts: %s: missing .address_size directive\n", fname) > "/dev/stderr"
      exit 1
    }
    if (entry_count < 1) {
      printf("verify-ptx-timing-receipts: %s: missing .entry kernel declaration\n", fname) > "/dev/stderr"
      exit 1
    }
  }
  ' "$safe_file" < /dev/null
}

check_repo() {
  local repo_root="${1-.}"
  validate_path_arg "repo_root" "$repo_root" || return 1
  validate_awk_bin "$AWK_BIN" || return 1
  local AWK_BIN="$RESOLVED_AWK_BIN"

  set_awk_path "$repo_root"
  local safe_root="$AWK_PATH"

  if [ ! -d "$safe_root" ]; then
    printf 'verify-ptx-timing-receipts: repo root does not exist: %s\n' "$repo_root" >&2
    return 1
  fi

  local bench_dir="${safe_root}/bench"
  if [ -L "$bench_dir" ] || [ ! -d "$bench_dir" ]; then
    printf 'verify-ptx-timing-receipts: missing or symlinked directory %s/bench\n' "$repo_root" >&2
    return 1
  fi

  local gpu_dir="${bench_dir}/gpu"
  if [ -L "$gpu_dir" ] || [ ! -d "$gpu_dir" ]; then
    printf 'verify-ptx-timing-receipts: missing or symlinked directory %s/bench/gpu\n' "$repo_root" >&2
    return 1
  fi

  local gpu_toml="${gpu_dir}/Cargo.toml"
  if [ -L "$gpu_toml" ] || [ ! -f "$gpu_toml" ] || [ ! -r "$gpu_toml" ] || [ ! -s "$gpu_toml" ]; then
    printf 'verify-ptx-timing-receipts: missing, symlinked, or empty %s/bench/gpu/Cargo.toml\n' "$repo_root" >&2
    return 1
  fi

  local kernels_dir="${bench_dir}/kernels"
  if [ -L "$kernels_dir" ] || [ ! -d "$kernels_dir" ]; then
    printf 'verify-ptx-timing-receipts: missing or symlinked directory %s/bench/kernels\n' "$repo_root" >&2
    return 1
  fi

  local ptx_files=()
  local f
  for f in "$kernels_dir"/*.ptx; do
    [ -e "$f" ] || [ -L "$f" ] || continue
    ptx_files+=("$f")
  done

  if [ "${#ptx_files[@]}" -lt 1 ]; then
    printf 'verify-ptx-timing-receipts: anti-vacuity failure: no *.ptx files found in %s/bench/kernels\n' "$repo_root" >&2
    return 1
  fi

  for f in "${ptx_files[@]}"; do
    check_ptx_file "$f" || return 1
  done

  printf 'verify-ptx-timing-receipts: OK (%d PTX file(s) and bench/gpu/Cargo.toml verified with %s)\n' \
    "${#ptx_files[@]}" "$AWK_BIN"
}

check_receipt() {
  local raw_tsv="$1"
  validate_path_arg "receipt path" "$raw_tsv" || return 1
  validate_awk_bin "$AWK_BIN" || return 1
  local AWK_BIN="$RESOLVED_AWK_BIN"

  set_awk_path "$raw_tsv"
  local safe_tsv="$AWK_PATH"

  if [ ! -f "$safe_tsv" ] || [ ! -r "$safe_tsv" ]; then
    printf 'verify-ptx-timing-receipts: %s: missing or unreadable receipt TSV\n' "$raw_tsv" >&2
    return 1
  fi
  if [ ! -s "$safe_tsv" ]; then
    printf 'verify-ptx-timing-receipts: %s: receipt TSV is empty\n' "$raw_tsv" >&2
    return 1
  fi
  check_no_nul_bytes "$raw_tsv" "$safe_tsv" || return 1

  local expected_header
  expected_header="$(printf 'commit_sha\tgpu_arch\tptxas_version\tkernel_name\terror_flag\tsim_parity\tmedian_us\tspeedup_vs_cpu\tverification_status\tproof_ref')"

  # shellcheck disable=SC2016
  FNAME="$raw_tsv" EXPECTED_HEADER="$expected_header" "$AWK_BIN" '
  function fail(msg) {
    printf("verify-ptx-timing-receipts: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  function is_positive_finite(s,    v, sv) {
    if (s !~ /^([0-9]+(\.[0-9]+)?|\.[0-9]+)([eE][+-]?[0-9]+)?$/) return 0
    v = s + 0
    if (!(v > 0)) return 0
    if (!(v < 1e308)) return 0
    sv = sprintf("%s", v)
    if (sv ~ /[Ii][Nn][Ff]|[Nn][Aa][Nn]/) return 0
    return 1
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    expected_header = ENVIRON["EXPECTED_HEADER"]
    aborted = 0
    row_count = 0
  }
  {
    if ($0 ~ /[\000-\010\013-\037\177]/) {
      fail("disallowed control character or CR in receipt TSV")
    }
    if (NR == 1) {
      if ($0 != expected_header) {
        fail("invalid header; expected exact 10-column PTX timing receipt header")
      }
      next
    }
    if ($0 == "") {
      fail("blank data row is forbidden")
    }
    ncols = split($0, cols, "\t")
    if (ncols != 10) {
      fail("expected exactly 10 tab-separated columns, found " ncols)
    }

    commit_sha = cols[1]
    gpu_arch = cols[2]
    ptxas_version = cols[3]
    kernel_name = cols[4]
    error_flag = cols[5]
    sim_parity = cols[6]
    median_us = cols[7]
    speedup_vs_cpu = cols[8]
    verification_status = cols[9]
    proof_ref = cols[10]

    if (commit_sha !~ /^[0-9a-f]+$/ || length(commit_sha) < 7 || length(commit_sha) > 40) {
      fail("commit_sha must be 7..40 lowercase hex chars: " commit_sha)
    }
    if (gpu_arch !~ /^sm_[0-9]+[a-z]?$/) {
      fail("gpu_arch must match sm_<arch>: " gpu_arch)
    }
    if (ptxas_version == "" || ptxas_version !~ /^[A-Za-z0-9._+-]+$/ || ptxas_version !~ /[0-9]/) {
      fail("invalid ptxas_version: " ptxas_version)
    }
    if (kernel_name !~ /^[A-Za-z_][A-Za-z0-9_$]*$/) {
      fail("invalid kernel_name: " kernel_name)
    }
    if (error_flag != "0") {
      fail("error_flag must be 0, got: " error_flag)
    }
    if (sim_parity != "bit_exact") {
      fail("sim_parity must be bit_exact, got: " sim_parity)
    }
    if (!is_positive_finite(median_us)) {
      fail("median_us must be positive finite number, got: " median_us)
    }
    if (!is_positive_finite(speedup_vs_cpu)) {
      fail("speedup_vs_cpu must be positive finite number, got: " speedup_vs_cpu)
    }

    if (verification_status == "tested_not_proved") {
      if (proof_ref != "-") {
        fail("tested_not_proved must have proof_ref == -, got: " proof_ref)
      }
    } else if (verification_status == "proved") {
      if (proof_ref == "" || proof_ref == "-" || proof_ref !~ /^[A-Za-z0-9_./:#-]+$/ || proof_ref !~ /[A-Za-z0-9]/) {
        fail("proved must have a non-empty Lean proof_ref, got: " proof_ref)
      }
    } else {
      fail("verification_status must be tested_not_proved or proved, got: " verification_status)
    }

    key = commit_sha SUBSEP gpu_arch SUBSEP kernel_name
    if (key in seen) {
      fail("duplicate (commit_sha, gpu_arch, kernel_name) row: " commit_sha "/" gpu_arch "/" kernel_name)
    }
    seen[key] = NR
    row_count++
  }
  END {
    if (aborted) exit 1
    if (NR < 1) {
      printf("verify-ptx-timing-receipts: %s: empty receipt TSV\n", fname) > "/dev/stderr"
      exit 1
    }
    if (row_count < 1) {
      printf("verify-ptx-timing-receipts: %s: anti-vacuity failure: receipt TSV has 0 data rows\n", fname) > "/dev/stderr"
      exit 1
    }
  }
  ' "$safe_tsv" < /dev/null || return 1

  printf 'verify-ptx-timing-receipts: OK (receipt %s verified with %s)\n' "$raw_tsv" "$AWK_BIN"
}

run_self_test_for_awk() {
  local awk_impl="$1"
  local tmp_root="$2"
  local passed=0

  assert_pass() {
    local name="$1"
    shift
    if ! AWK_BIN="$awk_impl" "$@" >/dev/null 2>&1; then
      printf 'SELF-TEST FAIL [%s] (expected pass): %s\n' "$awk_impl" "$name" >&2
      return 1
    fi
    passed=$((passed + 1))
  }

  assert_fail() {
    local name="$1"
    shift
    if AWK_BIN="$awk_impl" "$@" >/dev/null 2>&1; then
      printf 'SELF-TEST FAIL [%s] (expected fail): %s\n' "$awk_impl" "$name" >&2
      return 1
    fi
    passed=$((passed + 1))
  }

  local hdr
  hdr="$(printf 'commit_sha\tgpu_arch\tptxas_version\tkernel_name\terror_flag\tsim_parity\tmedian_us\tspeedup_vs_cpu\tverification_status\tproof_ref')"

  # 1. Valid minimal repo fixture
  local good_repo="${tmp_root}/good-repo"
  mkdir -p -- "${good_repo}/bench/kernels" "${good_repo}/bench/gpu"
  cat > "${good_repo}/bench/gpu/Cargo.toml" <<'EOF'
[workspace]
[package]
name = "ruchy-gpu-bench"
version = "0.1.0"
edition = "2021"
EOF
  cat > "${good_repo}/bench/kernels/sample.ptx" <<'EOF'
.version 8.0
.target sm_89
.address_size 64

.visible .entry dot_lane(
    .param .u64 out
) {
    ret;
}
EOF
  assert_pass "valid repo fixture" check_repo "$good_repo"

  # 2. Anti-vacuity: empty PTX directory
  local empty_ptx_repo="${tmp_root}/empty-ptx-repo"
  mkdir -p -- "${empty_ptx_repo}/bench/kernels" "${empty_ptx_repo}/bench/gpu"
  cp -- "${good_repo}/bench/gpu/Cargo.toml" "${empty_ptx_repo}/bench/gpu/Cargo.toml"
  assert_fail "empty PTX directory anti-vacuity" check_repo "$empty_ptx_repo"

  # 3. Missing .version directive
  local no_ver_repo="${tmp_root}/no-version-repo"
  mkdir -p -- "${no_ver_repo}/bench/kernels" "${no_ver_repo}/bench/gpu"
  cp -- "${good_repo}/bench/gpu/Cargo.toml" "${no_ver_repo}/bench/gpu/Cargo.toml"
  cat > "${no_ver_repo}/bench/kernels/bad.ptx" <<'EOF'
.target sm_89
.address_size 64
.visible .entry dot_lane() { ret; }
EOF
  assert_fail "PTX missing .version" check_repo "$no_ver_repo"

  # 4. Missing .target directive
  local no_tgt_repo="${tmp_root}/no-target-repo"
  mkdir -p -- "${no_tgt_repo}/bench/kernels" "${no_tgt_repo}/bench/gpu"
  cp -- "${good_repo}/bench/gpu/Cargo.toml" "${no_tgt_repo}/bench/gpu/Cargo.toml"
  cat > "${no_tgt_repo}/bench/kernels/bad.ptx" <<'EOF'
.version 8.0
.address_size 64
.visible .entry dot_lane() { ret; }
EOF
  assert_fail "PTX missing .target" check_repo "$no_tgt_repo"

  # 5. Missing .address_size directive
  local no_addr_repo="${tmp_root}/no-addr-repo"
  mkdir -p -- "${no_addr_repo}/bench/kernels" "${no_addr_repo}/bench/gpu"
  cp -- "${good_repo}/bench/gpu/Cargo.toml" "${no_addr_repo}/bench/gpu/Cargo.toml"
  cat > "${no_addr_repo}/bench/kernels/bad.ptx" <<'EOF'
.version 8.0
.target sm_89
.visible .entry dot_lane() { ret; }
EOF
  assert_fail "PTX missing .address_size" check_repo "$no_addr_repo"

  # 6. Missing .entry declaration
  local no_entry_repo="${tmp_root}/no-entry-repo"
  mkdir -p -- "${no_entry_repo}/bench/kernels" "${no_entry_repo}/bench/gpu"
  cp -- "${good_repo}/bench/gpu/Cargo.toml" "${no_entry_repo}/bench/gpu/Cargo.toml"
  cat > "${no_entry_repo}/bench/kernels/bad.ptx" <<'EOF'
.version 8.0
.target sm_89
.address_size 64
// .entry commented_out()
EOF
  assert_fail "PTX missing .entry" check_repo "$no_entry_repo"

  # 7. Missing bench/gpu/Cargo.toml
  local no_cargo_repo="${tmp_root}/no-cargo-repo"
  mkdir -p -- "${no_cargo_repo}/bench/kernels" "${no_cargo_repo}/bench/gpu"
  cp -- "${good_repo}/bench/kernels/sample.ptx" "${no_cargo_repo}/bench/kernels/sample.ptx"
  assert_fail "missing bench/gpu/Cargo.toml" check_repo "$no_cargo_repo"

  # 7b. PTX directives hidden inside /* ... */ block comments
  local block_comment_repo="${tmp_root}/block-comment-repo"
  mkdir -p -- "${block_comment_repo}/bench/kernels" "${block_comment_repo}/bench/gpu"
  cp -- "${good_repo}/bench/gpu/Cargo.toml" "${block_comment_repo}/bench/gpu/Cargo.toml"
  cat > "${block_comment_repo}/bench/kernels/commented.ptx" <<'EOF'
/*
.version 8.0
.target sm_89
.address_size 64
.visible .entry dot_lane() { ret; }
*/
EOF
  assert_fail "PTX directives hidden in block comments" check_repo "$block_comment_repo"

  # 7b2. Unterminated /* block comment in PTX file
  local unterm_comment_repo="${tmp_root}/unterm-comment-repo"
  mkdir -p -- "${unterm_comment_repo}/bench/kernels" "${unterm_comment_repo}/bench/gpu"
  cp -- "${good_repo}/bench/gpu/Cargo.toml" "${unterm_comment_repo}/bench/gpu/Cargo.toml"
  cat > "${unterm_comment_repo}/bench/kernels/unterm.ptx" <<'EOF'
.version 8.0
.target sm_89
.address_size 64
.visible .entry dot_lane() { ret; }
/* unterminated comment
EOF
  assert_fail "PTX unterminated block comment" check_repo "$unterm_comment_repo"

  # 7b3. Empty repo_root argument must fail closed
  assert_fail "empty repo_root argument" check_repo ""

  # 7c. Broken, circular, and valid-target symlinks in bench/kernels and bench/gpu
  local broken_sym_repo="${tmp_root}/broken-sym-repo"
  mkdir -p -- "${broken_sym_repo}/bench/kernels" "${broken_sym_repo}/bench/gpu"
  cp -- "${good_repo}/bench/gpu/Cargo.toml" "${broken_sym_repo}/bench/gpu/Cargo.toml"
  cp -- "${good_repo}/bench/kernels/sample.ptx" "${broken_sym_repo}/bench/kernels/sample.ptx"
  ln -s -- "/nonexistent/missing.ptx" "${broken_sym_repo}/bench/kernels/broken.ptx"
  assert_fail "broken .ptx symlink alongside valid .ptx" check_repo "$broken_sym_repo"

  local loop_sym_repo="${tmp_root}/loop-sym-repo"
  mkdir -p -- "${loop_sym_repo}/bench/kernels" "${loop_sym_repo}/bench/gpu"
  cp -- "${good_repo}/bench/gpu/Cargo.toml" "${loop_sym_repo}/bench/gpu/Cargo.toml"
  cp -- "${good_repo}/bench/kernels/sample.ptx" "${loop_sym_repo}/bench/kernels/sample.ptx"
  ln -s -- "loop.ptx" "${loop_sym_repo}/bench/kernels/loop.ptx"
  assert_fail "circular .ptx symlink alongside valid .ptx" check_repo "$loop_sym_repo"

  local valid_sym_repo="${tmp_root}/valid-sym-repo"
  mkdir -p -- "${valid_sym_repo}/bench/kernels" "${valid_sym_repo}/bench/gpu"
  cp -- "${good_repo}/bench/gpu/Cargo.toml" "${valid_sym_repo}/bench/gpu/Cargo.toml"
  ln -s -- "${good_repo}/bench/kernels/sample.ptx" "${valid_sym_repo}/bench/kernels/link.ptx"
  assert_fail "valid-target .ptx symlink rejected" check_repo "$valid_sym_repo"

  local cargo_sym_repo="${tmp_root}/cargo-sym-repo"
  mkdir -p -- "${cargo_sym_repo}/bench/kernels" "${cargo_sym_repo}/bench/gpu"
  cp -- "${good_repo}/bench/kernels/sample.ptx" "${cargo_sym_repo}/bench/kernels/sample.ptx"
  ln -s -- "${good_repo}/bench/gpu/Cargo.toml" "${cargo_sym_repo}/bench/gpu/Cargo.toml"
  assert_fail "symlinked bench/gpu/Cargo.toml rejected" check_repo "$cargo_sym_repo"

  # 8. Valid receipt TSV (tested_not_proved + proved rows)
  local good_tsv="${tmp_root}/good.tsv"
  printf '%s\n92802c443\tsm_89\t12.6.85\tdot_lane\t0\tbit_exact\t8.7\t1.24\ttested_not_proved\t-\n92802c443\tsm_89\t12.6.85\tdot_group\t0\tbit_exact\t10.7\t1.03\tproved\tlean/prelude_proofs.lean#dot_group\n' \
    "$hdr" > "$good_tsv"
  assert_pass "valid receipt TSV" check_receipt "$good_tsv"

  # 9. Header-only receipt (0 data rows anti-vacuity)
  local hdr_only="${tmp_root}/header-only.tsv"
  printf '%s\n' "$hdr" > "$hdr_only"
  assert_fail "header-only receipt anti-vacuity" check_receipt "$hdr_only"

  # 10. Bad receipt header
  local bad_hdr="${tmp_root}/bad-header.tsv"
  printf 'commit\tgpu_arch\tptxas_version\tkernel_name\terror_flag\tsim_parity\tmedian_us\tspeedup_vs_cpu\tverification_status\tproof_ref\n92802c443\tsm_89\t12.6.85\tdot_lane\t0\tbit_exact\t8.7\t1.24\ttested_not_proved\t-\n' \
    > "$bad_hdr"
  assert_fail "bad receipt header" check_receipt "$bad_hdr"

  # 11. Bad commit_sha (too short / uppercase)
  local bad_sha_short="${tmp_root}/bad-sha-short.tsv"
  printf '%s\n92802c\tsm_89\t12.6.85\tdot_lane\t0\tbit_exact\t8.7\t1.24\ttested_not_proved\t-\n' \
    "$hdr" > "$bad_sha_short"
  assert_fail "commit_sha too short" check_receipt "$bad_sha_short"

  local bad_sha_upper="${tmp_root}/bad-sha-upper.tsv"
  printf '%s\n92802C443\tsm_89\t12.6.85\tdot_lane\t0\tbit_exact\t8.7\t1.24\ttested_not_proved\t-\n' \
    "$hdr" > "$bad_sha_upper"
  assert_fail "commit_sha uppercase" check_receipt "$bad_sha_upper"

  # 11b. Punctuation-only ptxas_version
  local bad_ptxas="${tmp_root}/bad-ptxas.tsv"
  printf '%s\n92802c443\tsm_89\t---\tdot_lane\t0\tbit_exact\t8.7\t1.24\ttested_not_proved\t-\n' \
    "$hdr" > "$bad_ptxas"
  assert_fail "punctuation-only ptxas_version" check_receipt "$bad_ptxas"

  # 12. error_flag != 0
  local bad_err="${tmp_root}/bad-err.tsv"
  printf '%s\n92802c443\tsm_89\t12.6.85\tdot_lane\t1\tbit_exact\t8.7\t1.24\ttested_not_proved\t-\n' \
    "$hdr" > "$bad_err"
  assert_fail "error_flag != 0" check_receipt "$bad_err"

  # 13. sim_parity != bit_exact
  local bad_parity="${tmp_root}/bad-parity.tsv"
  printf '%s\n92802c443\tsm_89\t12.6.85\tdot_lane\t0\tapprox\t8.7\t1.24\ttested_not_proved\t-\n' \
    "$hdr" > "$bad_parity"
  assert_fail "sim_parity != bit_exact" check_receipt "$bad_parity"

  # 14. Non-numeric / zero / negative / inf median_us and speedup_vs_cpu
  local bad_med_nan="${tmp_root}/bad-med-nan.tsv"
  printf '%s\n92802c443\tsm_89\t12.6.85\tdot_lane\t0\tbit_exact\tNaN\t1.24\ttested_not_proved\t-\n' \
    "$hdr" > "$bad_med_nan"
  assert_fail "non-numeric median_us" check_receipt "$bad_med_nan"

  local bad_med_zero="${tmp_root}/bad-med-zero.tsv"
  printf '%s\n92802c443\tsm_89\t12.6.85\tdot_lane\t0\tbit_exact\t0\t1.24\ttested_not_proved\t-\n' \
    "$hdr" > "$bad_med_zero"
  assert_fail "zero median_us" check_receipt "$bad_med_zero"

  local bad_med_neg="${tmp_root}/bad-med-neg.tsv"
  printf '%s\n92802c443\tsm_89\t12.6.85\tdot_lane\t0\tbit_exact\t-1.5\t1.24\ttested_not_proved\t-\n' \
    "$hdr" > "$bad_med_neg"
  assert_fail "negative median_us" check_receipt "$bad_med_neg"

  local bad_med_inf="${tmp_root}/bad-med-inf.tsv"
  printf '%s\n92802c443\tsm_89\t12.6.85\tdot_lane\t0\tbit_exact\t1e9999\t1.24\ttested_not_proved\t-\n' \
    "$hdr" > "$bad_med_inf"
  assert_fail "overflow inf median_us" check_receipt "$bad_med_inf"

  local bad_spd_zero="${tmp_root}/bad-spd-zero.tsv"
  printf '%s\n92802c443\tsm_89\t12.6.85\tdot_lane\t0\tbit_exact\t8.7\t0.0\ttested_not_proved\t-\n' \
    "$hdr" > "$bad_spd_zero"
  assert_fail "zero speedup_vs_cpu" check_receipt "$bad_spd_zero"

  local bad_spd_neg="${tmp_root}/bad-spd-neg.tsv"
  printf '%s\n92802c443\tsm_89\t12.6.85\tdot_lane\t0\tbit_exact\t8.7\t-0.5\ttested_not_proved\t-\n' \
    "$hdr" > "$bad_spd_neg"
  assert_fail "negative speedup_vs_cpu" check_receipt "$bad_spd_neg"

  # 15. False proved with proof_ref == -
  local bad_proved_dash="${tmp_root}/bad-proved-dash.tsv"
  printf '%s\n92802c443\tsm_89\t12.6.85\tdot_lane\t0\tbit_exact\t8.7\t1.24\tproved\t-\n' \
    "$hdr" > "$bad_proved_dash"
  assert_fail "false proved with proof_ref == -" check_receipt "$bad_proved_dash"

  # 16. tested_not_proved with non-dash proof_ref
  local bad_tnp_ref="${tmp_root}/bad-tnp-ref.tsv"
  printf '%s\n92802c443\tsm_89\t12.6.85\tdot_lane\t0\tbit_exact\t8.7\t1.24\ttested_not_proved\tlean/prelude_proofs.lean#x\n' \
    "$hdr" > "$bad_tnp_ref"
  assert_fail "tested_not_proved with non-dash proof_ref" check_receipt "$bad_tnp_ref"

  # 17. Duplicate (commit_sha, gpu_arch, kernel_name) row
  local dup_row="${tmp_root}/dup-row.tsv"
  printf '%s\n92802c443\tsm_89\t12.6.85\tdot_lane\t0\tbit_exact\t8.7\t1.24\ttested_not_proved\t-\n92802c443\tsm_89\t12.6.85\tdot_lane\t0\tbit_exact\t8.8\t1.23\ttested_not_proved\t-\n' \
    "$hdr" > "$dup_row"
  assert_fail "duplicate (commit_sha, gpu_arch, kernel_name) row" check_receipt "$dup_row"

  # 18. CRLF line endings
  local crlf_tsv="${tmp_root}/crlf.tsv"
  printf '%s\r\n92802c443\tsm_89\t12.6.85\tdot_lane\t0\tbit_exact\t8.7\t1.24\ttested_not_proved\t-\r\n' \
    "$hdr" > "$crlf_tsv"
  assert_fail "CRLF in receipt TSV" check_receipt "$crlf_tsv"

  # 19. Control character (ESC 0x1b) and NUL byte
  local ctrl_tsv="${tmp_root}/ctrl.tsv"
  printf '%s\n92802c443\tsm_89\t12.6.85\tdot_lane\033\t0\tbit_exact\t8.7\t1.24\ttested_not_proved\t-\n' \
    "$hdr" > "$ctrl_tsv"
  assert_fail "control character in receipt TSV" check_receipt "$ctrl_tsv"

  local nul_tsv="${tmp_root}/nul.tsv"
  printf '%s\n92802c443\tsm_89\t12.6.85\tdot_lane\t0\tbit_exact\t8.7\t1.24\ttested_not_proved\t-\000\n' \
    "$hdr" > "$nul_tsv"
  assert_fail "NUL byte in receipt TSV" check_receipt "$nul_tsv"

  # 20. '='-filename relative path safety (awk must not parse as var=val)
  local eq_dir="${tmp_root}/eq-case"
  mkdir -p -- "$eq_dir"
  cp -- "$good_tsv" "${eq_dir}/foo=bar.tsv"
  if ! (cd -- "$eq_dir" && AWK_BIN="$awk_impl" check_receipt "foo=bar.tsv" >/dev/null 2>&1); then
    printf 'SELF-TEST FAIL [%s] (expected pass): relative =-filename\n' "$awk_impl" >&2
    return 1
  fi
  passed=$((passed + 1))

  # 21. Dash-prefixed relative path and dash-prefixed TMPDIR safety
  local dash_dir="${tmp_root}/dash-case"
  mkdir -p -- "${dash_dir}/-tmpdir"
  cp -- "$good_tsv" "${dash_dir}/-receipt.tsv"
  if ! (cd -- "$dash_dir" && AWK_BIN="$awk_impl" check_receipt "-receipt.tsv" >/dev/null 2>&1); then
    printf 'SELF-TEST FAIL [%s] (expected pass): dash-prefixed filename\n' "$awk_impl" >&2
    return 1
  fi
  passed=$((passed + 1))

  # Verify BEGIN-only awk with < /dev/null and exit 0 never hangs
  if ! "$awk_impl" 'BEGIN { exit 0 }' < /dev/null; then
    printf 'SELF-TEST FAIL [%s]: BEGIN-only awk exit 0 check\n' "$awk_impl" >&2
    return 1
  fi
  passed=$((passed + 1))

  # 22. Reject invalid / non-awk / traversal AWK_BIN values
  assert_fail "reject empty AWK_BIN" validate_awk_bin ""
  assert_fail "reject builtin AWK_BIN (cd)" validate_awk_bin "cd"
  assert_fail "reject non-awk AWK_BIN (true)" validate_awk_bin "true"
  assert_fail "reject non-awk AWK_BIN (echo)" validate_awk_bin "echo"
  assert_fail "reject function AWK_BIN (cleanup)" validate_awk_bin "cleanup"
  assert_fail "reject relative AWK_BIN (./awk)" validate_awk_bin "./awk"
  assert_fail "reject traversal AWK_BIN (../usr/bin/awk)" validate_awk_bin "../usr/bin/awk"
  assert_fail "reject embedded .. AWK_BIN (/usr/bin/../bin/awk)" validate_awk_bin "/usr/bin/../bin/awk"

  printf 'verify-ptx-timing-receipts: self-test PASS (%d assertions with %s)\n' "$passed" "$awk_impl"
}

run_self_test() {
  local base_tmp="${TMPDIR:-/tmp}"
  validate_path_arg "TMPDIR" "$base_tmp"
  case "$base_tmp" in
    /*) ;;
    *) base_tmp="./$base_tmp" ;;
  esac
  if [ ! -d "$base_tmp" ]; then
    printf 'verify-ptx-timing-receipts: TMPDIR does not exist: %s\n' "$base_tmp" >&2
    return 1
  fi
  TMPDIR_WORK="$(mktemp -d -- "${base_tmp}/verify-ptx-timing-receipts.XXXXXX")"
  TMPDIR_WORK="$(cd -- "$TMPDIR_WORK" && pwd)"

  local awk_list=()
  if [ -n "${AWK_BIN_EXPLICIT:-}" ]; then
    validate_awk_bin "$AWK_BIN"
    awk_list+=("$RESOLVED_AWK_BIN")
  else
    local cand
    for cand in awk gawk mawk; do
      if validate_awk_bin "$cand" 2>/dev/null; then
        awk_list+=("$RESOLVED_AWK_BIN")
      fi
    done
  fi

  if [ "${#awk_list[@]}" -lt 1 ]; then
    printf 'verify-ptx-timing-receipts: no awk implementation found\n' >&2
    return 1
  fi

  local impl
  local impl_idx=0
  for impl in "${awk_list[@]}"; do
    impl_idx=$((impl_idx + 1))
    local impl_dir="${TMPDIR_WORK}/impl-${impl_idx}"
    mkdir -p -- "$impl_dir"
    run_self_test_for_awk "$impl" "$impl_dir"
  done

  # Dash-prefixed TMPDIR end-to-end check on a child invocation (only when not already nested)
  if [ -z "${VERIFY_PTX_NO_DASH_TMPDIR_RECURSE:-}" ]; then
    local dash_parent="${TMPDIR_WORK}/dash-parent"
    mkdir -p -- "${dash_parent}/-tmp-root"
    if ! (
      cd -- "$dash_parent" &&
      TMPDIR="-tmp-root" VERIFY_PTX_NO_DASH_TMPDIR_RECURSE=1 AWK_BIN="${awk_list[0]}" \
        bash -- "$SCRIPT_SELF_ABS" --self-test >/dev/null 2>&1
    ); then
      printf 'SELF-TEST FAIL: dash-prefixed TMPDIR invocation\n' >&2
      return 1
    fi
    printf 'verify-ptx-timing-receipts: self-test PASS (dash-prefixed TMPDIR verified)\n'
  fi
}

main() {
  local self_src="${BASH_SOURCE[0]:-$0}"
  case "$self_src" in
    /*) SCRIPT_SELF_ABS="$self_src" ;;
    */*) SCRIPT_SELF_ABS="$(cd -- "${self_src%/*}" && pwd)/${self_src##*/}" ;;
    *)
      if [ -f "${PWD}/${self_src}" ]; then
        SCRIPT_SELF_ABS="${PWD}/${self_src}"
      elif SCRIPT_SELF_ABS="$(type -P -- "$self_src" 2>/dev/null)" && [ -n "$SCRIPT_SELF_ABS" ]; then
        case "$SCRIPT_SELF_ABS" in
          /*) ;;
          */*) SCRIPT_SELF_ABS="$(cd -- "${SCRIPT_SELF_ABS%/*}" && pwd)/${SCRIPT_SELF_ABS##*/}" ;;
          *) SCRIPT_SELF_ABS="${PWD}/${SCRIPT_SELF_ABS}" ;;
        esac
      else
        SCRIPT_SELF_ABS="${PWD}/${self_src}"
      fi
      ;;
  esac

  if [ "$#" -lt 1 ]; then
    usage
  fi

  case "$1" in
    --check)
      if [ "$#" -eq 1 ]; then
        check_repo "."
      elif [ "$#" -eq 2 ]; then
        check_repo "$2"
      else
        usage
      fi
      ;;
    --check-receipt)
      if [ "$#" -ne 2 ]; then
        usage
      fi
      check_receipt "$2"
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
