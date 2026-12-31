#!/usr/bin/env bash
# Zero-Python static verifier for the standalone structured-CoT self-play
# pipeline crate (examples/cot-selfplay-pipeline).
#
# Usage:
#   scripts/verify-cot-selfplay-pipeline.sh --check [--] [DIR]
#   scripts/verify-cot-selfplay-pipeline.sh --self-test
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

usage() {
  printf 'usage: %s --self-test | --check [--] [DIR]\n' "$0" >&2
  return 2
}

# Prefix relative paths with ./ in-shell so awk never misinterprets leading
# '-' as an option or '=' as a variable assignment.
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
  created="$(mktemp -d -- "${tmp_base}/verify-cot-selfplay.XXXXXX")" || return 1
  created="$(cd -- "$created" && pwd)" || return 1
  printf -v "$outvar" '%s' "$created"
}

reject_symlink_components() {
  local root="$1"
  local relpath="$2"
  local label="$3"
  local cur="$root"
  local part=""
  local -a parts=()
  if [ -L "$root" ]; then
    printf 'verify-cot-selfplay-pipeline: %s: root directory must not be a symlink: %q\n' "$label" "$root" >&2
    return 1
  fi
  if [ -z "$relpath" ]; then
    return 0
  fi
  IFS='/' read -r -a parts <<< "$relpath"
  for part in "${parts[@]}"; do
    cur="${cur}/${part}"
    if [ -L "$cur" ]; then
      printf 'verify-cot-selfplay-pipeline: %s: symlink not allowed in path: %q\n' "$label" "$relpath" >&2
      return 1
    fi
  done
}

require_regular_nonempty_file() {
  local dir="$1"
  local rel="$2"
  local path="${dir}/${rel}"
  reject_symlink_components "$dir" "$rel" "$rel" || return 1
  if [ ! -f "$path" ] || [ ! -r "$path" ]; then
    printf 'verify-cot-selfplay-pipeline: missing or unreadable file: %q\n' "$path" >&2
    return 1
  fi
  if [ ! -s "$path" ]; then
    printf 'verify-cot-selfplay-pipeline: empty file (anti-vacuity): %q\n' "$path" >&2
    return 1
  fi
}

check_cargo_toml() {
  local file="$1"
  local awk_file=""
  awk_safe_path "$file" awk_file

  FNAME="Cargo.toml" awk '
  function fail(msg) {
    printf("verify-cot-selfplay-pipeline: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    aborted = 0
    section = ""
    has_package = 0
    has_name = 0
    has_edition = 0
    has_workspace = 0
  }
  {
    line = $0
    sub(/\r$/, "", line)
    if (line ~ /[\000-\010\013-\037\177]/) fail("control character not allowed")
    sub(/#.*$/, "", line)
    gsub(/^[[:space:]]+|[[:space:]]+$/, "", line)
    if (line == "") next

    if (line ~ /^\[[^][]+\]$/) {
      section = substr(line, 2, length(line) - 2)
      gsub(/^[[:space:]]+|[[:space:]]+$/, "", section)
      if (section == "package") has_package = 1
      if (section == "workspace") has_workspace = 1
      if (section ~ /(^|\.)(dependencies|dev-dependencies|build-dependencies)\./) {
        fail("subtable dependency not allowed: [" section "]")
      }
      next
    }

    if (section == "package") {
      if (line ~ /^name[[:space:]]*=[[:space:]]*"cot-selfplay-pipeline"$/) has_name = 1
      if (line ~ /^edition[[:space:]]*=[[:space:]]*"2021"$/) has_edition = 1
    }

    if (section ~ /(^|\.)(dependencies|dev-dependencies|build-dependencies)$/) {
      fail("third-party or external dependency forbidden in [" section "]: " line)
    }

    if (line ~ /^(dependencies|dev-dependencies|build-dependencies)[[:space:]]*=/) {
      fail("inline dependency table forbidden: " line)
    }

    if (section == "workspace" && line ~ /^members[[:space:]]*=/) {
      fail("standalone [workspace] must not declare external members")
    }
  }
  END {
    if (aborted) exit 1
    if (!has_package) {
      printf("verify-cot-selfplay-pipeline: %s: missing [package] section\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_name) {
      printf("verify-cot-selfplay-pipeline: %s: missing name = \"cot-selfplay-pipeline\"\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_edition) {
      printf("verify-cot-selfplay-pipeline: %s: missing edition = \"2021\"\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_workspace) {
      printf("verify-cot-selfplay-pipeline: %s: missing standalone [workspace] marker\n", fname) > "/dev/stderr"
      exit 1
    }
  }
  ' "$awk_file"
}

check_cargo_lock() {
  local file="$1"
  local awk_file=""
  awk_safe_path "$file" awk_file

  FNAME="Cargo.lock" awk '
  function fail(msg) {
    printf("verify-cot-selfplay-pipeline: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    aborted = 0
    pkg_count = 0
    seen_self = 0
    in_pkg = 0
  }
  {
    line = $0
    sub(/\r$/, "", line)
    if (line ~ /[\000-\010\013-\037\177]/) fail("control character not allowed")
    sub(/#.*$/, "", line)
    gsub(/^[[:space:]]+|[[:space:]]+$/, "", line)
    if (line == "") next

    if (line == "[[package]]") {
      pkg_count++
      in_pkg = 1
      if (pkg_count > 1) fail("Cargo.lock must contain only cot-selfplay-pipeline")
      next
    }
    if (in_pkg && line ~ /^name[[:space:]]*=/) {
      if (line == "name = \"cot-selfplay-pipeline\"") {
        seen_self = 1
      } else {
        fail("forbidden package in Cargo.lock: " line)
      }
      next
    }
    if (in_pkg && (line ~ /^dependencies[[:space:]]*=/ || line ~ /^source[[:space:]]*=/)) {
      fail("external dependency or registry source forbidden in Cargo.lock: " line)
    }
  }
  END {
    if (aborted) exit 1
    if (pkg_count != 1 || !seen_self) {
      printf("verify-cot-selfplay-pipeline: %s: expected exactly one package entry for cot-selfplay-pipeline (found %d)\n", fname, pkg_count) > "/dev/stderr"
      exit 1
    }
  }
  ' "$awk_file"
}

check_rust_source() {
  local file="$1"
  local label="$2"
  local require_schema="$3"
  local awk_file=""
  awk_safe_path "$file" awk_file

  FNAME="$label" REQ_SCHEMA="$require_schema" awk '
  function fail(msg) {
    printf("verify-cot-selfplay-pipeline: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    req_schema = ENVIRON["REQ_SCHEMA"]
    aborted = 0
    has_forbid_unsafe = 0
    has_deny_docs = 0
    has_bottleneck = 0
    has_stride = 0
    has_why_step = 0
    has_step = 0
    has_target_rust = 0
    has_target_ptx = 0
    has_target_asm = 0
    has_target_rattle = 0
    has_target_lean = 0
    has_sealed_fn = 0
    has_mixture_fn = 0
    has_jsonl_fn = 0
  }
  {
    line = $0
    sub(/\r$/, "", line)
    if (line ~ /^[[:space:]]*#!\[forbid\(unsafe_code\)\][[:space:]]*$/) has_forbid_unsafe = 1
    if (line ~ /^[[:space:]]*#!\[deny\(missing_docs\)\][[:space:]]*$/) has_deny_docs = 1

    if (req_schema == "1") {
      if (line ~ /^[[:space:]]*pub[[:space:]]+bottleneck[[:space:]]*:[[:space:]]*String/) has_bottleneck = 1
      if (line ~ /^[[:space:]]*pub[[:space:]]+stride_or_reuse[[:space:]]*:[[:space:]]*String/) has_stride = 1
      if (line ~ /^[[:space:]]*pub[[:space:]]+why_step[[:space:]]*:[[:space:]]*String/) has_why_step = 1
      if (line ~ /^[[:space:]]*pub[[:space:]]+step[[:space:]]*:[[:space:]]*String/) has_step = 1
      if (line ~ /^[[:space:]]*Rust,/) has_target_rust = 1
      if (line ~ /^[[:space:]]*Ptx,/) has_target_ptx = 1
      if (line ~ /^[[:space:]]*Asm,/) has_target_asm = 1
      if (line ~ /^[[:space:]]*Rattle,/) has_target_rattle = 1
      if (line ~ /^[[:space:]]*Lean,/) has_target_lean = 1
      if (line ~ /^[[:space:]]*pub[[:space:]]+fn[[:space:]]+check_sealed_split[[:space:]]*\(/) has_sealed_fn = 1
      if (line ~ /^[[:space:]]*pub[[:space:]]+fn[[:space:]]+build_sft_mixture[[:space:]]*\(/) has_mixture_fn = 1
      if (line ~ /^[[:space:]]*pub[[:space:]]+fn[[:space:]]+render_jsonl[[:space:]]*\(/) has_jsonl_fn = 1
    }
  }
  END {
    if (aborted) exit 1
    if (!has_forbid_unsafe) {
      printf("verify-cot-selfplay-pipeline: %s: missing #![forbid(unsafe_code)]\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_deny_docs) {
      printf("verify-cot-selfplay-pipeline: %s: missing #![deny(missing_docs)]\n", fname) > "/dev/stderr"
      exit 1
    }
    if (req_schema == "1") {
      if (!has_bottleneck) { printf("verify-cot-selfplay-pipeline: %s: missing required CoT slot `bottleneck`\n", fname) > "/dev/stderr"; exit 1 }
      if (!has_stride) { printf("verify-cot-selfplay-pipeline: %s: missing required CoT slot `stride_or_reuse`\n", fname) > "/dev/stderr"; exit 1 }
      if (!has_why_step) { printf("verify-cot-selfplay-pipeline: %s: missing required CoT slot `why_step`\n", fname) > "/dev/stderr"; exit 1 }
      if (!has_step) { printf("verify-cot-selfplay-pipeline: %s: missing required CoT slot `step`\n", fname) > "/dev/stderr"; exit 1 }
      if (!has_target_rust || !has_target_ptx || !has_target_asm || !has_target_rattle || !has_target_lean) {
        printf("verify-cot-selfplay-pipeline: %s: missing one or more LowerTarget variants (Rust/Ptx/Asm/Rattle/Lean)\n", fname) > "/dev/stderr"
        exit 1
      }
      if (!has_sealed_fn) { printf("verify-cot-selfplay-pipeline: %s: missing pub fn check_sealed_split\n", fname) > "/dev/stderr"; exit 1 }
      if (!has_mixture_fn) { printf("verify-cot-selfplay-pipeline: %s: missing pub fn build_sft_mixture\n", fname) > "/dev/stderr"; exit 1 }
      if (!has_jsonl_fn) { printf("verify-cot-selfplay-pipeline: %s: missing pub fn render_jsonl\n", fname) > "/dev/stderr"; exit 1 }
    }
  }
  ' "$awk_file"
}

check_readme() {
  local file="$1"
  local awk_file=""
  awk_safe_path "$file" awk_file

  FNAME="README.md" awk '
  BEGIN {
    fname = ENVIRON["FNAME"]
    aborted = 0
    has_bottleneck = 0
    has_stride = 0
    has_why = 0
    has_step = 0
    has_80_20 = 0
  }
  {
    if ($0 ~ /bottleneck/) has_bottleneck = 1
    if ($0 ~ /stride_or_reuse/) has_stride = 1
    if ($0 ~ /why_step/) has_why = 1
    if ($0 ~ /`step`/) has_step = 1
    if ($0 ~ /80\/20/) has_80_20 = 1
  }
  END {
    if (aborted) exit 1
    if (!has_bottleneck || !has_stride || !has_why || !has_step || !has_80_20) {
      printf("verify-cot-selfplay-pipeline: %s: missing required documentation of 4 CoT slots or 80/20 mixture\n", fname) > "/dev/stderr"
      exit 1
    }
  }
  ' "$awk_file"
}

run_check() {
  local dir="$1"
  if [ -z "$dir" ]; then
    printf 'verify-cot-selfplay-pipeline: empty target directory\n' >&2
    return 1
  fi
  if [ -L "$dir" ] || [ ! -d "$dir" ]; then
    printf 'verify-cot-selfplay-pipeline: target is not a real directory: %q\n' "$dir" >&2
    return 1
  fi

  # Anti-vacuity: directory must contain non-empty required files.
  local rel=""
  for rel in Cargo.toml Cargo.lock README.md src/lib.rs src/main.rs; do
    require_regular_nonempty_file "$dir" "$rel" || return 1
  done

  check_cargo_toml "${dir}/Cargo.toml" || return 1
  check_cargo_lock "${dir}/Cargo.lock" || return 1
  check_rust_source "${dir}/src/lib.rs" "src/lib.rs" "1" || return 1
  check_rust_source "${dir}/src/main.rs" "src/main.rs" "0" || return 1
  check_readme "${dir}/README.md" || return 1

  printf 'verify-cot-selfplay-pipeline: PASS (%s)\n' "$dir"
}

expect_fail() {
  local label="$1"
  shift
  if "$@" >/dev/null 2>&1; then
    printf 'verify-cot-selfplay-pipeline: self-test FAIL: expected failure for %s\n' "$label" >&2
    return 1
  fi
}

run_self_test() {
  local src_dir="examples/cot-selfplay-pipeline"
  if [ ! -d "$src_dir" ]; then
    printf 'verify-cot-selfplay-pipeline: self-test requires %s\n' "$src_dir" >&2
    return 1
  fi

  make_work_dir TMPDIR_WORK || return 1

  local good="${TMPDIR_WORK}/good"
  cp -R -- "$src_dir" "$good"
  run_check "$good" >/dev/null || {
    printf 'verify-cot-selfplay-pipeline: self-test FAIL: positive control failed\n' >&2
    return 1
  }

  # 1. Missing schema slot (stride_or_reuse)
  local bad_slot="${TMPDIR_WORK}/bad-slot"
  cp -R -- "$good" "$bad_slot"
  local lib_in=""
  awk_safe_path "${bad_slot}/src/lib.rs" lib_in
  awk '!/pub[[:space:]]+stride_or_reuse[[:space:]]*:/' "$lib_in" > "${bad_slot}/src/lib.rs.new"
  mv -- "${bad_slot}/src/lib.rs.new" "${bad_slot}/src/lib.rs"
  expect_fail "missing schema slot" run_check "$bad_slot"

  # 2. Forbidden dependency in Cargo.toml
  local bad_dep="${TMPDIR_WORK}/bad-dep"
  cp -R -- "$good" "$bad_dep"
  printf 'serde = "1.0"\n' >> "${bad_dep}/Cargo.toml"
  expect_fail "forbidden Cargo.toml dependency" run_check "$bad_dep"

  # 3. Forbidden package in Cargo.lock
  local bad_lock="${TMPDIR_WORK}/bad-lock"
  cp -R -- "$good" "$bad_lock"
  printf '\n[[package]]\nname = "serde"\nversion = "1.0.0"\n' >> "${bad_lock}/Cargo.lock"
  expect_fail "forbidden Cargo.lock package" run_check "$bad_lock"

  # 4. Missing #![forbid(unsafe_code)]
  local bad_unsafe="${TMPDIR_WORK}/bad-unsafe"
  cp -R -- "$good" "$bad_unsafe"
  awk_safe_path "${bad_unsafe}/src/lib.rs" lib_in
  awk '!/#!\[forbid\(unsafe_code\)\]/' "$lib_in" > "${bad_unsafe}/src/lib.rs.new"
  mv -- "${bad_unsafe}/src/lib.rs.new" "${bad_unsafe}/src/lib.rs"
  expect_fail "missing #![forbid(unsafe_code)]" run_check "$bad_unsafe"

  # 5. Empty directory (anti-vacuity)
  local empty_dir="${TMPDIR_WORK}/empty-dir"
  mkdir -p -- "$empty_dir"
  expect_fail "empty directory anti-vacuity" run_check "$empty_dir"

  # 6. Dash-prefixed TMPDIR (exercising make_work_dir) and dash-prefixed target directory
  local dash_tmp="${TMPDIR_WORK}/-dash-tmp"
  mkdir -p -- "$dash_tmp"
  local dash_copy="${dash_tmp}/-dash-crate"
  cp -R -- "$good" "$dash_copy"
  (
    cd -- "$TMPDIR_WORK"
    local dash_work=""
    TMPDIR="-dash-tmp" make_work_dir dash_work
    test -d "$dash_work"
    rm -rf -- "${dash_work:?}"
    TMPDIR="-dash-tmp" run_check "-dash-tmp/-dash-crate" >/dev/null
  ) || {
    printf 'verify-cot-selfplay-pipeline: self-test FAIL: dash-prefixed TMPDIR/path check failed\n' >&2
    return 1
  }

  printf 'verify-cot-selfplay-pipeline: self-test PASS (7/7 cases)\n'
}

main() {
  local mode=""
  local target_dir="examples/cot-selfplay-pipeline"
  local saw_target=0

  if [ "$#" -eq 0 ]; then
    usage
  fi

  while [ "$#" -gt 0 ]; do
    case "$1" in
      --self-test)
        if [ -n "$mode" ]; then usage; fi
        mode="self-test"
        shift
        ;;
      --check)
        if [ -n "$mode" ]; then usage; fi
        mode="check"
        shift
        if [ "$#" -gt 0 ]; then
          if [ "$1" = "--" ]; then
            shift
            if [ "$#" -ne 1 ]; then usage; fi
            target_dir="$1"
            saw_target=1
            shift
          elif [[ "$1" =~ ^- ]]; then
            usage
          else
            target_dir="$1"
            saw_target=1
            shift
          fi
        fi
        ;;
      *)
        usage
        ;;
    esac
  done

  if [ "$mode" = "self-test" ]; then
    if [ "$saw_target" -ne 0 ]; then usage; fi
    run_self_test
  elif [ "$mode" = "check" ]; then
    run_check "$target_dir"
  else
    usage
  fi
}

main "$@"
