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

to_safe_path() {
  local p="$1"
  case "$p" in
    /*) printf '%s' "$p" ;;
    *) printf './%s' "$p" ;;
  esac
}

make_work_dir() {
  local base="${TMPDIR:-/tmp}"
  if [[ "$base" == *$'\n'* ]] || [ -z "$base" ]; then
    printf 'verify-det-math-reference: invalid TMPDIR\n' >&2
    return 1
  fi
  base="$(to_safe_path "$base")"
  mktemp -d -- "${base}/verify-det-math-ref.XXXXXX"
}

require_regular_nonempty_file() {
  local path="$1"
  if [ -L "$path" ]; then
    printf 'verify-det-math-reference: symlink not allowed: %q\n' "$path" >&2
    return 1
  fi
  if [ ! -f "$path" ]; then
    printf 'verify-det-math-reference: missing required file: %q\n' "$path" >&2
    return 1
  fi
  if [ ! -s "$path" ]; then
    printf 'verify-det-math-reference: empty required file (anti-vacuity): %q\n' "$path" >&2
    return 1
  fi
}

check_no_symlinks_or_extra_rs() {
  local dir="$1"
  local safe_dir
  safe_dir="$(to_safe_path "$dir")"

  if [ -L "$safe_dir" ] || [ -L "$safe_dir/src" ]; then
    printf 'verify-det-math-reference: directory symlink not allowed: %q\n' "$dir" >&2
    return 1
  fi

  local found_links
  found_links="$(find "$safe_dir" -type l)"
  if [ -n "$found_links" ]; then
    printf 'verify-det-math-reference: symlinks not allowed inside crate: %s\n' "$found_links" >&2
    return 1
  fi

  if [ -e "$safe_dir/build.rs" ]; then
    printf 'verify-det-math-reference: build.rs not allowed in zero-dep reference crate\n' >&2
    return 1
  fi

  local rs_files
  rs_files="$(find "$safe_dir" -type f -name '*.rs' | LC_ALL=C sort)"
  local expected_rs
  expected_rs="$(printf '%s/src/lib.rs\n%s/src/main.rs' "$safe_dir" "$safe_dir")"
  if [ "$rs_files" != "$expected_rs" ]; then
    printf 'verify-det-math-reference: unexpected Rust source files (only src/lib.rs and src/main.rs allowed)\n' >&2
    return 1
  fi
}

check_cargo_toml() {
  local path="$1"
  local safe_path
  safe_path="$(to_safe_path "$path")"

  # Strict allowlist: only [workspace] (empty) and [package] with scalar metadata.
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
      if (line ~ /^[[:space:]]*\[workspace\][[:space:]]*(#.*)?$/) {
        section = "workspace"
        has_workspace = 1
        next
      }
      if (line ~ /^[[:space:]]*\[package\][[:space:]]*(#.*)?$/) {
        section = "package"
        next
      }
      fail("disallowed TOML section (only [workspace] and [package] allowed): " line)
    }
    if (section != "package") {
      fail("keys only allowed under [package] (disallowed in [" section "]): " line)
    }
    if (line ~ /^[[:space:]]*name[[:space:]]*=[[:space:]]*"det-math-reference"[[:space:]]*(#.*)?$/) {
      has_name = 1
      next
    }
    if (line ~ /^[[:space:]]*edition[[:space:]]*=[[:space:]]*"2021"[[:space:]]*(#.*)?$/) {
      has_edition = 1
      next
    }
    if (line ~ /^[[:space:]]*(version|description|license|repository|rust-version)[[:space:]]*=[[:space:]]*"[^"\[\]{}]*"[[:space:]]*(#.*)?$/) {
      next
    }
    if (line ~ /^[[:space:]]*publish[[:space:]]*=[[:space:]]*(true|false)[[:space:]]*(#.*)?$/) {
      next
    }
    fail("disallowed key or value in Cargo.toml: " line)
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
  ' "$safe_path"
}

check_cargo_lock() {
  local path="$1"
  local safe_path
  safe_path="$(to_safe_path "$path")"

  # Strict allowlist: only version header and a single [[package]] for det-math-reference.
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
    saw_version = 0
  }
  {
    line = $0
    sub(/\r$/, "", line)
    if (line ~ /^[[:space:]]*#/ || line ~ /^[[:space:]]*$/) next
    if (line ~ /^version = [0-9]+$/) {
      if (in_pkg) fail("unexpected lockfile version inside [[package]]")
      saw_version = 1
      next
    }
    if (line == "[[package]]") {
      in_pkg = 1
      pkg_count++
      if (pkg_count > 1) fail("multiple [[package]] entries not allowed in zero-dep Cargo.lock")
      next
    }
    if (in_pkg && line == "name = \"det-math-reference\"") {
      saw_self++
      next
    }
    if (in_pkg && line ~ /^version = "[0-9]+\.[0-9]+\.[0-9]+(-[A-Za-z0-9.]+)?"$/) {
      next
    }
    fail("disallowed line in zero-dep Cargo.lock: " line)
  }
  END {
    if (aborted) exit 1
    if (!saw_version || pkg_count != 1 || saw_self != 1) {
      printf("verify-det-math-reference: %s: expected lockfile version and 1 package (det-math-reference), found version=%d pkg_count=%d saw_self=%d\n", fname, saw_version, pkg_count, saw_self) > "/dev/stderr"
      exit 1
    }
  }
  ' "$safe_path"
}

check_rust_safety_attrs() {
  local path="$1"
  local safe_path
  safe_path="$(to_safe_path "$path")"

  # Strips /* ... */ block comments and // line comments, tracks brace depth so
  # #![forbid(unsafe_code)] and #![deny(missing_docs)] must appear at crate root.
  FNAME="$path" awk '
  function fail(msg) {
    printf("verify-det-math-reference: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  function strip_comments(s,    out, i, n, ch, nxt, in_str, esc) {
    out = ""
    i = 1
    n = length(s)
    in_str = 0
    esc = 0
    while (i <= n) {
      ch = substr(s, i, 1)
      nxt = (i < n) ? substr(s, i + 1, 1) : ""
      if (in_block > 0) {
        if (ch == "/" && nxt == "*") {
          in_block++
          i += 2
        } else if (ch == "*" && nxt == "/") {
          in_block--
          i += 2
        } else {
          i++
        }
      } else if (in_str) {
        out = out ch
        if (esc) {
          esc = 0
        } else if (ch == "\\") {
          esc = 1
        } else if (ch == "\"") {
          in_str = 0
        }
        i++
      } else {
        if (ch == "/" && nxt == "/") {
          break
        } else if (ch == "/" && nxt == "*") {
          in_block++
          i += 2
        } else if (ch == "\"") {
          in_str = 1
          out = out ch
          i++
        } else {
          out = out ch
          i++
        }
      }
    }
    return out
  }
  function count_braces(s,    i, n, ch, in_str, esc) {
    in_str = 0
    esc = 0
    n = length(s)
    for (i = 1; i <= n; i++) {
      ch = substr(s, i, 1)
      if (in_str) {
        if (esc) {
          esc = 0
        } else if (ch == "\\") {
          esc = 1
        } else if (ch == "\"") {
          in_str = 0
        }
      } else if (ch == "\"") {
        in_str = 1
      } else if (ch == "{") {
        depth++
      } else if (ch == "}") {
        depth--
      }
    }
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    aborted = 0
    in_block = 0
    depth = 0
    has_forbid_unsafe = 0
    has_deny_docs = 0
  }
  {
    line = $0
    sub(/\r$/, "", line)
    code = strip_comments(line)
    if (depth == 0 && code ~ /^[[:space:]]*#!\[forbid\(unsafe_code\)\][[:space:]]*$/) {
      has_forbid_unsafe = 1
      count_braces(code)
      next
    }
    if (depth == 0 && code ~ /^[[:space:]]*#!\[deny\(missing_docs\)\][[:space:]]*$/) {
      has_deny_docs = 1
      count_braces(code)
      next
    }
    if (code ~ /#!?\[[[:space:]]*allow\([^)]*(missing_docs|unsafe_code)/) {
      fail("forbidden allow(missing_docs|unsafe_code) attribute")
    }
    if (code ~ /(^|[^A-Za-z0-9_])include!/) {
      fail("forbidden include! macro")
    }
    if (code ~ /(^|[^A-Za-z0-9_])unsafe([^A-Za-z0-9_]|$)/) {
      fail("forbidden unsafe token outside crate-root #![forbid(unsafe_code)]")
    }
    count_braces(code)
  }
  END {
    if (aborted) exit 1
    if (!has_forbid_unsafe) {
      printf("verify-det-math-reference: %s: missing crate-root #![forbid(unsafe_code)]\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_deny_docs) {
      printf("verify-det-math-reference: %s: missing crate-root #![deny(missing_docs)]\n", fname) > "/dev/stderr"
      exit 1
    }
  }
  ' "$safe_path"
}

check_lib_exports() {
  local path="$1"
  local safe_path
  safe_path="$(to_safe_path "$path")"

  local required_csv="sigmoid,lerp,smoothstep,tanh,exp,ln,f64_to_bits,f64_from_bits,ieee_sign_bit,ieee_biased_exponent,ieee_mantissa,shl_u64,shr_u64,mask_u64,verify_all"

  # Requires top-level (brace depth == 0) non-commented `pub fn <name>(` declarations.
  FNAME="$path" REQUIRED_FNS="$required_csv" awk '
  function fail(msg) {
    printf("verify-det-math-reference: %s: %s\n", fname, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  function strip_comments(s,    out, i, n, ch, nxt, in_str, esc) {
    out = ""
    i = 1
    n = length(s)
    in_str = 0
    esc = 0
    while (i <= n) {
      ch = substr(s, i, 1)
      nxt = (i < n) ? substr(s, i + 1, 1) : ""
      if (in_block > 0) {
        if (ch == "/" && nxt == "*") {
          in_block++
          i += 2
        } else if (ch == "*" && nxt == "/") {
          in_block--
          i += 2
        } else {
          i++
        }
      } else if (in_str) {
        out = out ch
        if (esc) {
          esc = 0
        } else if (ch == "\\") {
          esc = 1
        } else if (ch == "\"") {
          in_str = 0
        }
        i++
      } else {
        if (ch == "/" && nxt == "/") {
          break
        } else if (ch == "/" && nxt == "*") {
          in_block++
          i += 2
        } else if (ch == "\"") {
          in_str = 1
          out = out ch
          i++
        } else {
          out = out ch
          i++
        }
      }
    }
    return out
  }
  function count_braces(s,    i, n, ch, in_str, esc) {
    in_str = 0
    esc = 0
    n = length(s)
    for (i = 1; i <= n; i++) {
      ch = substr(s, i, 1)
      if (in_str) {
        if (esc) {
          esc = 0
        } else if (ch == "\\") {
          esc = 1
        } else if (ch == "\"") {
          in_str = 0
        }
      } else if (ch == "\"") {
        in_str = 1
      } else if (ch == "{") {
        depth++
      } else if (ch == "}") {
        depth--
      }
    }
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    aborted = 0
    in_block = 0
    depth = 0
    n_req = split(ENVIRON["REQUIRED_FNS"], req, ",")
    for (i = 1; i <= n_req; i++) {
      found[req[i]] = 0
    }
  }
  {
    line = $0
    sub(/\r$/, "", line)
    code = strip_comments(line)
    if (code ~ /#\[cfg\(any\(\)\)\]/) {
      fail("forbidden #[cfg(any())] dead-code guard")
    }
    if (depth == 0) {
      for (i = 1; i <= n_req; i++) {
        fn_name = req[i]
        if (code ~ "^[[:space:]]*pub fn " fn_name "\\(") {
          found[fn_name] = 1
        }
      }
    }
    count_braces(code)
  }
  END {
    if (aborted) exit 1
    for (i = 1; i <= n_req; i++) {
      fn_name = req[i]
      if (!found[fn_name]) {
        fail("missing required top-level function: pub fn " fn_name "(")
      }
    }
  }
  ' "$safe_path"
}

check_readme() {
  local path="$1"
  local safe_path
  safe_path="$(to_safe_path "$path")"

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
  ' "$safe_path"
}

run_check() {
  local dir="$1"

  if [[ "$dir" == *$'\n'* ]] || [ -z "$dir" ]; then
    printf 'verify-det-math-reference: invalid directory argument: %q\n' "$dir" >&2
    return 1
  fi
  local safe_dir
  safe_dir="$(to_safe_path "$dir")"
  if [ ! -d "$safe_dir" ]; then
    printf 'verify-det-math-reference: directory does not exist: %q\n' "$dir" >&2
    return 1
  fi

  check_no_symlinks_or_extra_rs "$dir" || return 1

  local file_count=0
  local f
  for f in "$safe_dir/Cargo.toml" "$safe_dir/Cargo.lock" "$safe_dir/README.md" "$safe_dir/src/lib.rs" "$safe_dir/src/main.rs"; do
    require_regular_nonempty_file "$f" || return 1
    file_count=$((file_count + 1))
  done
  if [ "$file_count" -ne 5 ]; then
    printf 'verify-det-math-reference: anti-vacuity check failed (file_count=%d)\n' "$file_count" >&2
    return 1
  fi

  check_cargo_toml "$safe_dir/Cargo.toml" || return 1
  check_cargo_lock "$safe_dir/Cargo.lock" || return 1
  check_rust_safety_attrs "$safe_dir/src/lib.rs" || return 1
  check_rust_safety_attrs "$safe_dir/src/main.rs" || return 1
  check_lib_exports "$safe_dir/src/lib.rs" || return 1
  check_readme "$safe_dir/README.md" || return 1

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

  TMPDIR_WORK="$(make_work_dir)"

  # 1. Clean copy must pass
  local clean_dir="$TMPDIR_WORK/clean"
  make_fixture_copy "$src_crate" "$clean_dir"
  run_check "$clean_dir" >/dev/null

  # 2. Missing required function must fail
  local missing_fn_dir="$TMPDIR_WORK/missing-fn"
  make_fixture_copy "$src_crate" "$missing_fn_dir"
  awk 'index($0, "pub fn sigmoid(") == 0 { print }' "$(to_safe_path "$missing_fn_dir/src/lib.rs")" > "$missing_fn_dir/src/lib.rs.tmp"
  mv -- "$missing_fn_dir/src/lib.rs.tmp" "$missing_fn_dir/src/lib.rs"
  expect_fail "missing pub fn sigmoid" "$missing_fn_dir"

  # 3. Forbidden dependency in Cargo.toml (including workspace.dependencies & inline) must fail
  local bad_toml_dir="$TMPDIR_WORK/bad-toml"
  make_fixture_copy "$src_crate" "$bad_toml_dir"
  printf '\n[workspace.dependencies]\nserde = "1"\n' >> "$bad_toml_dir/Cargo.toml"
  expect_fail "forbidden Cargo.toml [workspace.dependencies]" "$bad_toml_dir"

  # 4. Forbidden package in Cargo.lock (including commented header) must fail
  local bad_lock_dir="$TMPDIR_WORK/bad-lock"
  make_fixture_copy "$src_crate" "$bad_lock_dir"
  printf '\n[[package]] # bypass\nname = "evil-dep"\nversion = "0.1.0"\n' >> "$bad_lock_dir/Cargo.lock"
  expect_fail "forbidden Cargo.lock package" "$bad_lock_dir"

  # 5. Missing crate-root #![forbid(unsafe_code)] (even if decoy submodule has it) must fail
  local no_forbid_dir="$TMPDIR_WORK/no-forbid"
  make_fixture_copy "$src_crate" "$no_forbid_dir"
  awk 'index($0, "#![forbid(unsafe_code)]") == 0 { print }' "$(to_safe_path "$no_forbid_dir/src/lib.rs")" > "$no_forbid_dir/src/lib.rs.tmp"
  printf '\nmod decoy {\n#![forbid(unsafe_code)]\n}\n' >> "$no_forbid_dir/src/lib.rs.tmp"
  mv -- "$no_forbid_dir/src/lib.rs.tmp" "$no_forbid_dir/src/lib.rs"
  expect_fail "missing crate-root #![forbid(unsafe_code)]" "$no_forbid_dir"

  # 6. Block-commented pub fn bypass must fail
  local comment_fn_dir="$TMPDIR_WORK/comment-fn"
  make_fixture_copy "$src_crate" "$comment_fn_dir"
  awk 'index($0, "pub fn sigmoid(") == 0 { print }' "$(to_safe_path "$comment_fn_dir/src/lib.rs")" > "$comment_fn_dir/src/lib.rs.tmp"
  printf '\n/*\npub fn sigmoid(x: f64) -> f64 { x }\n*/\n' >> "$comment_fn_dir/src/lib.rs.tmp"
  mv -- "$comment_fn_dir/src/lib.rs.tmp" "$comment_fn_dir/src/lib.rs"
  expect_fail "block-commented pub fn sigmoid" "$comment_fn_dir"

  # 7. Extra build.rs file must fail
  local build_rs_dir="$TMPDIR_WORK/build-rs"
  make_fixture_copy "$src_crate" "$build_rs_dir"
  printf 'fn main() {}\n' > "$build_rs_dir/build.rs"
  expect_fail "unexpected build.rs" "$build_rs_dir"

  # 8. Empty directory (anti-vacuity) must fail
  local empty_dir="$TMPDIR_WORK/empty"
  mkdir -p -- "$empty_dir"
  expect_fail "empty directory anti-vacuity" "$empty_dir"

  # 9. Dash-prefixed TMPDIR (make_work_dir) and dash-prefixed relative crate dir must work safely
  (
    cd -- "$TMPDIR_WORK" || exit 1
    mkdir -p -- "./-dash-tmp"
    local dash_work
    dash_work="$(TMPDIR="-dash-tmp" make_work_dir)"
    rmdir -- "${dash_work:?}"
    make_fixture_copy "$src_crate" "./-dash-tmp/-crate"
    cd -- "./-dash-tmp" || exit 1
    run_check "-crate" >/dev/null
  )

  printf 'verify-det-math-reference: self-test PASS (9/9 scenarios)\n'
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
