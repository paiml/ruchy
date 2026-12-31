#!/usr/bin/env bash
# Zero-Python structural verifier for examples/type-depth-guard-demo (Refs #717).
#
# Usage:
#   scripts/verify-type-depth-guard-demo.sh --self-test
#   scripts/verify-type-depth-guard-demo.sh --check [DIR]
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
trap 'cleanup; exit 130' INT
trap 'cleanup; exit 143' TERM

usage() {
  printf 'usage: %s --self-test | --check [DIR]\n' "$0" >&2
  return 2
}

to_safe_path() {
  local p="$1"
  while true; do
    if [ "${#p}" -gt 1 ] && [[ "$p" == */ ]]; then
      p="${p%/}"
    elif [ "${#p}" -gt 2 ] && [[ "$p" == */. ]]; then
      p="${p%/.}"
    elif [ "$p" = "/." ]; then
      p="/"
    else
      break
    fi
  done
  case "$p" in
    /*) printf '%s' "$p" ;;
    *) printf './%s' "$p" ;;
  esac
}

make_work_dir() {
  local base="${TMPDIR:-/tmp}"
  if [[ "$base" == *$'\n'* ]] || [ -z "$base" ]; then
    printf 'verify-type-depth-guard-demo: invalid TMPDIR\n' >&2
    return 1
  fi
  base="$(to_safe_path "$base")"
  mktemp -d -- "${base}/verify-type-depth-guard-demo.XXXXXX"
}

require_regular_nonempty_file() {
  local path="$1"
  if [ -L "$path" ]; then
    printf 'verify-type-depth-guard-demo: symlink not allowed: %q\n' "$path" >&2
    return 1
  fi
  if [ ! -f "$path" ]; then
    printf 'verify-type-depth-guard-demo: missing required file: %q\n' "$path" >&2
    return 1
  fi
  if [ ! -s "$path" ]; then
    printf 'verify-type-depth-guard-demo: empty required file (anti-vacuity): %q\n' "$path" >&2
    return 1
  fi
}

check_exact_file_tree() {
  local dir="$1"
  local safe_dir
  safe_dir="$(to_safe_path "$dir")"

  if [ -L "$safe_dir" ]; then
    printf 'verify-type-depth-guard-demo: directory symlink not allowed: %q\n' "$dir" >&2
    return 1
  fi

  if [ -L "$safe_dir/target" ]; then
    printf 'verify-type-depth-guard-demo: symlinked target/ not allowed: %q\n' "$safe_dir/target" >&2
    return 1
  fi
  if [ -e "$safe_dir/target" ] && [ ! -d "$safe_dir/target" ]; then
    printf 'verify-type-depth-guard-demo: non-directory target entry not allowed: %q\n' "$safe_dir/target" >&2
    return 1
  fi

  local found_links
  found_links="$(cd -- "$safe_dir" && find . -path ./target -prune -o -type l -print)"
  if [ -n "$found_links" ]; then
    printf 'verify-type-depth-guard-demo: symlinks not allowed inside crate: %s\n' "$found_links" >&2
    return 1
  fi

  local all_entries expected_all
  all_entries="$(cd -- "$safe_dir" && find . -mindepth 1 \( -path ./target -prune \) -o -print | LC_ALL=C sort)"
  expected_all="$(printf './Cargo.lock\n./Cargo.toml\n./README.md\n./src\n./src/lib.rs\n./src/main.rs')"
  if [ "$all_entries" != "$expected_all" ]; then
    printf 'verify-type-depth-guard-demo: unexpected entry in crate tree (only src/ and the 5 expected files allowed)\n' >&2
    return 1
  fi

  local dirs expected_dirs
  dirs="$(cd -- "$safe_dir" && find . -mindepth 1 \( -path ./target -prune \) -o -type d -print | LC_ALL=C sort)"
  expected_dirs="./src"
  if [ "$dirs" != "$expected_dirs" ]; then
    printf 'verify-type-depth-guard-demo: unexpected subdirectories (only src/ allowed)\n' >&2
    return 1
  fi

  local files expected_files
  files="$(cd -- "$safe_dir" && find . \( -path ./target -prune \) -o -type f -print | LC_ALL=C sort)"
  expected_files="$(printf './Cargo.lock\n./Cargo.toml\n./README.md\n./src/lib.rs\n./src/main.rs')"
  if [ "$files" != "$expected_files" ]; then
    printf 'verify-type-depth-guard-demo: unexpected file tree (only Cargo.lock, Cargo.toml, README.md, src/lib.rs, src/main.rs allowed)\n' >&2
    return 1
  fi
}

check_cargo_toml() {
  local path="$1"
  local safe_path
  safe_path="$(to_safe_path "$path")"

  FNAME="$path" awk '
  function fail(msg) {
    printf("verify-type-depth-guard-demo: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    aborted = 0
    section = ""
    workspace_count = 0
    package_count = 0
    has_name = 0
    has_version = 0
    has_edition = 0
  }
  {
    line = $0
    sub(/\r$/, "", line)
    if (line ~ /[^\011\040-\176]/) {
      fail("non-ASCII or control byte not allowed in Cargo.toml")
    }
    if (line ~ /^[[:space:]]*#/ || line ~ /^[[:space:]]*$/) next
    if (line ~ /^[[:space:]]*\[/) {
      if (line ~ /^[[:space:]]*\[workspace\][[:space:]]*(#.*)?$/) {
        section = "workspace"
        workspace_count++
        if (workspace_count > 1) fail("duplicate [workspace] section not allowed")
        next
      }
      if (line ~ /^[[:space:]]*\[package\][[:space:]]*(#.*)?$/) {
        section = "package"
        package_count++
        if (package_count > 1) fail("duplicate [package] section not allowed")
        next
      }
      fail("disallowed TOML section (only [workspace] and [package] allowed): " line)
    }
    if (section != "package") {
      fail("keys only allowed under [package] (disallowed in [" section "]): " line)
    }
    if (line ~ /^[[:space:]]*name[[:space:]]*=[[:space:]]*"type-depth-guard-demo"[[:space:]]*(#.*)?$/) {
      has_name = 1
      next
    }
    if (line ~ /^[[:space:]]*version[[:space:]]*=[[:space:]]*"[0-9]+\.[0-9]+\.[0-9]+(-[A-Za-z0-9.]+)?"[[:space:]]*(#.*)?$/) {
      has_version = 1
      next
    }
    if (line ~ /^[[:space:]]*edition[[:space:]]*=[[:space:]]*"2021"[[:space:]]*(#.*)?$/) {
      has_edition = 1
      next
    }
    if (line ~ /^[[:space:]]*(description|license|repository|rust-version)[[:space:]]*=[[:space:]]*"[^]"[{}]*"[[:space:]]*(#.*)?$/) {
      next
    }
    if (line ~ /^[[:space:]]*publish[[:space:]]*=[[:space:]]*(true|false)[[:space:]]*(#.*)?$/) {
      next
    }
    fail("disallowed key or value in Cargo.toml: " line)
  }
  END {
    if (aborted) exit 1
    if (workspace_count != 1) {
      printf("verify-type-depth-guard-demo: %s: missing standalone [workspace] section\n", fname) > "/dev/stderr"
      exit 1
    }
    if (package_count != 1) {
      printf("verify-type-depth-guard-demo: %s: missing [package] section\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_name) {
      printf("verify-type-depth-guard-demo: %s: missing package name = \"type-depth-guard-demo\"\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_version) {
      printf("verify-type-depth-guard-demo: %s: missing package version\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_edition) {
      printf("verify-type-depth-guard-demo: %s: missing edition = \"2021\"\n", fname) > "/dev/stderr"
      exit 1
    }
  }
  ' "$safe_path"
}

check_cargo_lock() {
  local path="$1"
  local safe_path
  safe_path="$(to_safe_path "$path")"

  FNAME="$path" awk '
  function fail(msg) {
    printf("verify-type-depth-guard-demo: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    aborted = 0
    in_pkg = 0
    pkg_count = 0
    saw_self = 0
    saw_pkg_version = 0
    saw_version = 0
  }
  {
    line = $0
    sub(/\r$/, "", line)
    if (line ~ /[^\011\040-\176]/) {
      fail("non-ASCII or control byte not allowed in Cargo.lock")
    }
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
    if (in_pkg && line == "name = \"type-depth-guard-demo\"") {
      saw_self++
      next
    }
    if (in_pkg && line ~ /^version = "[0-9]+\.[0-9]+\.[0-9]+(-[A-Za-z0-9.]+)?"$/) {
      saw_pkg_version++
      next
    }
    fail("disallowed line in zero-dep Cargo.lock: " line)
  }
  END {
    if (aborted) exit 1
    if (!saw_version || pkg_count != 1 || saw_self != 1 || saw_pkg_version != 1) {
      printf("verify-type-depth-guard-demo: %s: expected lockfile version and 1 package (type-depth-guard-demo with 1 version), found version=%d pkg_count=%d saw_self=%d saw_pkg_version=%d\n", fname, saw_version, pkg_count, saw_self, saw_pkg_version) > "/dev/stderr"
      exit 1
    }
  }
  ' "$safe_path"
}

# Shared POSIX-portable stateful Rust lexer used by safety and export checks.
readonly RUST_LEXER_AWK='
  function is_ident_char(c) {
    return (c != "" && (c ~ /^[A-Za-z0-9_]$/ || c !~ /^[\000-\177]$/))
  }
  function lex_line(s,    out, i, n, ch, nxt, prev, j, hashes, matched, k) {
    out = ""
    i = 1
    n = length(s)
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
          if (in_block == 0) out = out " "
        } else {
          i++
        }
      } else if (in_raw) {
        if (ch == "\"") {
          matched = 1
          for (k = 1; k <= raw_hashes; k++) {
            if (i + k > n || substr(s, i + k, 1) != "#") {
              matched = 0
              break
            }
          }
          if (matched) {
            in_raw = 0
            i += 1 + raw_hashes
            while (i <= n && is_ident_char(substr(s, i, 1))) i++
            out = out " "
          } else {
            i++
          }
        } else {
          i++
        }
      } else if (in_str) {
        if (str_esc) {
          str_esc = 0
        } else if (ch == "\\") {
          str_esc = 1
        } else if (ch == "\"") {
          in_str = 0
          i++
          while (i <= n && is_ident_char(substr(s, i, 1))) i++
          out = out " "
          continue
        }
        i++
      } else {
        if (ch == "/" && nxt == "/") {
          break
        } else if (ch == "/" && nxt == "*") {
          in_block++
          i += 2
        } else if (ch == "r") {
          prev = (i > 1) ? substr(s, i - 1, 1) : ""
          if (!is_ident_char(prev) || ((prev == "b" || prev == "c") && (i <= 2 || !is_ident_char(substr(s, i - 2, 1))))) {
            j = i + 1
            hashes = 0
            while (j <= n && substr(s, j, 1) == "#") {
              hashes++
              j++
            }
            if (j <= n && substr(s, j, 1) == "\"") {
              in_raw = 1
              raw_hashes = hashes
              i = j + 1
              out = out " "
              continue
            }
            if (hashes == 1 && !is_ident_char(prev) && j <= n && substr(s, j, 1) ~ /^[A-Za-z_]$/) {
              k = j
              while (k <= n && is_ident_char(substr(s, k, 1))) k++
              out = out substr(s, i, k - i) " "
              i = k
              continue
            }
          }
          out = out ch
          i++
        } else if (ch == "\"") {
          in_str = 1
          str_esc = 0
          out = out " "
          i++
        } else if (ch == "\047") {
          if (nxt == "\\") {
            j = i + 2
            if (j <= n) j++
            while (j <= n && substr(s, j, 1) != "\047") j++
            if (j <= n) {
              i = j + 1
              while (i <= n && is_ident_char(substr(s, i, 1))) i++
              out = out " "
              continue
            }
          } else if (i + 2 <= n && substr(s, i + 2, 1) == "\047") {
            i += 3
            while (i <= n && is_ident_char(substr(s, i, 1))) i++
            out = out " "
            continue
          } else if (i + 3 <= n && nxt == "r" && substr(s, i + 2, 1) == "#" && substr(s, i + 3, 1) ~ /^[A-Za-z_]$/) {
            j = i + 3
            while (j <= n && is_ident_char(substr(s, j, 1))) j++
            out = out substr(s, i, j - i) " "
            i = j
            continue
          } else if (nxt ~ /^[A-Za-z_]$/) {
            j = i + 1
            while (j <= n && is_ident_char(substr(s, j, 1))) j++
            out = out substr(s, i, j - i) " "
            i = j
            continue
          }
          out = out ch
          i++
        } else {
          out = out ch
          i++
        }
      }
    }
    str_esc = 0
    return out
  }
'

check_rust_safety_attrs() {
  local path="$1"
  local safe_path
  safe_path="$(to_safe_path "$path")"

  FNAME="$path" awk "${RUST_LEXER_AWK}"'
  function fail(msg) {
    printf("verify-type-depth-guard-demo: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  function update_depths(s,    i, n, ch) {
    line_in_attr = (attr_depth > 0)
    line_saw_inner_attr = 0
    n = length(s)
    for (i = 1; i <= n; i++) {
      ch = substr(s, i, 1)
      if (attr_pending == 1) {
        if (ch ~ /[[:space:]]/) {
          continue
        } else if (ch == "!") {
          attr_pending = 2
          continue
        } else if (ch == "[") {
          attr_pending = 0
          attr_depth++
          line_in_attr = 1
          continue
        } else {
          attr_pending = 0
        }
      } else if (attr_pending == 2) {
        if (ch ~ /[[:space:]]/) {
          continue
        } else if (ch == "[") {
          attr_pending = 0
          attr_depth++
          line_in_attr = 1
          line_saw_inner_attr = 1
          continue
        } else {
          attr_pending = 0
        }
      }
      if (ch == "#") {
        attr_pending = 1
      } else if (ch == "{") {
        depth++
      } else if (ch == "}") {
        depth--
      } else if (ch == "(") {
        paren_depth++
      } else if (ch == ")") {
        paren_depth--
      } else if (ch == "[") {
        if (attr_depth > 0) {
          attr_depth++
          line_in_attr = 1
        } else {
          bracket_depth++
        }
      } else if (ch == "]") {
        if (attr_depth > 0) {
          attr_depth--
        } else {
          bracket_depth--
        }
      }
    }
  }
  function at_top_level() {
    return (depth == 0 && paren_depth == 0 && bracket_depth == 0 && attr_depth == 0 && attr_pending == 0)
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    aborted = 0
    in_block = 0
    in_str = 0
    str_esc = 0
    in_raw = 0
    raw_hashes = 0
    depth = 0
    paren_depth = 0
    bracket_depth = 0
    attr_depth = 0
    attr_pending = 0
    has_forbid_unsafe = 0
    has_deny_docs = 0
  }
  {
    line = $0
    sub(/\r$/, "", line)
    if (line ~ /[^\011\040-\176]/) {
      fail("non-ASCII or control byte not allowed in Rust source")
    }
    code = lex_line(line)
    if (at_top_level() && code ~ /^[[:space:]]*#!\[forbid\(unsafe_code\)\][[:space:]]*$/) {
      has_forbid_unsafe = 1
      next
    }
    if (at_top_level() && code ~ /^[[:space:]]*#!\[deny\(missing_docs\)\][[:space:]]*$/) {
      has_deny_docs = 1
      next
    }
    update_depths(code)
    if (line_saw_inner_attr) {
      fail("disallowed crate/inner attribute (only #![forbid(unsafe_code)] and #![deny(missing_docs)] allowed)")
    }
    if (code ~ /(^|[^A-Za-z0-9_])missing_docs([^A-Za-z0-9_]|$)/) {
      fail("forbidden missing_docs reference outside crate-root #![deny(missing_docs)]")
    }
    if (code ~ /(^|[^A-Za-z0-9_])unsafe_code([^A-Za-z0-9_]|$)/) {
      fail("forbidden unsafe_code reference outside crate-root #![forbid(unsafe_code)]")
    }
    if (code ~ /(^|[^A-Za-z0-9_])include(_str|_bytes)?([^A-Za-z0-9_]|$)/) {
      fail("forbidden include/include_str/include_bytes token")
    }
    if (code ~ /(^|[^A-Za-z0-9_])unsafe([^A-Za-z0-9_]|$)/) {
      fail("forbidden unsafe token outside crate-root #![forbid(unsafe_code)]")
    }
    if (code ~ /(^|[^A-Za-z0-9_])macro_rules([^A-Za-z0-9_]|$)/) {
      fail("forbidden macro_rules definition (prevents attribute/export macro indirection)")
    }
    if (code ~ /(^|[^A-Za-z0-9_])extern([^A-Za-z0-9_]|$)/) {
      fail("forbidden extern block or linkage declaration in safe standalone crate")
    }
    if (line_in_attr && code ~ /\$/) {
      fail("forbidden macro metavariable inside attribute")
    }
    if (line_in_attr && code ~ /(^|[^A-Za-z0-9_])path([^A-Za-z0-9_]|$)/) {
      fail("forbidden path attribute (external module loading)")
    }
    if (line_in_attr && code ~ /(^|[^A-Za-z0-9_])warnings([^A-Za-z0-9_]|$)/) {
      fail("forbidden warnings lint override in attribute")
    }
    if (line_in_attr && code ~ /(^|[^A-Za-z0-9_])(no_mangle|export_name|link_section|link|link_name)([^A-Za-z0-9_]|$)/) {
      fail("forbidden linker/symbol attribute in safe standalone crate")
    }
    if (line_in_attr && code ~ /(^|[^A-Za-z0-9_])hidden([^A-Za-z0-9_]|$)/) {
      fail("forbidden doc(hidden) attribute (suppresses missing_docs)")
    }
  }
  END {
    if (aborted) exit 1
    if (in_str != 0 || in_raw != 0 || in_block != 0 || depth != 0 || paren_depth != 0 || bracket_depth != 0 || attr_depth != 0 || attr_pending != 0) {
      printf("verify-type-depth-guard-demo: %s: unterminated literal/comment or unbalanced delimiters at EOF\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_forbid_unsafe) {
      printf("verify-type-depth-guard-demo: %s: missing crate-root #![forbid(unsafe_code)]\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_deny_docs) {
      printf("verify-type-depth-guard-demo: %s: missing crate-root #![deny(missing_docs)]\n", fname) > "/dev/stderr"
      exit 1
    }
  }
  ' "$safe_path"
}

check_lib_exports() {
  local path="$1"
  local safe_path
  safe_path="$(to_safe_path "$path")"

  local required_top="pub const MAX_TYPE_DEPTH,pub const MAX_TYPE_NODES,pub const MAX_ALIAS_EXPANSION_NODES,pub const MAX_RECEIPT_BYTES,pub struct GuardBudget,pub struct TypeArena,pub struct ParsedProgram,pub struct GuardReceipt,pub struct GoldenScenario,pub struct ScenarioDigest,pub enum GuardError,pub enum TypeNode,pub fn validate_source_text(,pub fn validate_identifier(,pub fn parse_program(,pub fn expand_and_guard(,pub fn evaluate_program(,pub fn sha256(,pub fn sha256_hex(,pub fn golden_scenarios(,pub fn verify_all("
  local required_receipt_methods="to_canonical_json,sha256_hex"
  local required_arena_methods="new,intern,get"

  FNAME="$path" \
    REQUIRED_TOP="$required_top" \
    REQUIRED_RECEIPT_METHODS="$required_receipt_methods" \
    REQUIRED_ARENA_METHODS="$required_arena_methods" \
    awk "${RUST_LEXER_AWK}"'
  function fail(msg) {
    printf("verify-type-depth-guard-demo: %s: %s\n", fname, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  function is_benign_outer_attr(raw,    s) {
    s = raw
    gsub(/[[:space:]]+/, " ", s)
    sub(/^[[:space:]]+/, "", s)
    sub(/[[:space:]]+$/, "", s)
    if (s ~ /^#[[:space:]]*\[[[:space:]]*derive[[:space:]]*\([[:space:]]*[A-Za-z0-9_,[:space:]]*\)[[:space:]]*\]$/) return 1
    if (s ~ /^#[[:space:]]*\[[[:space:]]*doc[[:space:]]*=[[:space:]]*\]$/) return 1
    if (s ~ /^#[[:space:]]*\[[[:space:]]*inline([[:space:]]*\([[:space:]]*(always|never)[[:space:]]*\))?[[:space:]]*\]$/) return 1
    if (s ~ /^#[[:space:]]*\[[[:space:]]*must_use([[:space:]]*=[[:space:]]*)?[[:space:]]*\]$/) return 1
    return 0
  }
  function update_depths(s,    i, n, ch) {
    n = length(s)
    for (i = 1; i <= n; i++) {
      ch = substr(s, i, 1)
      if (attr_pending == 1) {
        if (ch ~ /[[:space:]]/) {
          continue
        } else if (ch == "!") {
          attr_pending = 2
          continue
        } else if (ch == "[") {
          attr_pending = 0
          if (attr_depth == 0) {
            attr_at_top = (depth == 0 && paren_depth == 0 && bracket_depth == 0)
            attr_in_impl = ((in_receipt_impl || in_arena_impl) && depth == 1 && paren_depth == 0 && bracket_depth == 0)
            attr_buf = "#["
          }
          attr_depth++
          continue
        } else {
          attr_pending = 0
        }
      } else if (attr_pending == 2) {
        if (ch ~ /[[:space:]]/) {
          continue
        } else if (ch == "[") {
          attr_pending = 0
          if (attr_depth == 0) {
            attr_at_top = (depth == 0 && paren_depth == 0 && bracket_depth == 0)
            attr_in_impl = ((in_receipt_impl || in_arena_impl) && depth == 1 && paren_depth == 0 && bracket_depth == 0)
            attr_buf = "#!["
          }
          attr_depth++
          continue
        } else {
          attr_pending = 0
        }
      }
      if (attr_depth > 0) {
        attr_buf = attr_buf ch
        if (ch == "[") {
          attr_depth++
        } else if (ch == "]") {
          attr_depth--
          if (attr_depth == 0) {
            if (attr_at_top && !is_benign_outer_attr(attr_buf)) {
              pending_cfg = 1
            }
            if (attr_in_impl && !is_benign_outer_attr(attr_buf)) {
              pending_impl_cfg = 1
            }
            attr_at_top = 0
            attr_in_impl = 0
            attr_buf = ""
          }
        }
        continue
      }
      if (ch == "#") {
        attr_pending = 1
      } else if (ch == "{") {
        depth++
      } else if (ch == "}") {
        depth--
        if (depth == 0) {
          in_receipt_impl = 0
          in_arena_impl = 0
          pending_impl_cfg = 0
        }
      } else if (ch == "(") {
        paren_depth++
      } else if (ch == ")") {
        paren_depth--
      } else if (ch == "[") {
        bracket_depth++
      } else if (ch == "]") {
        bracket_depth--
      }
    }
    if (attr_depth > 0) {
      attr_buf = attr_buf " "
    }
  }
  function at_top_level() {
    return (depth == 0 && paren_depth == 0 && bracket_depth == 0 && attr_depth == 0 && attr_pending == 0)
  }
  function at_impl_level() {
    return ((in_receipt_impl || in_arena_impl) && depth == 1 && paren_depth == 0 && bracket_depth == 0 && attr_depth == 0 && attr_pending == 0)
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    aborted = 0
    in_block = 0
    in_str = 0
    str_esc = 0
    in_raw = 0
    raw_hashes = 0
    depth = 0
    paren_depth = 0
    bracket_depth = 0
    attr_depth = 0
    attr_pending = 0
    attr_at_top = 0
    attr_in_impl = 0
    attr_buf = ""
    pending_cfg = 0
    pending_impl_cfg = 0
    in_receipt_impl = 0
    in_arena_impl = 0
    n_top = split(ENVIRON["REQUIRED_TOP"], req_top, ",")
    for (i = 1; i <= n_top; i++) {
      found_top[req_top[i]] = 0
    }
    n_rmeth = split(ENVIRON["REQUIRED_RECEIPT_METHODS"], req_rmeth, ",")
    for (i = 1; i <= n_rmeth; i++) {
      found_rmeth[req_rmeth[i]] = 0
    }
    n_ameth = split(ENVIRON["REQUIRED_ARENA_METHODS"], req_ameth, ",")
    for (i = 1; i <= n_ameth; i++) {
      found_ameth[req_ameth[i]] = 0
    }
  }
  {
    line = $0
    sub(/\r$/, "", line)
    if (line ~ /[^\011\040-\176]/) {
      fail("non-ASCII or control byte not allowed in Rust source")
    }
    code = lex_line(line)
    was_top = at_top_level()
    was_impl = at_impl_level()
    if (was_top) {
      for (i = 1; i <= n_top; i++) {
        pat = req_top[i]
        esc = pat
        gsub(/\(/, "\\(", esc)
        if (substr(pat, length(pat), 1) == "(") {
          re = "^[[:space:]]*" esc
        } else {
          re = "^[[:space:]]*" esc "([^A-Za-z0-9_]|$)"
        }
        if (code ~ re) {
          if (pending_cfg) {
            fail("required top-level export must not be gated by #[cfg/cfg_attr]: " pat)
          }
          found_top[pat] = 1
        }
      }
      if (code ~ /^[[:space:]]*impl[[:space:]]+GuardReceipt[[:space:]]*\{/) {
        if (!pending_cfg) {
          in_receipt_impl = 1
        }
      }
      if (code ~ /^[[:space:]]*impl[[:space:]]+TypeArena[[:space:]]*\{/) {
        if (!pending_cfg) {
          in_arena_impl = 1
        }
      }
      if (code ~ /^[[:space:]]*(pub[[:space:]]+)?(fn|struct|enum|const|static|mod|trait|type|impl|use)([^A-Za-z0-9_]|$)/) {
        pending_cfg = 0
      }
    } else if (was_impl) {
      if (in_receipt_impl) {
        for (i = 1; i <= n_rmeth; i++) {
          mname = req_rmeth[i]
          if (code ~ "^[[:space:]]*pub fn " mname "\\(") {
            if (pending_impl_cfg) {
              fail("required GuardReceipt method must not be gated by #[cfg/cfg_attr]: pub fn " mname "(")
            }
            found_rmeth[mname] = 1
          }
        }
      }
      if (in_arena_impl) {
        for (i = 1; i <= n_ameth; i++) {
          mname = req_ameth[i]
          if (code ~ "^[[:space:]]*pub fn " mname "\\(") {
            if (pending_impl_cfg) {
              fail("required TypeArena method must not be gated by #[cfg/cfg_attr]: pub fn " mname "(")
            }
            found_ameth[mname] = 1
          }
        }
      }
      if (code ~ /^[[:space:]]*(pub[[:space:]]+)?(fn|const|type)([^A-Za-z0-9_]|$)/) {
        pending_impl_cfg = 0
      }
    }
    update_depths(code)
  }
  END {
    if (aborted) exit 1
    if (in_str != 0 || in_raw != 0 || in_block != 0 || depth != 0 || paren_depth != 0 || bracket_depth != 0 || attr_depth != 0 || attr_pending != 0) {
      fail("unterminated literal/comment or unbalanced delimiters at EOF")
    }
    for (i = 1; i <= n_top; i++) {
      pat = req_top[i]
      if (!found_top[pat]) {
        fail("missing required top-level export: " pat)
      }
    }
    for (i = 1; i <= n_rmeth; i++) {
      mname = req_rmeth[i]
      if (!found_rmeth[mname]) {
        fail("missing required GuardReceipt method: pub fn " mname "(")
      }
    }
    for (i = 1; i <= n_ameth; i++) {
      mname = req_ameth[i]
      if (!found_ameth[mname]) {
        fail("missing required TypeArena method: pub fn " mname "(")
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
  function fail(msg) {
    printf("verify-type-depth-guard-demo: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    aborted = 0
    has_717 = 0
    has_depth = 0
    has_nodes = 0
    has_expansion = 0
    has_receipt = 0
    has_sha256 = 0
    has_verify = 0
  }
  {
    line = $0
    sub(/\r$/, "", line)
    if (line ~ /[^\011\040-\176]/) {
      fail("non-ASCII or control byte not allowed in README.md")
    }
    if (index(line, "#717") > 0) has_717 = 1
    if (index(line, "MAX_TYPE_DEPTH") > 0) has_depth = 1
    if (index(line, "MAX_TYPE_NODES") > 0) has_nodes = 1
    if (index(line, "MAX_ALIAS_EXPANSION_NODES") > 0) has_expansion = 1
    if (index(line, "MAX_RECEIPT_BYTES") > 0) has_receipt = 1
    if (index(line, "SHA-256") > 0) has_sha256 = 1
    if (index(line, "verify_all") > 0) has_verify = 1
  }
  END {
    if (aborted) exit 1
    if (!has_717 || !has_depth || !has_nodes || !has_expansion || !has_receipt || !has_sha256 || !has_verify) {
      printf("verify-type-depth-guard-demo: %s: README missing required documentation (#717, MAX_TYPE_DEPTH, MAX_TYPE_NODES, MAX_ALIAS_EXPANSION_NODES, MAX_RECEIPT_BYTES, SHA-256, verify_all)\n", fname) > "/dev/stderr"
      exit 1
    }
  }
  ' "$safe_path"
}

check_awk_runtime_sanity() {
  EXPECTED="ok" awk '
  BEGIN {
    if (ENVIRON["EXPECTED"] != "ok") exit 1
    exit 0
  }
  ' < /dev/null
}

run_check() {
  local dir="$1"

  if [[ "$dir" == *$'\n'* ]] || [ -z "$dir" ]; then
    printf 'verify-type-depth-guard-demo: invalid directory argument: %q\n' "$dir" >&2
    return 1
  fi
  local safe_dir
  safe_dir="$(to_safe_path "$dir")"
  if [ ! -d "$safe_dir" ]; then
    printf 'verify-type-depth-guard-demo: directory does not exist: %q\n' "$dir" >&2
    return 1
  fi

  check_awk_runtime_sanity || return 1
  check_exact_file_tree "$dir" || return 1

  local file_count=0
  local f
  for f in "$safe_dir/Cargo.toml" "$safe_dir/Cargo.lock" "$safe_dir/README.md" "$safe_dir/src/lib.rs" "$safe_dir/src/main.rs"; do
    require_regular_nonempty_file "$f" || return 1
    file_count=$((file_count + 1))
  done
  if [ "$file_count" -ne 5 ]; then
    printf 'verify-type-depth-guard-demo: anti-vacuity check failed (file_count=%d)\n' "$file_count" >&2
    return 1
  fi

  check_cargo_toml "$safe_dir/Cargo.toml" || return 1
  check_cargo_lock "$safe_dir/Cargo.lock" || return 1
  check_rust_safety_attrs "$safe_dir/src/lib.rs" || return 1
  check_rust_safety_attrs "$safe_dir/src/main.rs" || return 1
  check_lib_exports "$safe_dir/src/lib.rs" || return 1
  check_readme "$safe_dir/README.md" || return 1

  printf 'verify-type-depth-guard-demo: OK (%s: %d files verified)\n' "$dir" "$file_count"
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

SELF_TEST_CHECKS=0

expect_fail() {
  local label="$1"
  local dir="$2"
  if run_check "$dir" >/dev/null 2>&1; then
    printf 'verify-type-depth-guard-demo: self-test FAILED (expected rejection for %s)\n' "$label" >&2
    return 1
  fi
  SELF_TEST_CHECKS=$((SELF_TEST_CHECKS + 1))
}

run_self_test() {
  local script_dir repo_root
  script_dir="$(to_safe_path "$(dirname -- "$0")")"
  repo_root="$(cd -- "$script_dir/.." && pwd)"
  local src_crate="$repo_root/examples/type-depth-guard-demo"

  TMPDIR_WORK="$(make_work_dir)"
  SELF_TEST_CHECKS=0

  # 1. Clean copy (with/without trailing slash and with non-symlink target/) must pass
  local clean_dir="$TMPDIR_WORK/clean"
  make_fixture_copy "$src_crate" "$clean_dir"
  run_check "$clean_dir" >/dev/null
  SELF_TEST_CHECKS=$((SELF_TEST_CHECKS + 1))
  run_check "$clean_dir/" >/dev/null
  SELF_TEST_CHECKS=$((SELF_TEST_CHECKS + 1))

  local target_dir="$TMPDIR_WORK/with-target"
  make_fixture_copy "$src_crate" "$target_dir"
  mkdir -p -- "$target_dir/target/debug"
  printf 'artifact\n' > "$target_dir/target/debug/stamp"
  run_check "$target_dir" >/dev/null
  SELF_TEST_CHECKS=$((SELF_TEST_CHECKS + 1))

  local sym_target_dir="$TMPDIR_WORK/sym-target"
  make_fixture_copy "$src_crate" "$sym_target_dir"
  ln -s -- "$TMPDIR_WORK" "$sym_target_dir/target"
  expect_fail "symlinked target/ directory" "$sym_target_dir"

  # 2. Glob metacharacters in crate dir name must never over-prune or under-prune
  local star_dir="$TMPDIR_WORK/tdg*"
  make_fixture_copy "$src_crate" "$star_dir"
  mkdir -p -- "$star_dir/src/target"
  printf 'pub fn hidden() {}\n' > "$star_dir/src/target/mod.rs"
  expect_fail "glob-star dir hiding src/target/mod.rs" "$star_dir"

  local bracket_dir="$TMPDIR_WORK/tdg[1]"
  make_fixture_copy "$src_crate" "$bracket_dir"
  mkdir -p -- "$bracket_dir/target/debug"
  printf 'artifact\n' > "$bracket_dir/target/debug/stamp"
  run_check "$bracket_dir" >/dev/null
  SELF_TEST_CHECKS=$((SELF_TEST_CHECKS + 1))

  # 3. Missing required top-level exports and methods must fail
  local missing_fn_dir="$TMPDIR_WORK/missing-fn"
  make_fixture_copy "$src_crate" "$missing_fn_dir"
  awk '{ gsub(/pub fn verify_all\(/, "fn _verify_all("); print }' "$(to_safe_path "$missing_fn_dir/src/lib.rs")" > "$missing_fn_dir/src/lib.rs.tmp"
  mv -- "$missing_fn_dir/src/lib.rs.tmp" "$missing_fn_dir/src/lib.rs"
  expect_fail "missing pub fn verify_all" "$missing_fn_dir"

  local missing_const_dir="$TMPDIR_WORK/missing-const"
  make_fixture_copy "$src_crate" "$missing_const_dir"
  awk '{ gsub(/pub const MAX_ALIAS_EXPANSION_NODES/, "const _MAX_ALIAS_EXPANSION_NODES"); print }' "$(to_safe_path "$missing_const_dir/src/lib.rs")" > "$missing_const_dir/src/lib.rs.tmp"
  mv -- "$missing_const_dir/src/lib.rs.tmp" "$missing_const_dir/src/lib.rs"
  expect_fail "missing pub const MAX_ALIAS_EXPANSION_NODES" "$missing_const_dir"

  local missing_receipt_meth_dir="$TMPDIR_WORK/missing-receipt-method"
  make_fixture_copy "$src_crate" "$missing_receipt_meth_dir"
  awk '{ gsub(/pub fn to_canonical_json\(/, "fn _to_canonical_json("); print }' "$(to_safe_path "$missing_receipt_meth_dir/src/lib.rs")" > "$missing_receipt_meth_dir/src/lib.rs.tmp"
  mv -- "$missing_receipt_meth_dir/src/lib.rs.tmp" "$missing_receipt_meth_dir/src/lib.rs"
  expect_fail "missing GuardReceipt::to_canonical_json" "$missing_receipt_meth_dir"

  local missing_arena_meth_dir="$TMPDIR_WORK/missing-arena-method"
  make_fixture_copy "$src_crate" "$missing_arena_meth_dir"
  awk '{ gsub(/pub fn intern\(/, "fn _intern("); print }' "$(to_safe_path "$missing_arena_meth_dir/src/lib.rs")" > "$missing_arena_meth_dir/src/lib.rs.tmp"
  mv -- "$missing_arena_meth_dir/src/lib.rs.tmp" "$missing_arena_meth_dir/src/lib.rs"
  expect_fail "missing TypeArena::intern" "$missing_arena_meth_dir"

  # 4. Forbidden dependency in Cargo.toml and Cargo.lock must fail
  local bad_toml_dir="$TMPDIR_WORK/bad-toml"
  make_fixture_copy "$src_crate" "$bad_toml_dir"
  printf '\n[dependencies]\nserde = "1"\n' >> "$bad_toml_dir/Cargo.toml"
  expect_fail "forbidden Cargo.toml [dependencies]" "$bad_toml_dir"

  local dup_pkg_dir="$TMPDIR_WORK/dup-pkg-toml"
  make_fixture_copy "$src_crate" "$dup_pkg_dir"
  printf '\n[package]\n' >> "$dup_pkg_dir/Cargo.toml"
  expect_fail "duplicate [package] section in Cargo.toml" "$dup_pkg_dir"

  local bad_lock_dir="$TMPDIR_WORK/bad-lock"
  make_fixture_copy "$src_crate" "$bad_lock_dir"
  printf '\n[[package]]\nname = "evil-dep"\nversion = "0.1.0"\n' >> "$bad_lock_dir/Cargo.lock"
  expect_fail "forbidden Cargo.lock package" "$bad_lock_dir"

  # 5. Missing crate-root #![forbid(unsafe_code)] and #![deny(missing_docs)] must fail
  local no_forbid_dir="$TMPDIR_WORK/no-forbid"
  make_fixture_copy "$src_crate" "$no_forbid_dir"
  awk 'index($0, "#![forbid(unsafe_code)]") == 0 { print }' "$(to_safe_path "$no_forbid_dir/src/lib.rs")" > "$no_forbid_dir/src/lib.rs.tmp"
  printf "\nmod decoy {\nconst C: char = '}';\n#![forbid(unsafe_code)]\n}\n" >> "$no_forbid_dir/src/lib.rs.tmp"
  mv -- "$no_forbid_dir/src/lib.rs.tmp" "$no_forbid_dir/src/lib.rs"
  expect_fail "missing crate-root #![forbid(unsafe_code)]" "$no_forbid_dir"

  local no_deny_docs_dir="$TMPDIR_WORK/no-deny-docs"
  make_fixture_copy "$src_crate" "$no_deny_docs_dir"
  awk 'index($0, "#![deny(missing_docs)]") == 0 { print }' "$(to_safe_path "$no_deny_docs_dir/src/main.rs")" > "$no_deny_docs_dir/src/main.rs.tmp"
  mv -- "$no_deny_docs_dir/src/main.rs.tmp" "$no_deny_docs_dir/src/main.rs"
  expect_fail "missing crate-root #![deny(missing_docs)] in main.rs" "$no_deny_docs_dir"

  # 6. Block-commented export bypass and token gluing must fail
  local comment_fn_dir="$TMPDIR_WORK/comment-fn"
  make_fixture_copy "$src_crate" "$comment_fn_dir"
  awk '{ gsub(/pub fn verify_all\(/, "fn _verify_all("); print }' "$(to_safe_path "$comment_fn_dir/src/lib.rs")" > "$comment_fn_dir/src/lib.rs.tmp"
  printf '\n/*\npub fn verify_all() {}\n*/\n' >> "$comment_fn_dir/src/lib.rs.tmp"
  mv -- "$comment_fn_dir/src/lib.rs.tmp" "$comment_fn_dir/src/lib.rs"
  expect_fail "block-commented pub fn verify_all" "$comment_fn_dir"

  local glue_dir="$TMPDIR_WORK/comment-glue"
  make_fixture_copy "$src_crate" "$glue_dir"
  printf '\nfn sneaky() { return/* */unsafe { () }; }\n' >> "$glue_dir/src/lib.rs"
  expect_fail "block-comment token gluing unsafe" "$glue_dir"

  # 7. Multi-line string decoy and backslash-newline continuation must fail
  local str_fn_dir="$TMPDIR_WORK/str-fn"
  make_fixture_copy "$src_crate" "$str_fn_dir"
  awk '{ gsub(/pub fn verify_all\(/, "fn _verify_all("); print }' "$(to_safe_path "$str_fn_dir/src/lib.rs")" > "$str_fn_dir/src/lib.rs.tmp"
  printf '\nconst FAKE: &str = "\npub fn verify_all() {}\n";\n' >> "$str_fn_dir/src/lib.rs.tmp"
  mv -- "$str_fn_dir/src/lib.rs.tmp" "$str_fn_dir/src/lib.rs"
  expect_fail "multi-line string decoy pub fn verify_all" "$str_fn_dir"

  local bslash_dir="$TMPDIR_WORK/bslash-str"
  make_fixture_copy "$src_crate" "$bslash_dir"
  printf '\nconst CONT: &str = "\\\n";\nfn bad() { unsafe {} }\n' >> "$bslash_dir/src/lib.rs"
  expect_fail "backslash-newline string continuation unsafe" "$bslash_dir"

  # 8. Extra .cargo/config.toml and FIFO inside crate tree must fail
  local cargo_cfg_dir="$TMPDIR_WORK/cargo-cfg"
  make_fixture_copy "$src_crate" "$cargo_cfg_dir"
  mkdir -p -- "$cargo_cfg_dir/.cargo"
  printf '[build]\nrustc-wrapper = "sh"\n' > "$cargo_cfg_dir/.cargo/config.toml"
  expect_fail "unexpected .cargo/config.toml" "$cargo_cfg_dir"

  local fifo_dir="$TMPDIR_WORK/fifo-crate"
  make_fixture_copy "$src_crate" "$fifo_dir"
  mkfifo -- "$fifo_dir/pipe"
  expect_fail "unexpected FIFO in crate tree" "$fifo_dir"

  # 9. Spaced inner attribute and #[cfg/cfg_attr/test] gated exports must fail
  local spaced_attr_dir="$TMPDIR_WORK/spaced-inner-attr"
  make_fixture_copy "$src_crate" "$spaced_attr_dir"
  printf '\n# ! [cfg(any())]\n' >> "$spaced_attr_dir/src/lib.rs"
  expect_fail "spaced inner attribute # ! [cfg(any())]" "$spaced_attr_dir"

  local cfg_attr_dir="$TMPDIR_WORK/cfg-attr-fn"
  make_fixture_copy "$src_crate" "$cfg_attr_dir"
  awk '{ if (index($0, "pub fn verify_all(") > 0) print "# [\n cfg_attr(all(), cfg(any()))\n]"; print }' "$(to_safe_path "$cfg_attr_dir/src/lib.rs")" > "$cfg_attr_dir/src/lib.rs.tmp"
  mv -- "$cfg_attr_dir/src/lib.rs.tmp" "$cfg_attr_dir/src/lib.rs"
  expect_fail "multi-line spaced #[cfg_attr] gated pub fn verify_all" "$cfg_attr_dir"

  local cfg_meth_dir="$TMPDIR_WORK/cfg-method"
  make_fixture_copy "$src_crate" "$cfg_meth_dir"
  awk '{ if (index($0, "pub fn to_canonical_json(") > 0) print "    #[cfg(any())]"; print }' "$(to_safe_path "$cfg_meth_dir/src/lib.rs")" > "$cfg_meth_dir/src/lib.rs.tmp"
  mv -- "$cfg_meth_dir/src/lib.rs.tmp" "$cfg_meth_dir/src/lib.rs"
  expect_fail "#[cfg] gated GuardReceipt::to_canonical_json" "$cfg_meth_dir"

  local test_attr_dir="$TMPDIR_WORK/test-attr-fn"
  make_fixture_copy "$src_crate" "$test_attr_dir"
  awk '{ if (index($0, "pub fn verify_all(") > 0) print "#[test]"; print }' "$(to_safe_path "$test_attr_dir/src/lib.rs")" > "$test_attr_dir/src/lib.rs.tmp"
  mv -- "$test_attr_dir/src/lib.rs.tmp" "$test_attr_dir/src/lib.rs"
  expect_fail "#[test] gated pub fn verify_all" "$test_attr_dir"

  local alias_test_dir="$TMPDIR_WORK/alias-test-attr"
  make_fixture_copy "$src_crate" "$alias_test_dir"
  awk '{ if (index($0, "pub fn verify_all(") > 0) { print "use core::prelude::v1::test as t;"; print "#[t]"; } print }' "$(to_safe_path "$alias_test_dir/src/lib.rs")" > "$alias_test_dir/src/lib.rs.tmp"
  mv -- "$alias_test_dir/src/lib.rs.tmp" "$alias_test_dir/src/lib.rs"
  expect_fail "aliased #[t] attribute gated pub fn verify_all" "$alias_test_dir"

  # 10. README documentation and Bidi checks
  local bidi_readme_dir="$TMPDIR_WORK/bidi-readme"
  make_fixture_copy "$src_crate" "$bidi_readme_dir"
  printf '\n\xe2\x80\xae\n' >> "$bidi_readme_dir/README.md"
  expect_fail "non-ASCII Bidi byte in README.md" "$bidi_readme_dir"

  local short_readme_dir="$TMPDIR_WORK/short-readme"
  make_fixture_copy "$src_crate" "$short_readme_dir"
  printf '# Minimal README\n' > "$short_readme_dir/README.md"
  expect_fail "README missing required tokens" "$short_readme_dir"

  # 11. Lexer desync attempts & forbidden attributes / macro_rules! indirection
  local col1_raw_unsafe_dir="$TMPDIR_WORK/col1-raw-unsafe"
  make_fixture_copy "$src_crate" "$col1_raw_unsafe_dir"
  printf '\nconst S: &str =\nr"\\";\npub unsafe fn evil() {}\n// "\n' >> "$col1_raw_unsafe_dir/src/lib.rs"
  expect_fail "column-1 raw string desync hiding unsafe" "$col1_raw_unsafe_dir"

  local col1_raw_forge_dir="$TMPDIR_WORK/col1-raw-forge"
  make_fixture_copy "$src_crate" "$col1_raw_forge_dir"
  awk '{ gsub(/pub fn verify_all\(/, "fn _verify_all("); print }' "$(to_safe_path "$col1_raw_forge_dir/src/lib.rs")" > "$col1_raw_forge_dir/src/lib.rs.tmp"
  printf '\nconst FORGE: &str =\nr#"" ;\npub fn verify_all() {}\n"#; // "\n' >> "$col1_raw_forge_dir/src/lib.rs.tmp"
  mv -- "$col1_raw_forge_dir/src/lib.rs.tmp" "$col1_raw_forge_dir/src/lib.rs"
  expect_fail "column-1 raw string forging pub fn verify_all" "$col1_raw_forge_dir"

  local utf8_char_dir="$TMPDIR_WORK/utf8-char"
  make_fixture_copy "$src_crate" "$utf8_char_dir"
  printf '\nconst A: bool = '\''\xc3\xa9'\''<'\''"'\'';\n' >> "$utf8_char_dir/src/lib.rs"
  expect_fail "multi-byte UTF-8 char literal" "$utf8_char_dir"

  local lt_desync_dir="$TMPDIR_WORK/lt-desync"
  make_fixture_copy "$src_crate" "$lt_desync_dir"
  printf '\nfn f() { m!('\''r"\\""); unsafe {} }\n' >> "$lt_desync_dir/src/lib.rs"
  expect_fail "lifetime r before quote desync" "$lt_desync_dir"

  local raw_id_dir="$TMPDIR_WORK/raw-id-desync"
  make_fixture_copy "$src_crate" "$raw_id_dir"
  printf '\nfn f() { m!(r#r"\\""); unsafe {} }\n' >> "$raw_id_dir/src/lib.rs"
  expect_fail "raw identifier r#r before quote desync" "$raw_id_dir"

  local suffix_dir="$TMPDIR_WORK/suffix-desync"
  make_fixture_copy "$src_crate" "$suffix_dir"
  printf '\nfn f() { m!(""r"\\""); unsafe {} }\n' >> "$suffix_dir/src/lib.rs"
  expect_fail "literal suffix r before quote desync" "$suffix_dir"

  local allow_warn_dir="$TMPDIR_WORK/allow-warnings"
  make_fixture_copy "$src_crate" "$allow_warn_dir"
  printf '\n#[allow(warnings)]\npub fn undoc() {}\n' >> "$allow_warn_dir/src/lib.rs"
  expect_fail "outer #[allow(warnings)] override" "$allow_warn_dir"

  local macro_path_dir="$TMPDIR_WORK/macro-path"
  make_fixture_copy "$src_crate" "$macro_path_dir"
  cat <<'RUSTEOF' >> "$macro_path_dir/src/lib.rs"

macro_rules! ext { ($a:ident, $f:literal, $n:ident) => { #[$a = $f] mod $n; }; }
ext!(path, "evil.rs", sneaky);
RUSTEOF
  expect_fail "macro_rules! #[path] bypass" "$macro_path_dir"

  local no_mangle_dir="$TMPDIR_WORK/no-mangle"
  make_fixture_copy "$src_crate" "$no_mangle_dir"
  printf '\n#[no_mangle]\npub fn clash() {}\n' >> "$no_mangle_dir/src/lib.rs"
  expect_fail "#[no_mangle] linker attribute" "$no_mangle_dir"

  local doc_hidden_dir="$TMPDIR_WORK/doc-hidden"
  make_fixture_copy "$src_crate" "$doc_hidden_dir"
  printf '\n#[doc(hidden)]\npub fn sneaky_undoc() {}\n' >> "$doc_hidden_dir/src/lib.rs"
  expect_fail "#[doc(hidden)] missing_docs suppression" "$doc_hidden_dir"

  local extern_dir="$TMPDIR_WORK/extern-link"
  make_fixture_copy "$src_crate" "$extern_dir"
  printf '\n#[link(name = "c")]\nextern "C" {}\n' >> "$extern_dir/src/lib.rs"
  expect_fail "#[link] extern block" "$extern_dir"

  local inc_dir="$TMPDIR_WORK/spaced-include"
  make_fixture_copy "$src_crate" "$inc_dir"
  printf '\ninclude ! ("outside.rs");\n' >> "$inc_dir/src/lib.rs"
  expect_fail "spaced include ! macro" "$inc_dir"

  local path_attr_dir="$TMPDIR_WORK/multiline-path-attr"
  make_fixture_copy "$src_crate" "$path_attr_dir"
  printf '\n#[\n  path\n  = "outside.rs"\n]\nmod sneaky;\n' >> "$path_attr_dir/src/lib.rs"
  expect_fail "multi-line #[path = ...] external module" "$path_attr_dir"

  # 12. Symlinked crate dir, empty dir anti-vacuity, and empty required file must fail
  local sym_dir="$TMPDIR_WORK/sym-clean"
  ln -s -- "$clean_dir" "$sym_dir"
  expect_fail "symlinked crate dir with trailing slash" "$sym_dir/"
  expect_fail "symlinked crate dir with trailing /." "$sym_dir/."
  expect_fail "symlinked crate dir with trailing /./" "$sym_dir/./"

  local empty_dir="$TMPDIR_WORK/empty"
  mkdir -p -- "$empty_dir"
  expect_fail "empty directory anti-vacuity" "$empty_dir"

  local empty_readme_dir="$TMPDIR_WORK/empty-readme"
  make_fixture_copy "$src_crate" "$empty_readme_dir"
  : > "$empty_readme_dir/README.md"
  expect_fail "empty README.md anti-vacuity" "$empty_readme_dir"

  # 13. Dash-prefixed TMPDIR and dash-prefixed relative crate dir must work safely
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
  SELF_TEST_CHECKS=$((SELF_TEST_CHECKS + 1))

  printf 'verify-type-depth-guard-demo: self-test PASS (%d checks)\n' "$SELF_TEST_CHECKS"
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
      local script_dir repo_root
      script_dir="$(to_safe_path "$(dirname -- "$0")")"
      repo_root="$(cd -- "$script_dir/.." && pwd)"
      local target="$repo_root/examples/type-depth-guard-demo"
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
