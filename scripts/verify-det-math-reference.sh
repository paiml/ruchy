#!/usr/bin/env bash
# Zero-Python structural verifier for examples/det-math-reference (Refs #674, #441).
#
# Usage:
#   scripts/verify-det-math-reference.sh --self-test
#   scripts/verify-det-math-reference.sh --check [DIR]
set -euo pipefail
export LC_ALL=C

TMPDIR_WORK=""

cleanup() {
  if [ -n "${TMPDIR_WORK:-}" ]; then
    rm -rf -- "${TMPDIR_WORK:?}"
  fi
}
trap 'cleanup' EXIT

usage() {
  printf 'usage: %s --self-test | --check [DIR]\n' "$0" >&2
  return 2
}

to_awk_path() {
  local p="$1"
  case "$p" in
    /*) printf '%s' "$p" ;;
    *) printf './%s' "$p" ;;
  esac
}

require_nonempty_file() {
  local path="$1"
  if [ ! -f "$path" ]; then
    printf 'verify-det-math-reference: missing required file: %q\n' "$path" >&2
    return 1
  fi
  if [ ! -s "$path" ]; then
    printf 'verify-det-math-reference: empty required file (anti-vacuity): %q\n' "$path" >&2
    return 1
  fi
}

check_cargo_toml() {
  local path="$1"
  local awk_path
  awk_path="$(to_awk_path "$path")"

  FNAME="$path" awk '
  function fail(msg) {
    printf("verify-det-math-reference: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    aborted = 0
    section = ""
    has_workspace = 0
    has_name = 0
    has_edition = 0
  }
  {
    line = $0
    sub(/\r$/, "", line)
    if (line ~ /^[[:space:]]*#/ || line ~ /^[[:space:]]*$/) next
    if (line ~ /^[[:space:]]*\[/) {
      sub(/^[[:space:]]+/, "", line)
      sub(/[[:space:]]*(#.*)?$/, "", line)
      section = line
      if (section == "[workspace]") has_workspace = 1
      next
    }
    if (section ~ /^\[(dev-|build-)?dependencies(\..*)?\]$/ || section ~ /^\[target\..*\.(dev-|build-)?dependencies(\..*)?\]$/) {
      fail("forbidden dependency entry in " section ": " line)
    }
    if (section == "[package]") {
      if (line ~ /^[[:space:]]*name[[:space:]]*=[[:space:]]*"det-math-reference"[[:space:]]*(#.*)?$/) {
        has_name = 1
      }
      if (line ~ /^[[:space:]]*edition[[:space:]]*=[[:space:]]*"2021"[[:space:]]*(#.*)?$/) {
        has_edition = 1
      }
    }
  }
  END {
    if (aborted) exit 1
    if (!has_workspace) {
      printf("verify-det-math-reference: %s: missing standalone [workspace] section\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_name) {
      printf("verify-det-math-reference: %s: missing package name = \"det-math-reference\"\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_edition) {
      printf("verify-det-math-reference: %s: missing edition = \"2021\"\n", fname) > "/dev/stderr"
      exit 1
    }
  }
  ' "$awk_path"
}

check_cargo_lock() {
  local path="$1"
  local awk_path
  awk_path="$(to_awk_path "$path")"

  FNAME="$path" awk '
  function fail(msg) {
    printf("verify-det-math-reference: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    aborted = 0
    in_pkg = 0
    pkg_count = 0
    saw_self = 0
  }
  {
    line = $0
    sub(/\r$/, "", line)
    if (line ~ /^[[:space:]]*\[\[package\]\][[:space:]]*$/) {
      in_pkg = 1
      pkg_count++
      next
    }
    if (line ~ /^[[:space:]]*\[/) {
      in_pkg = 0
      next
    }
    if (in_pkg && line ~ /^[[:space:]]*name[[:space:]]*=/) {
      if (line ~ /^[[:space:]]*name[[:space:]]*=[[:space:]]*"det-math-reference"[[:space:]]*$/) {
        saw_self++
      } else {
        fail("forbidden third-party package in Cargo.lock: " line)
      }
    }
    if (in_pkg && line ~ /^[[:space:]]*dependencies[[:space:]]*=/) {
      fail("dependencies array not allowed in zero-dep Cargo.lock")
    }
  }
  END {
    if (aborted) exit 1
    if (pkg_count != 1 || saw_self != 1) {
      printf("verify-det-math-reference: %s: expected exactly 1 package (det-math-reference), found pkg_count=%d saw_self=%d\n", fname, pkg_count, saw_self) > "/dev/stderr"
      exit 1
    }
  }
  ' "$awk_path"
}

check_rust_safety_attrs() {
  local path="$1"
  local awk_path
  awk_path="$(to_awk_path "$path")"

  FNAME="$path" awk '
  function fail(msg) {
    printf("verify-det-math-reference: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    aborted = 0
    has_forbid_unsafe = 0
    has_deny_docs = 0
  }
  {
    line = $0
    sub(/\r$/, "", line)
    if (line ~ /^[[:space:]]*\/\//) next
    if (line ~ /^[[:space:]]*#!\[forbid\(unsafe_code\)\][[:space:]]*$/) {
      has_forbid_unsafe = 1
      next
    }
    if (line ~ /^[[:space:]]*#!\[deny\(missing_docs\)\][[:space:]]*$/) {
      has_deny_docs = 1
      next
    }
    if (line ~ /(^|[^A-Za-z0-9_])unsafe([^A-Za-z0-9_]|$)/) {
      fail("forbidden unsafe token outside #![forbid(unsafe_code)]")
    }
  }
  END {
    if (aborted) exit 1
    if (!has_forbid_unsafe) {
      printf("verify-det-math-reference: %s: missing #![forbid(unsafe_code)]\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_deny_docs) {
      printf("verify-det-math-reference: %s: missing #![deny(missing_docs)]\n", fname) > "/dev/stderr"
      exit 1
    }
  }
  ' "$awk_path"
}

check_lib_exports() {
  local path="$1"
  local awk_path
  awk_path="$(to_awk_path "$path")"

  local required_csv="sigmoid,lerp,smoothstep,tanh,exp,ln,f64_to_bits,f64_from_bits,ieee_sign_bit,ieee_biased_exponent,ieee_mantissa,shl_u64,shr_u64,mask_u64,verify_all"

  FNAME="$path" REQUIRED_FNS="$required_csv" awk '
  function fail(msg) {
    printf("verify-det-math-reference: %s: %s\n", fname, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    aborted = 0
    n_req = split(ENVIRON["REQUIRED_FNS"], req, ",")
    for (i = 1; i <= n_req; i++) {
      found[req[i]] = 0
    }
  }
  {
    line = $0
    sub(/\r$/, "", line)
    if (line ~ /^[[:space:]]*\/\//) next
    for (i = 1; i <= n_req; i++) {
      fn_name = req[i]
      if (index(line, "pub fn " fn_name "(") > 0) {
        found[fn_name] = 1
      }
    }
  }
  END {
    if (aborted) exit 1
    for (i = 1; i <= n_req; i++) {
      fn_name = req[i]
      if (!found[fn_name]) {
        fail("missing required public function: pub fn " fn_name "(")
      }
    }
  }
  ' "$awk_path"
}

check_readme() {
  local path="$1"
  local awk_path
  awk_path="$(to_awk_path "$path")"

  FNAME="$path" awk '
  BEGIN {
    fname = ENVIRON["FNAME"]
    has_674 = 0
    has_441 = 0
    has_to_bits = 0
    has_verify = 0
  }
  {
    if (index($0, "#674") > 0) has_674 = 1
    if (index($0, "#441") > 0) has_441 = 1
    if (index($0, "f64::to_bits") > 0) has_to_bits = 1
    if (index($0, "verify_all") > 0) has_verify = 1
  }
  END {
    if (!has_674 || !has_441 || !has_to_bits || !has_verify) {
      printf("verify-det-math-reference: %s: README missing required documentation (#674, #441, f64::to_bits, verify_all)\n", fname) > "/dev/stderr"
      exit 1
    }
  }
  ' "$awk_path"
}

run_check() {
  local dir="$1"

  if [[ "$dir" == *$'\n'* ]] || [ -z "$dir" ]; then
    printf 'verify-det-math-reference: invalid directory argument: %q\n' "$dir" >&2
    return 1
  fi
  if [ ! -d "$dir" ]; then
    printf 'verify-det-math-reference: directory does not exist: %q\n' "$dir" >&2
    return 1
  fi

  local file_count=0
  local f
  for f in "$dir/Cargo.toml" "$dir/Cargo.lock" "$dir/README.md" "$dir/src/lib.rs" "$dir/src/main.rs"; do
    require_nonempty_file "$f" || return 1
    file_count=$((file_count + 1))
  done
  if [ "$file_count" -ne 5 ]; then
    printf 'verify-det-math-reference: anti-vacuity check failed (file_count=%d)\n' "$file_count" >&2
    return 1
  fi

  check_cargo_toml "$dir/Cargo.toml" || return 1
  check_cargo_lock "$dir/Cargo.lock" || return 1
  check_rust_safety_attrs "$dir/src/lib.rs" || return 1
  check_rust_safety_attrs "$dir/src/main.rs" || return 1
  check_lib_exports "$dir/src/lib.rs" || return 1
  check_readme "$dir/README.md" || return 1

  printf 'verify-det-math-reference: OK (%s: %d files verified)\n' "$dir" "$file_count"
}

make_fixture_copy() {
  local src="$1"
  local dst="$2"
  mkdir -p -- "$dst/src"
  cp -- "$src/Cargo.toml" "$dst/Cargo.toml"
  cp -- "$src/Cargo.lock" "$dst/Cargo.lock"
  cp -- "$src/README.md" "$dst/README.md"
  cp -- "$src/src/lib.rs" "$dst/src/lib.rs"
  cp -- "$src/src/main.rs" "$dst/src/main.rs"
}

expect_fail() {
  local label="$1"
  local dir="$2"
  if run_check "$dir" >/dev/null 2>&1; then
    printf 'verify-det-math-reference: self-test FAILED (expected rejection for %s)\n' "$label" >&2
    return 1
  fi
}

run_self_test() {
  local repo_root
  repo_root="$(cd -- "$(dirname -- "$0")/.." && pwd)"
  local src_crate="$repo_root/examples/det-math-reference"

  TMPDIR_WORK="$(mktemp -d "${TMPDIR:-/tmp}/verify-det-math-ref.XXXXXX")"

  # 1. Clean copy must pass
  local clean_dir="$TMPDIR_WORK/clean"
  make_fixture_copy "$src_crate" "$clean_dir"
  run_check "$clean_dir" >/dev/null

  # 2. Missing required function must fail
  local missing_fn_dir="$TMPDIR_WORK/missing-fn"
  make_fixture_copy "$src_crate" "$missing_fn_dir"
  awk 'index($0, "pub fn sigmoid(") == 0 { print }' "$(to_awk_path "$missing_fn_dir/src/lib.rs")" > "$missing_fn_dir/src/lib.rs.tmp"
  mv -- "$missing_fn_dir/src/lib.rs.tmp" "$missing_fn_dir/src/lib.rs"
  expect_fail "missing pub fn sigmoid" "$missing_fn_dir"

  # 3. Forbidden dependency in Cargo.toml must fail
  local bad_toml_dir="$TMPDIR_WORK/bad-toml"
  make_fixture_copy "$src_crate" "$bad_toml_dir"
  printf '\n[dependencies]\nserde = "1"\n' >> "$bad_toml_dir/Cargo.toml"
  expect_fail "forbidden Cargo.toml dependency" "$bad_toml_dir"

  # 4. Forbidden package in Cargo.lock must fail
  local bad_lock_dir="$TMPDIR_WORK/bad-lock"
  make_fixture_copy "$src_crate" "$bad_lock_dir"
  printf '\n[[package]]\nname = "evil-dep"\nversion = "0.1.0"\n' >> "$bad_lock_dir/Cargo.lock"
  expect_fail "forbidden Cargo.lock package" "$bad_lock_dir"

  # 5. Missing #![forbid(unsafe_code)] must fail
  local no_forbid_dir="$TMPDIR_WORK/no-forbid"
  make_fixture_copy "$src_crate" "$no_forbid_dir"
  awk 'index($0, "#![forbid(unsafe_code)]") == 0 { print }' "$(to_awk_path "$no_forbid_dir/src/lib.rs")" > "$no_forbid_dir/src/lib.rs.tmp"
  mv -- "$no_forbid_dir/src/lib.rs.tmp" "$no_forbid_dir/src/lib.rs"
  expect_fail "missing #![forbid(unsafe_code)]" "$no_forbid_dir"

  # 6. Empty directory (anti-vacuity) must fail
  local empty_dir="$TMPDIR_WORK/empty"
  mkdir -p -- "$empty_dir"
  expect_fail "empty directory anti-vacuity" "$empty_dir"

  # 7. Dash-prefixed TMPDIR and dash-prefixed relative directory must work safely
  local dash_root="$TMPDIR_WORK/-dash-tmp"
  mkdir -p -- "$dash_root"
  local dash_crate="$dash_root/-crate"
  make_fixture_copy "$src_crate" "$dash_crate"
  (
    cd -- "$dash_root"
    TMPDIR="$dash_root" run_check "-crate" >/dev/null
  )

  printf 'verify-det-math-reference: self-test PASS (7/7 scenarios)\n'
}

main() {
  if [ "$#" -lt 1 ]; then
    usage
  fi
  local mode="$1"
  shift
  case "$mode" in
    --self-test)
      if [ "$#" -ne 0 ]; then
        usage
      fi
      run_self_test
      ;;
    --check)
      local target="examples/det-math-reference"
      if [ "$#" -eq 1 ]; then
        target="$1"
      elif [ "$#" -gt 1 ]; then
        usage
      fi
      run_check "$target"
      ;;
    *)
      usage
      ;;
  esac
}

main "$@"
