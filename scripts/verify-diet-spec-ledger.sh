#!/usr/bin/env bash
# Zero-Python structural verifier for examples/diet-spec-ledger (Refs #432, #675).
#
# Usage:
#   scripts/verify-diet-spec-ledger.sh --self-test
#   scripts/verify-diet-spec-ledger.sh --check [DIR]
set -euo pipefail
export LC_ALL=C
unset CDPATH

if [ -n "${AWK:-}" ]; then
  awk() {
    command "$AWK" "$@"
  }
fi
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
  while [ "${#p}" -gt 1 ] && [[ "$p" == */ ]]; do
    p="${p%/}"
  done
  case "$p" in
    /*) printf '%s' "$p" ;;
    *) printf './%s' "$p" ;;
  esac
}

make_work_dir() {
  local base="${TMPDIR:-/tmp}"
  if [[ "$base" == *$'\n'* ]] || [ -z "$base" ]; then
    printf 'verify-diet-spec-ledger: invalid TMPDIR\n' >&2
    return 1
  fi
  base="$(to_safe_path "$base")"
  mktemp -d -- "${base}/verify-diet-spec-ledger.XXXXXX"
}

check_awk_runtime() {
  CHECK_PROBE="diet-spec-ledger" awk '
  BEGIN {
    if (ENVIRON["CHECK_PROBE"] != "diet-spec-ledger") {
      printf("verify-diet-spec-ledger: awk ENVIRON probe failed\n") > "/dev/stderr"
      exit 1
    }
    exit 0
  }
  ' < /dev/null
}

require_regular_nonempty_file() {
  local path="$1"
  if [ -L "$path" ]; then
    printf 'verify-diet-spec-ledger: symlink not allowed: %q\n' "$path" >&2
    return 1
  fi
  if [ ! -f "$path" ]; then
    printf 'verify-diet-spec-ledger: missing required file: %q\n' "$path" >&2
    return 1
  fi
  if [ ! -s "$path" ]; then
    printf 'verify-diet-spec-ledger: empty required file (anti-vacuity): %q\n' "$path" >&2
    return 1
  fi
}

check_exact_file_tree() {
  local dir="$1"
  local safe_dir
  safe_dir="$(to_safe_path "$dir")"

  if [ -L "$safe_dir" ]; then
    printf 'verify-diet-spec-ledger: directory symlink not allowed: %q\n' "$dir" >&2
    return 1
  fi

  if [ -L "$safe_dir/target" ]; then
    printf 'verify-diet-spec-ledger: symlinked target/ not allowed: %q\n' "$safe_dir/target" >&2
    return 1
  fi
  if [ -e "$safe_dir/target" ] && [ ! -d "$safe_dir/target" ]; then
    printf 'verify-diet-spec-ledger: non-directory target entry not allowed: %q\n' "$safe_dir/target" >&2
    return 1
  fi

  local found_links
  found_links="$(cd -- "$safe_dir" && find . -path ./target -prune -o -type l -print)"
  if [ -n "$found_links" ]; then
    printf 'verify-diet-spec-ledger: symlinks not allowed inside crate: %s\n' "$found_links" >&2
    return 1
  fi

  local all_entries expected_all
  all_entries="$(cd -- "$safe_dir" && find . -mindepth 1 \( -path ./target -prune \) -o -print | LC_ALL=C sort)"
  expected_all="$(printf './Cargo.lock\n./Cargo.toml\n./README.md\n./src\n./src/lib.rs\n./src/main.rs')"
  if [ "$all_entries" != "$expected_all" ]; then
    printf 'verify-diet-spec-ledger: unexpected entry in crate tree (only src/ and the 5 expected files allowed)\n' >&2
    return 1
  fi

  local dirs expected_dirs
  dirs="$(cd -- "$safe_dir" && find . -mindepth 1 \( -path ./target -prune \) -o -type d -print | LC_ALL=C sort)"
  expected_dirs="./src"
  if [ "$dirs" != "$expected_dirs" ]; then
    printf 'verify-diet-spec-ledger: unexpected subdirectories (only src/ allowed)\n' >&2
    return 1
  fi

  local files expected_files
  files="$(cd -- "$safe_dir" && find . \( -path ./target -prune \) -o -type f -print | LC_ALL=C sort)"
  expected_files="$(printf './Cargo.lock\n./Cargo.toml\n./README.md\n./src/lib.rs\n./src/main.rs')"
  if [ "$files" != "$expected_files" ]; then
    printf 'verify-diet-spec-ledger: unexpected file tree (only Cargo.lock, Cargo.toml, README.md, src/lib.rs, src/main.rs allowed)\n' >&2
    return 1
  fi
}

check_cargo_toml() {
  local path="$1"
  local safe_path
  safe_path="$(to_safe_path "$path")"

  FNAME="$path" awk '
  function fail(msg) {
    printf("verify-diet-spec-ledger: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    aborted = 0
    section = ""
    has_workspace = 0
    has_name = 0
    has_version = 0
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
    if (line ~ /^[[:space:]]*name[[:space:]]*=[[:space:]]*"diet-spec-ledger"[[:space:]]*(#.*)?$/) {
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
    if (!has_workspace) {
      printf("verify-diet-spec-ledger: %s: missing standalone [workspace] section\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_name) {
      printf("verify-diet-spec-ledger: %s: missing package name = \"diet-spec-ledger\"\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_version) {
      printf("verify-diet-spec-ledger: %s: missing package version\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_edition) {
      printf("verify-diet-spec-ledger: %s: missing edition = \"2021\"\n", fname) > "/dev/stderr"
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
    printf("verify-diet-spec-ledger: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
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
    if (in_pkg && line == "name = \"diet-spec-ledger\"") {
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
      printf("verify-diet-spec-ledger: %s: expected lockfile version and 1 package (diet-spec-ledger), found version=%d pkg_count=%d saw_self=%d saw_pkg_version=%d\n", fname, saw_version, pkg_count, saw_self, saw_pkg_version) > "/dev/stderr"
      exit 1
    }
  }
  ' "$safe_path"
}

# Shared POSIX-portable stateful Rust lexer used by safety and export checks.
readonly RUST_LEXER_AWK='
  function is_ident_char(c) {
    if (c == "") return 0
    return (c ~ /^[A-Za-z0-9_]$/ || c !~ /^[\000-\177]$/)
  }
  function lex_line(s,    out, i, n, ch, nxt, prev, j, hashes, matched, k) {
    out = ""
    line_strs = ""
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
          cur_str = cur_str ch
        } else if (ch == "\\") {
          str_esc = 1
          cur_str = cur_str ch
        } else if (ch == "\"") {
          in_str = 0
          line_strs = line_strs "\034" cur_str "\034"
          cur_str = ""
          i++
          while (i <= n && is_ident_char(substr(s, i, 1))) i++
          out = out " "
          continue
        } else {
          cur_str = cur_str ch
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
          cur_str = ""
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
    if (in_str && !str_esc) {
      cur_str = cur_str "\n"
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
    printf("verify-diet-spec-ledger: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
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
      printf("verify-diet-spec-ledger: %s: unterminated literal/comment or unbalanced delimiters at EOF\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_forbid_unsafe) {
      printf("verify-diet-spec-ledger: %s: missing crate-root #![forbid(unsafe_code)]\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_deny_docs) {
      printf("verify-diet-spec-ledger: %s: missing crate-root #![deny(missing_docs)]\n", fname) > "/dev/stderr"
      exit 1
    }
  }
  ' "$safe_path"
}

check_lib_exports() {
  local path="$1"
  local safe_path
  safe_path="$(to_safe_path "$path")"

  local required_top="pub enum RequirementId,pub enum ComparisonOp,pub enum MetricCheck,pub enum RequirementVerdict,pub enum ReleaseVerdict,pub struct Waiver,pub struct EvaluatedLedger,pub enum LedgerError,pub struct Sha256,pub fn evaluate_ledger(,pub fn evaluate_ledger_with_limit(,pub fn verify_all("
  local required_methods="release_version,release_verdict,counts,requirements,canonical_json,receipt_sha256"

  FNAME="$path" REQUIRED_TOP="$required_top" REQUIRED_METHODS="$required_methods" awk "${RUST_LEXER_AWK}"'
  function fail(msg) {
    printf("verify-diet-spec-ledger: %s: %s\n", fname, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  function update_depths(s,    i, n, ch) {
    line_in_attr = (attr_depth > 0)
    line_top_attr = (attr_depth > 0 && attr_at_top)
    line_impl_attr = (attr_depth > 0 && attr_in_impl)
    line_req_attr = (attr_depth > 0 && attr_in_req_enum)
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
            attr_in_impl = (in_ledger_impl && depth == 1 && paren_depth == 0 && bracket_depth == 0)
            attr_in_req_enum = (in_req_enum && depth == 1 && paren_depth == 0 && bracket_depth == 0)
          }
          attr_depth++
          line_in_attr = 1
          if (attr_at_top) line_top_attr = 1
          if (attr_in_impl) line_impl_attr = 1
          if (attr_in_req_enum) line_req_attr = 1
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
            attr_in_impl = (in_ledger_impl && depth == 1 && paren_depth == 0 && bracket_depth == 0)
            attr_in_req_enum = (in_req_enum && depth == 1 && paren_depth == 0 && bracket_depth == 0)
          }
          attr_depth++
          line_in_attr = 1
          if (attr_at_top) line_top_attr = 1
          if (attr_in_impl) line_impl_attr = 1
          if (attr_in_req_enum) line_req_attr = 1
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
        if (depth == 0) {
          in_ledger_impl = 0
          in_req_enum = 0
          pending_impl_cfg = 0
          pending_req_cfg = 0
        }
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
          if (attr_depth == 0) {
            attr_at_top = 0
            attr_in_impl = 0
            attr_in_req_enum = 0
          }
        } else {
          bracket_depth--
        }
      }
    }
  }
  function at_top_level() {
    return (depth == 0 && paren_depth == 0 && bracket_depth == 0 && attr_depth == 0 && attr_pending == 0)
  }
  function at_impl_level() {
    return (in_ledger_impl && depth == 1 && paren_depth == 0 && bracket_depth == 0 && attr_depth == 0 && attr_pending == 0)
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    aborted = 0
    in_block = 0
    in_str = 0
    str_esc = 0
    cur_str = ""
    line_strs = ""
    in_raw = 0
    raw_hashes = 0
    depth = 0
    paren_depth = 0
    bracket_depth = 0
    attr_depth = 0
    attr_pending = 0
    attr_at_top = 0
    attr_in_impl = 0
    attr_in_req_enum = 0
    pending_cfg = 0
    pending_impl_cfg = 0
    pending_req_cfg = 0
    in_ledger_impl = 0
    in_req_enum = 0
    in_golden_const = 0
    found_golden_const = 0
    golden_declared_len = 0
    golden_struct_count = 0
    golden_digest_count = 0
    n_top = split(ENVIRON["REQUIRED_TOP"], req_top, ",")
    for (i = 1; i <= n_top; i++) {
      found_top[req_top[i]] = 0
    }
    n_meth = split(ENVIRON["REQUIRED_METHODS"], req_meth, ",")
    for (i = 1; i <= n_meth; i++) {
      found_meth[req_meth[i]] = 0
    }
    for (r = 1; r <= 13; r++) {
      found_req["R" r] = 0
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
    was_in_golden = in_golden_const
    if (was_top) {
      for (i = 1; i <= n_top; i++) {
        pat = req_top[i]
        esc = pat
        gsub(/\(/, "\\(", esc)
        if (substr(pat, length(pat), 1) == "(") {
          matched_pat = (code ~ "^[[:space:]]*" esc)
        } else {
          matched_pat = (code ~ "^[[:space:]]*" esc "([^A-Za-z0-9_]|$)")
        }
        if (matched_pat) {
          if (pending_cfg) {
            fail("required top-level export must not be gated by #[cfg/cfg_attr]: " pat)
          }
          found_top[pat] = 1
        }
      }
      if (code ~ /^[[:space:]]*const[[:space:]]+GOLDEN_EXPECTATIONS[[:space:]]*:/) {
        if (pending_cfg) {
          fail("GOLDEN_EXPECTATIONS must not be gated by #[cfg/cfg_attr]")
        }
        if (code !~ /^[[:space:]]*const[[:space:]]+GOLDEN_EXPECTATIONS[[:space:]]*:[[:space:]]*\[[[:space:]]*GoldenExpectation[[:space:]]*;[[:space:]]*[0-9]+[[:space:]]*\][[:space:]]*=[[:space:]]*\[[[:space:]]*$/) {
          fail("GOLDEN_EXPECTATIONS must directly initialize [GoldenExpectation; N] = [ without block initializer")
        }
        glen_str = code
        sub(/^[^;]*;[[:space:]]*/, "", glen_str)
        sub(/[[:space:]]*\].*$/, "", glen_str)
        golden_declared_len = glen_str + 0
        if (golden_declared_len < 4) {
          fail("GOLDEN_EXPECTATIONS array length must be >= 4, found " golden_declared_len)
        }
        in_golden_const = 1
        found_golden_const = 1
      }
      if (code ~ /^[[:space:]]*pub enum RequirementId[[:space:]]*\{/) {
        if (!pending_cfg) {
          in_req_enum = 1
        }
      }
      if (code ~ /^[[:space:]]*impl[[:space:]]+EvaluatedLedger[[:space:]]*\{/) {
        if (!pending_cfg) {
          in_ledger_impl = 1
        }
      }
      if (code ~ /^[[:space:]]*(pub[[:space:]]+)?(fn|struct|enum|const|static|mod|trait|type|impl|use)([^A-Za-z0-9_]|$)/) {
        pending_cfg = 0
      }
    } else if (was_impl) {
      for (i = 1; i <= n_meth; i++) {
        mname = req_meth[i]
        if (code ~ "^[[:space:]]*pub (const )?fn " mname "\\(") {
          if (pending_impl_cfg) {
            fail("required EvaluatedLedger method must not be gated by #[cfg/cfg_attr]: pub fn " mname "(")
          }
          found_meth[mname] = 1
        }
      }
      if (code ~ /^[[:space:]]*(pub[[:space:]]+)?(const[[:space:]]+)?(fn|const|type)([^A-Za-z0-9_]|$)/) {
        pending_impl_cfg = 0
      }
    } else if (in_req_enum && depth == 1 && paren_depth == 0 && bracket_depth == 0 && attr_depth == 0) {
      for (r = 1; r <= 13; r++) {
        if (code ~ "^[[:space:]]*R" r "[[:space:]]*=[[:space:]]*" r "[[:space:]]*,[[:space:]]*$") {
          if (pending_req_cfg) {
            fail("required RequirementId variant must not be gated by #[cfg/cfg_attr]: R" r)
          }
          found_req["R" r] = 1
        }
      }
      if (code ~ /^[[:space:]]*[A-Za-z_][A-Za-z0-9_]*[[:space:]]*(=|,)/) {
        pending_req_cfg = 0
      }
    }
    if (was_in_golden && in_golden_const) {
      if (code ~ /(^|[^A-Za-z0-9_])(let|fn|if|else|match|const|static|loop|while)([^A-Za-z0-9_]|$)/) {
        fail("disallowed expression or statement inside GOLDEN_EXPECTATIONS initializer")
      }
      if (code ~ /[()]/ || index(code, "..") > 0) {
        fail("disallowed tuple, call, or range syntax inside GOLDEN_EXPECTATIONS initializer")
      }
      if (code ~ /;/ && code !~ /^[[:space:]]*\][[:space:]]*;[[:space:]]*$/) {
        fail("disallowed semicolon inside GOLDEN_EXPECTATIONS initializer")
      }
      if (code ~ /^[[:space:]]*GoldenExpectation[[:space:]]*\{[[:space:]]*$/) {
        golden_struct_count++
      }
    }
    if (in_golden_const && code ~ /(^|[^A-Za-z0-9_])sha256([^A-Za-z0-9_]|$)/) {
      if (code !~ /^[[:space:]]*sha256[[:space:]]*:[[:space:]]*,?[[:space:]]*$/) {
        fail("malformed sha256 field in GOLDEN_EXPECTATIONS: " line)
      }
      n_s = split(line_strs, s_parts, "\034")
      if (n_s != 3) {
        fail("expected single string literal for sha256 in GOLDEN_EXPECTATIONS: " line)
      }
      hex = s_parts[2]
      if (length(hex) != 64 || hex !~ /^[0-9a-f]+$/) {
        fail("golden SHA-256 digest must be 64 lowercase hex characters: " hex)
      }
      if (hex == "0000000000000000000000000000000000000000000000000000000000000000") {
        fail("placeholder zero SHA-256 digest not allowed in GOLDEN_EXPECTATIONS")
      }
      golden_digest_count++
    }
    update_depths(code)
    if ((was_in_golden || in_golden_const) && line_in_attr && code ~ /(^|[^A-Za-z0-9_])(cfg|cfg_attr)([^A-Za-z0-9_]|$)/) {
      fail("GOLDEN_EXPECTATIONS entries must not be gated by #[cfg/cfg_attr]")
    }
    if (in_golden_const && depth == 0 && paren_depth == 0 && bracket_depth == 0 && code ~ /;[[:space:]]*$/) {
      in_golden_const = 0
    }
    if (line_top_attr && code ~ /(^|[^A-Za-z0-9_])(cfg|cfg_attr)([^A-Za-z0-9_]|$)/) {
      pending_cfg = 1
    }
    if (line_impl_attr && code ~ /(^|[^A-Za-z0-9_])(cfg|cfg_attr)([^A-Za-z0-9_]|$)/) {
      pending_impl_cfg = 1
    }
    if (line_req_attr && code ~ /(^|[^A-Za-z0-9_])(cfg|cfg_attr)([^A-Za-z0-9_]|$)/) {
      pending_req_cfg = 1
    }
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
    for (i = 1; i <= n_meth; i++) {
      mname = req_meth[i]
      if (!found_meth[mname]) {
        fail("missing required EvaluatedLedger method: pub fn " mname "(")
      }
    }
    for (r = 1; r <= 13; r++) {
      if (!found_req["R" r]) {
        fail("missing requirement variant in RequirementId: R" r)
      }
    }
    if (!found_golden_const || golden_declared_len < 4 || golden_struct_count != golden_declared_len || golden_digest_count != golden_declared_len) {
      fail("expected GOLDEN_EXPECTATIONS with exact declared length N >= 4 matching struct entries and frozen non-zero SHA-256 digests, declared=" golden_declared_len " structs=" golden_struct_count " digests=" golden_digest_count)
    }
  }
  ' "$safe_path"
}

check_main_cli() {
  local path="$1"
  local safe_path
  safe_path="$(to_safe_path "$path")"

  FNAME="$path" awk "${RUST_LEXER_AWK}"'
  function fail(msg) {
    printf("verify-diet-spec-ledger: %s: %s\n", fname, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  function check_all_target_occurrences(s,    rem, pos, mlen, before, after) {
    rem = s
    while (match(rem, /(verify_all|evaluate_golden_scenarios)/)) {
      pos = RSTART
      mlen = RLENGTH
      before = substr(rem, 1, pos - 1)
      after = substr(rem, pos + mlen)
      if ((before == "" || !is_ident_char(substr(before, length(before), 1))) && (after == "" || !is_ident_char(substr(after, 1, 1)))) {
        if (!line_in_main_body) {
          fail("verify_all/evaluate_golden_scenarios may only be called inside fn main() in src/main.rs")
        }
        if (before ~ /[.:&][[:space:]]*$/) {
          fail("method/path/reference form of verify_all/evaluate_golden_scenarios not allowed in src/main.rs")
        }
        if (before ~ /(^|[^A-Za-z0-9_])(fn|struct|enum|const|static|type|let|mut|for|ref|in)[[:space:]]*$/) {
          fail("binding/item declaration shadowing verify_all/evaluate_golden_scenarios not allowed in src/main.rs")
        }
        if (before ~ /^[[:space:]]*$/ && last_kw ~ /^(fn|struct|enum|const|static|type|let|mut|for|ref|in)$/) {
          fail("multi-line binding/item declaration shadowing verify_all/evaluate_golden_scenarios not allowed in src/main.rs")
        }
        if (after !~ /^[[:space:]]*\([[:space:]]*\)/) {
          fail("non-call reference or binding of verify_all/evaluate_golden_scenarios not allowed in src/main.rs")
        }
      }
      rem = after
    }
  }
  function update_depths(s,    i, n, ch) {
    line_in_attr = (attr_depth > 0)
    line_top_attr = (attr_depth > 0 && attr_at_top)
    line_entered_cfg_test = 0
    line_in_fn_body = in_fn_body
    line_in_main_body = in_main_body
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
          }
          attr_depth++
          line_in_attr = 1
          if (attr_at_top) line_top_attr = 1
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
          }
          attr_depth++
          line_in_attr = 1
          if (attr_at_top) line_top_attr = 1
          continue
        } else {
          attr_pending = 0
        }
      }
      if (ch == "#") {
        attr_pending = 1
      } else if (ch == "{") {
        depth++
        if (in_cfg_test_pending && depth == 1) {
          in_cfg_test_pending = 0
          in_cfg_test_body = 1
          line_entered_cfg_test = 1
        } else if (in_main_pending && depth == 1) {
          in_main_pending = 0
          in_fn_pending = 0
          in_main_body = 1
          in_fn_body = 1
          line_in_main_body = 1
          line_in_fn_body = 1
        } else if (in_fn_pending && depth == 1) {
          in_fn_pending = 0
          in_fn_body = 1
          line_in_fn_body = 1
        }
      } else if (ch == "}") {
        depth--
        if (depth == 0) {
          if (in_cfg_test_body) {
            in_cfg_test_body = 0
            after_cfg_test = 1
            if (substr(s, i + 1) !~ /^[[:space:]]*$/) {
              fail("unexpected trailing code after #[cfg(test)] mod tests closing brace")
            }
          }
          in_fn_body = 0
          in_main_body = 0
        }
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
          if (attr_depth == 0) {
            attr_at_top = 0
          }
        } else {
          bracket_depth--
        }
      }
    }
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    aborted = 0
    in_block = 0
    in_str = 0
    str_esc = 0
    cur_str = ""
    line_strs = ""
    in_raw = 0
    raw_hashes = 0
    depth = 0
    paren_depth = 0
    bracket_depth = 0
    attr_depth = 0
    attr_pending = 0
    attr_at_top = 0
    in_cfg_test_pending = 0
    in_cfg_test_body = 0
    after_cfg_test = 0
    in_fn_pending = 0
    in_fn_body = 0
    in_main_pending = 0
    in_main_body = 0
    last_kw = ""
    has_main = 0
    has_crate_import = 0
    has_verify_all = 0
    has_print_digests = 0
    has_help = 0
    has_verify_call = 0
    has_eval_call = 0
  }
  {
    line = $0
    sub(/\r$/, "", line)
    if (line ~ /[^\011\040-\176]/) {
      fail("non-ASCII or control byte not allowed in Rust source")
    }
    code = lex_line(line)
    if (after_cfg_test && code !~ /^[[:space:]]*$/) {
      fail("unexpected code after #[cfg(test)] mod tests in src/main.rs")
    }
    was_top = (depth == 0 && paren_depth == 0 && bracket_depth == 0 && attr_depth == 0 && attr_pending == 0)
    was_depth = depth
    if (was_top && in_cfg_test_pending) {
      if (code ~ /^[[:space:]]*mod[[:space:]]+tests[[:space:]]*($|\{)/ || code ~ /^[[:space:]]*\{/) {
        # Allowed: top-level #[cfg(test)] mod tests { ... }
      } else if (code !~ /^[[:space:]]*$/) {
        fail("top-level #[cfg(test)] in src/main.rs may only gate mod tests")
      }
    }
    is_crate_import_line = 0
    if (was_top && !in_cfg_test_pending && !in_cfg_test_body) {
      if (code ~ /^[[:space:]]*use[[:space:]]+diet_spec_ledger::\{[[:space:]]*(evaluate_golden_scenarios[[:space:]]*,[[:space:]]*verify_all|verify_all[[:space:]]*,[[:space:]]*evaluate_golden_scenarios)[[:space:]]*\};[[:space:]]*$/) {
        has_crate_import = 1
        is_crate_import_line = 1
      }
      if (code ~ /^[[:space:]]*fn[[:space:]]+_/) {
        fail("leading-underscore dead-code-suppressed fn not allowed in src/main.rs")
      }
      if (last_kw == "fn" && code ~ /^[[:space:]]*_/) {
        fail("multi-line leading-underscore fn not allowed in src/main.rs")
      }
      if (code ~ /^[[:space:]]*fn[[:space:]]+main[[:space:]]*\(/) {
        has_main = 1
        in_main_pending = 1
      }
      if (code ~ /^[[:space:]]*fn[[:space:]]+[A-Za-z][A-Za-z0-9_]*[[:space:]]*(<|\()/) {
        in_fn_pending = 1
      }
    }
    was_in_cfg_test = (in_cfg_test_pending || in_cfg_test_body)
    update_depths(code)
    if (line_in_attr && !was_in_cfg_test && !in_cfg_test_body) {
      if (was_top && code ~ /^[[:space:]]*#!\[forbid\(unsafe_code\)\][[:space:]]*$/) {
        # Allowed crate-root inner attribute
      } else if (was_top && code ~ /^[[:space:]]*#!\[deny\(missing_docs\)\][[:space:]]*$/) {
        # Allowed crate-root inner attribute
      } else if (was_top && code ~ /^[[:space:]]*#\[cfg\(test\)\][[:space:]]*$/) {
        in_cfg_test_pending = 1
      } else {
        fail("disallowed attribute outside #[cfg(test)] mod tests in src/main.rs: " line)
      }
    }
    if (!was_in_cfg_test && !line_entered_cfg_test && !in_cfg_test_pending && !in_cfg_test_body && !after_cfg_test && !line_in_attr) {
      if (code ~ /(^|[^A-Za-z0-9_])pub([^A-Za-z0-9_]|$)/) {
        fail("unexpected pub keyword in binary crate src/main.rs")
      }
      if (code ~ /(^|[^A-Za-z0-9_])as([^A-Za-z0-9_]|$)/) {
        fail("unexpected as aliasing/cast outside #[cfg(test)] in src/main.rs")
      }
      if (code ~ /(^|[^A-Za-z0-9_])(fn|struct|enum|const|static|type)[[:space:]]+(verify_all|evaluate_golden_scenarios)([^A-Za-z0-9_]|$)/) {
        fail("local item shadowing diet_spec_ledger export not allowed in src/main.rs")
      }
      if (last_kw ~ /^(fn|struct|enum|const|static|type|let|mut|for|ref|in)$/ && code ~ /^[[:space:]]*(mut[[:space:]]+)?(verify_all|evaluate_golden_scenarios)([^A-Za-z0-9_]|$)/) {
        fail("multi-line item/let shadowing diet_spec_ledger export not allowed in src/main.rs")
      }
      if (!is_crate_import_line) {
        check_all_target_occurrences(code)
      }
    }
    body_part = ""
    if (was_depth >= 1) {
      body_part = code
    } else if (index(code, "{") > 0) {
      body_part = substr(code, index(code, "{") + 1)
    }
    if (!was_in_cfg_test && !line_entered_cfg_test && !in_cfg_test_pending && !in_cfg_test_body && !after_cfg_test && !line_in_attr && line_in_fn_body) {
      if (body_part != "" && body_part ~ /(^|[^A-Za-z0-9_])(fn|const|static|struct|enum|type|trait|impl|mod|use)([^A-Za-z0-9_]|$)/) {
        fail("nested item declaration not allowed inside active function body in src/main.rs")
      }
      if (index(line_strs, "\034--verify-all\034") > 0) has_verify_all = 1
      if (index(line_strs, "\034--print-digests\034") > 0) has_print_digests = 1
      if (index(line_strs, "\034--help\034") > 0) has_help = 1
    }
    if (!was_in_cfg_test && !line_entered_cfg_test && !in_cfg_test_pending && !in_cfg_test_body && !after_cfg_test && !line_in_attr && line_in_main_body) {
      if ((last_kw == "let" || last_kw == "mut") && code ~ /^[[:space:]]*(mut[[:space:]]+)?(\([[:space:]]*)*_/) {
        fail("multi-line discarded let _ not allowed inside fn main() in src/main.rs")
      }
      if (body_part != "" && (body_part ~ /(^|[^A-Za-z0-9_])_[A-Za-z0-9_]*/ || index(body_part, "|") > 0)) {
        fail("wildcard/leading-underscore binding or closure not allowed inside fn main() in src/main.rs")
      }
      if (body_part ~ /(^|[^A-Za-z0-9_.:])verify_all[[:space:]]*\([[:space:]]*\)/) has_verify_call = 1
      if (body_part ~ /(^|[^A-Za-z0-9_.:])evaluate_golden_scenarios[[:space:]]*\([[:space:]]*\)/) has_eval_call = 1
    }
    if (code !~ /^[[:space:]]*$/) {
      if (code ~ /(^|[^A-Za-z0-9_])(fn|struct|enum|const|static|type|let|mut|for|ref|in)[[:space:]]*$/) {
        tmp_kw = code
        sub(/^.*[^A-Za-z0-9_]/, "", tmp_kw)
        sub(/[[:space:]]*$/, "", tmp_kw)
        last_kw = tmp_kw
      } else {
        last_kw = ""
      }
    }
  }
  END {
    if (aborted) exit 1
    if (in_str != 0 || in_raw != 0 || in_block != 0 || depth != 0 || paren_depth != 0 || bracket_depth != 0 || attr_depth != 0 || attr_pending != 0) {
      fail("unterminated literal/comment or unbalanced delimiters at EOF")
    }
    if (!has_main) {
      fail("src/main.rs missing unconditional fn main()")
    }
    if (!has_crate_import) {
      fail("src/main.rs missing top-level use diet_spec_ledger:: import")
    }
    if (!has_verify_all || !has_print_digests || !has_help) {
      fail("src/main.rs missing required active CLI flag handling (--verify-all, --print-digests, --help)")
    }
    if (!has_verify_call || !has_eval_call) {
      fail("src/main.rs missing active verify_all() or evaluate_golden_scenarios() calls")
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
    printf("verify-diet-spec-ledger: %s: %s\n", fname, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    aborted = 0
    has_r1_r13 = 0
    has_waiver = 0
    has_sha256 = 0
    has_verify = 0
    has_digests = 0
  }
  {
    if (index($0, "R1") > 0 && index($0, "R13") > 0) has_r1_r13 = 1
    if (index($0, "ApprovedWithWaiver") > 0) has_waiver = 1
    if (index($0, "SHA-256") > 0) has_sha256 = 1
    if (index($0, "--verify-all") > 0) has_verify = 1
    if (index($0, "--print-digests") > 0) has_digests = 1
  }
  END {
    if (aborted) exit 1
    if (!has_r1_r13 || !has_waiver || !has_sha256 || !has_verify || !has_digests) {
      fail("README missing required documentation (R1..R13, ApprovedWithWaiver, SHA-256, --verify-all, --print-digests)")
    }
  }
  ' "$safe_path"
}

run_check() {
  local dir="$1"

  check_awk_runtime || return 1

  if [[ "$dir" == *$'\n'* ]] || [ -z "$dir" ]; then
    printf 'verify-diet-spec-ledger: invalid directory argument: %q\n' "$dir" >&2
    return 1
  fi
  local safe_dir
  safe_dir="$(to_safe_path "$dir")"
  if [ ! -d "$safe_dir" ]; then
    printf 'verify-diet-spec-ledger: directory does not exist: %q\n' "$dir" >&2
    return 1
  fi

  check_exact_file_tree "$dir" || return 1

  local file_count=0
  local f
  for f in "$safe_dir/Cargo.toml" "$safe_dir/Cargo.lock" "$safe_dir/README.md" "$safe_dir/src/lib.rs" "$safe_dir/src/main.rs"; do
    require_regular_nonempty_file "$f" || return 1
    file_count=$((file_count + 1))
  done
  if [ "$file_count" -ne 5 ]; then
    printf 'verify-diet-spec-ledger: anti-vacuity check failed (file_count=%d)\n' "$file_count" >&2
    return 1
  fi

  check_cargo_toml "$safe_dir/Cargo.toml" || return 1
  check_cargo_lock "$safe_dir/Cargo.lock" || return 1
  check_rust_safety_attrs "$safe_dir/src/lib.rs" || return 1
  check_rust_safety_attrs "$safe_dir/src/main.rs" || return 1
  check_lib_exports "$safe_dir/src/lib.rs" || return 1
  check_main_cli "$safe_dir/src/main.rs" || return 1
  check_readme "$safe_dir/README.md" || return 1

  printf 'verify-diet-spec-ledger: OK (%s: %d files verified)\n' "$dir" "$file_count"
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
    printf 'verify-diet-spec-ledger: self-test FAILED (expected rejection for %s)\n' "$label" >&2
    return 1
  fi
  SELF_TEST_CHECKS=$((SELF_TEST_CHECKS + 1))
}

run_self_test() {
  local repo_root
  repo_root="$(cd -- "$(dirname -- "$0")/.." && pwd)"
  local src_crate="$repo_root/examples/diet-spec-ledger"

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

  # 2. Glob metacharacters in crate dir name must never over-prune src/target or under-prune target/
  local star_dir="$TMPDIR_WORK/ledger*"
  make_fixture_copy "$src_crate" "$star_dir"
  mkdir -p -- "$star_dir/src/target"
  printf 'pub fn hidden() {}\n' > "$star_dir/src/target/mod.rs"
  expect_fail "glob-star dir hiding src/target/mod.rs" "$star_dir"

  local bracket_dir="$TMPDIR_WORK/ledger[1]"
  make_fixture_copy "$src_crate" "$bracket_dir"
  mkdir -p -- "$bracket_dir/target/debug"
  printf 'artifact\n' > "$bracket_dir/target/debug/stamp"
  run_check "$bracket_dir" >/dev/null
  SELF_TEST_CHECKS=$((SELF_TEST_CHECKS + 1))

  # 3. Missing required top-level function, method, requirement variant, and golden digest must fail
  local missing_fn_dir="$TMPDIR_WORK/missing-fn"
  make_fixture_copy "$src_crate" "$missing_fn_dir"
  awk '{ gsub(/pub fn verify_all\(/, "fn _verify_all("); print }' "$(to_safe_path "$missing_fn_dir/src/lib.rs")" > "$missing_fn_dir/src/lib.rs.tmp"
  mv -- "$missing_fn_dir/src/lib.rs.tmp" "$missing_fn_dir/src/lib.rs"
  expect_fail "missing pub fn verify_all" "$missing_fn_dir"

  local missing_eval_dir="$TMPDIR_WORK/missing-eval"
  make_fixture_copy "$src_crate" "$missing_eval_dir"
  awk '{ gsub(/pub fn evaluate_ledger\(/, "fn _evaluate_ledger("); print }' "$(to_safe_path "$missing_eval_dir/src/lib.rs")" > "$missing_eval_dir/src/lib.rs.tmp"
  mv -- "$missing_eval_dir/src/lib.rs.tmp" "$missing_eval_dir/src/lib.rs"
  expect_fail "missing pub fn evaluate_ledger" "$missing_eval_dir"

  local missing_meth_dir="$TMPDIR_WORK/missing-method"
  make_fixture_copy "$src_crate" "$missing_meth_dir"
  awk '{ gsub(/pub fn canonical_json\(/, "fn _canonical_json("); print }' "$(to_safe_path "$missing_meth_dir/src/lib.rs")" > "$missing_meth_dir/src/lib.rs.tmp"
  mv -- "$missing_meth_dir/src/lib.rs.tmp" "$missing_meth_dir/src/lib.rs"
  expect_fail "missing EvaluatedLedger::canonical_json" "$missing_meth_dir"

  local missing_r13_dir="$TMPDIR_WORK/missing-r13"
  make_fixture_copy "$src_crate" "$missing_r13_dir"
  awk '{ gsub(/R13 = 13,/, "R99 = 99,"); print }' "$(to_safe_path "$missing_r13_dir/src/lib.rs")" > "$missing_r13_dir/src/lib.rs.tmp"
  mv -- "$missing_r13_dir/src/lib.rs.tmp" "$missing_r13_dir/src/lib.rs"
  expect_fail "missing RequirementId::R13" "$missing_r13_dir"

  local zero_digest_dir="$TMPDIR_WORK/zero-digest"
  make_fixture_copy "$src_crate" "$zero_digest_dir"
  awk '{ gsub(/sha256: "[0-9a-f]+",/, "sha256: \"0000000000000000000000000000000000000000000000000000000000000000\","); print }' "$(to_safe_path "$zero_digest_dir/src/lib.rs")" > "$zero_digest_dir/src/lib.rs.tmp"
  mv -- "$zero_digest_dir/src/lib.rs.tmp" "$zero_digest_dir/src/lib.rs"
  expect_fail "placeholder zero SHA-256 golden digest" "$zero_digest_dir"

  local comment_digest_dir="$TMPDIR_WORK/comment-digest"
  make_fixture_copy "$src_crate" "$comment_digest_dir"
  awk '{ gsub(/sha256: "[0-9a-f]+",/, "sha256: \"0000000000000000000000000000000000000000000000000000000000000000\", // bypass"); print }' "$(to_safe_path "$comment_digest_dir/src/lib.rs")" > "$comment_digest_dir/src/lib.rs.tmp"
  printf '\n/*\nsha256: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",\nsha256: "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",\nsha256: "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc",\nsha256: "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd",\n*/\n' >> "$comment_digest_dir/src/lib.rs.tmp"
  mv -- "$comment_digest_dir/src/lib.rs.tmp" "$comment_digest_dir/src/lib.rs"
  expect_fail "trailing-comment zero digest + block-comment fake digests" "$comment_digest_dir"

  local cfg_r13_dir="$TMPDIR_WORK/cfg-r13"
  make_fixture_copy "$src_crate" "$cfg_r13_dir"
  awk '{ if (index($0, "R13 = 13,") > 0) print "    #[cfg(any())]"; print }' "$(to_safe_path "$cfg_r13_dir/src/lib.rs")" > "$cfg_r13_dir/src/lib.rs.tmp"
  mv -- "$cfg_r13_dir/src/lib.rs.tmp" "$cfg_r13_dir/src/lib.rs"
  expect_fail "#[cfg(any())] gated RequirementId::R13 variant" "$cfg_r13_dir"

  # 4. Missing or comment-only CLI flags in src/main.rs must fail
  local missing_cli_dir="$TMPDIR_WORK/missing-cli"
  make_fixture_copy "$src_crate" "$missing_cli_dir"
  awk '{ gsub(/--print-digests/, "--print-other"); print }' "$(to_safe_path "$missing_cli_dir/src/main.rs")" > "$missing_cli_dir/src/main.rs.tmp"
  mv -- "$missing_cli_dir/src/main.rs.tmp" "$missing_cli_dir/src/main.rs"
  expect_fail "missing --print-digests in src/main.rs" "$missing_cli_dir"

  local comment_cli_dir="$TMPDIR_WORK/comment-cli"
  make_fixture_copy "$src_crate" "$comment_cli_dir"
  cat <<'RUSTEOF' > "$comment_cli_dir/src/main.rs"
//! Gutted CLI.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
// "--verify-all" "--print-digests" "--help"
fn main() {}
RUSTEOF
  expect_fail "comment-only CLI flags in gutted src/main.rs" "$comment_cli_dir"

  local cfg_test_cli_dir="$TMPDIR_WORK/cfg-test-cli"
  make_fixture_copy "$src_crate" "$cfg_test_cli_dir"
  cat <<'RUSTEOF' > "$cfg_test_cli_dir/src/main.rs"
//! Test-only CLI flags.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
fn main() {}
#[cfg(test)]
mod tests {
    const FLAGS: [&str; 3] = ["--verify-all", "--print-digests", "--help"];
}
RUSTEOF
  expect_fail "#[cfg(test)]-only CLI flags in src/main.rs" "$cfg_test_cli_dir"

  local single_line_cfg_cli_dir="$TMPDIR_WORK/single-line-cfg-cli"
  make_fixture_copy "$src_crate" "$single_line_cfg_cli_dir"
  cat <<'RUSTEOF' > "$single_line_cfg_cli_dir/src/main.rs"
//! Single-line cfg(test) CLI flags.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
fn main() {}
#[cfg(test)] mod tests { const FLAGS: [&str; 3] = ["--verify-all", "--print-digests", "--help"]; }
RUSTEOF
  expect_fail "single-line #[cfg(test)] CLI flags in src/main.rs" "$single_line_cfg_cli_dir"

  local allman_cfg_cli_dir="$TMPDIR_WORK/allman-cfg-cli"
  make_fixture_copy "$src_crate" "$allman_cfg_cli_dir"
  cat <<'RUSTEOF' > "$allman_cfg_cli_dir/src/main.rs"
//! Allman-brace cfg(test) CLI flags.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
fn main() {}
#[cfg(test)]
mod tests
{
    const FLAGS: [&str; 3] = ["--verify-all", "--print-digests", "--help"];
}
RUSTEOF
  expect_fail "Allman-brace #[cfg(test)] CLI flags in src/main.rs" "$allman_cfg_cli_dir"

  local nested_cfg_cli_dir="$TMPDIR_WORK/nested-cfg-cli"
  make_fixture_copy "$src_crate" "$nested_cfg_cli_dir"
  cat <<'RUSTEOF' > "$nested_cfg_cli_dir/src/main.rs"
//! Nested cfg(any()) CLI flags.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
fn main() {
    #[cfg(any())]
    let _ = ("--verify-all", "--print-digests", "--help");
}
RUSTEOF
  expect_fail "nested #[cfg(any())] CLI flags in fn main()" "$nested_cfg_cli_dir"

  local cfg_golden_dir="$TMPDIR_WORK/cfg-golden"
  make_fixture_copy "$src_crate" "$cfg_golden_dir"
  awk '{ if (index($0, "GoldenExpectation {") > 0) print "    #[cfg(any())]"; print }' "$(to_safe_path "$cfg_golden_dir/src/lib.rs")" > "$cfg_golden_dir/src/lib.rs.tmp"
  mv -- "$cfg_golden_dir/src/lib.rs.tmp" "$cfg_golden_dir/src/lib.rs"
  expect_fail "#[cfg(any())] gated GOLDEN_EXPECTATIONS entry" "$cfg_golden_dir"

  local paren_digest_dir="$TMPDIR_WORK/paren-digest"
  make_fixture_copy "$src_crate" "$paren_digest_dir"
  awk '{ gsub(/sha256: "[0-9a-f]+",/, "sha256: (\"0000000000000000000000000000000000000000000000000000000000000000\"),"); print }' "$(to_safe_path "$paren_digest_dir/src/lib.rs")" > "$paren_digest_dir/src/lib.rs.tmp"
  mv -- "$paren_digest_dir/src/lib.rs.tmp" "$paren_digest_dir/src/lib.rs"
  expect_fail "parenthesized zero SHA-256 digest in GOLDEN_EXPECTATIONS" "$paren_digest_dir"

  local split_sha_dir="$TMPDIR_WORK/split-sha-field"
  make_fixture_copy "$src_crate" "$split_sha_dir"
  awk '{ if (index($0, "const GOLDEN_EXPECTATIONS") > 0) in_g = 1; if (in_g && !done && index($0, "sha256:") > 0) { print "        sha256\n            : \"0000000000000000000000000000000000000000000000000000000000000000\","; done = 1; next } print }' "$(to_safe_path "$split_sha_dir/src/lib.rs")" > "$split_sha_dir/src/lib.rs.tmp"
  mv -- "$split_sha_dir/src/lib.rs.tmp" "$split_sha_dir/src/lib.rs"
  expect_fail "multi-line split sha256 field in GOLDEN_EXPECTATIONS" "$split_sha_dir"

  local closing_cfg_golden_dir="$TMPDIR_WORK/closing-cfg-golden"
  make_fixture_copy "$src_crate" "$closing_cfg_golden_dir"
  awk '{ if (index($0, "const GOLDEN_EXPECTATIONS") > 0) in_g = 1; if (in_g && $0 == "];") { print "    #[cfg(any())] GOLDEN_EXPECTATIONS[0]];"; in_g = 0; next } print }' "$(to_safe_path "$closing_cfg_golden_dir/src/lib.rs")" > "$closing_cfg_golden_dir/src/lib.rs.tmp"
  mv -- "$closing_cfg_golden_dir/src/lib.rs.tmp" "$closing_cfg_golden_dir/src/lib.rs"
  expect_fail "closing-line #[cfg(any())] in GOLDEN_EXPECTATIONS" "$closing_cfg_golden_dir"

  local oneline_mod_cli_dir="$TMPDIR_WORK/oneline-mod-cli"
  make_fixture_copy "$src_crate" "$oneline_mod_cli_dir"
  cat <<'RUSTEOF' > "$oneline_mod_cli_dir/src/main.rs"
//! Single-line mod tests CLI flags.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
fn main() {}
#[cfg(test)]
mod tests { const FLAGS: [&str; 3] = ["--verify-all", "--print-digests", "--help"]; }
RUSTEOF
  expect_fail "single-line mod tests under #[cfg(test)] in src/main.rs" "$oneline_mod_cli_dir"

  local doc_attr_cli_dir="$TMPDIR_WORK/doc-attr-cli"
  make_fixture_copy "$src_crate" "$doc_attr_cli_dir"
  cat <<'RUSTEOF' > "$doc_attr_cli_dir/src/main.rs"
//! Doc-attr CLI flags decoy.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
#[doc = "--verify-all"]
#[doc = "--print-digests"]
#[doc = "--help"]
fn main() {}
RUSTEOF
  expect_fail "#[doc = ...] decoy CLI flags in src/main.rs" "$doc_attr_cli_dir"

  local multiline_cli_dir="$TMPDIR_WORK/multiline-cli"
  make_fixture_copy "$src_crate" "$multiline_cli_dir"
  cat <<'RUSTEOF' > "$multiline_cli_dir/src/main.rs"
//! Multi-line split CLI flags decoy.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
fn main() {
    let _ = "--verify-
all";
    let _ = "--print-
digests";
    let _ = "--he
lp";
    let _ = diet_spec_ledger::verify_all();
    let _ = diet_spec_ledger::evaluate_golden_scenarios();
}
RUSTEOF
  expect_fail "multi-line newline-split CLI flags in src/main.rs" "$multiline_cli_dir"

  local const_decoy_cli_dir="$TMPDIR_WORK/const-decoy-cli"
  make_fixture_copy "$src_crate" "$const_decoy_cli_dir"
  cat <<'RUSTEOF' > "$const_decoy_cli_dir/src/main.rs"
//! Dead const block decoy.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
const _DECOY: [&str; 3] = {
    ["--verify-all", "--print-digests", "--help"]
};
fn main() {}
RUSTEOF
  expect_fail "dead const block CLI decoy with empty fn main()" "$const_decoy_cli_dir"

  local zero_len_golden_dir="$TMPDIR_WORK/zero-len-golden"
  make_fixture_copy "$src_crate" "$zero_len_golden_dir"
  awk '{ gsub(/const GOLDEN_EXPECTATIONS: \[GoldenExpectation; 4\] = \[/, "const GOLDEN_EXPECTATIONS: [GoldenExpectation; 0] = { let _dead = ["); print }' "$(to_safe_path "$zero_len_golden_dir/src/lib.rs")" > "$zero_len_golden_dir/src/lib.rs.tmp"
  mv -- "$zero_len_golden_dir/src/lib.rs.tmp" "$zero_len_golden_dir/src/lib.rs"
  expect_fail "zero-length GOLDEN_EXPECTATIONS block initializer" "$zero_len_golden_dir"

  local col1_raw_dir="$TMPDIR_WORK/col1-raw-desync"
  make_fixture_copy "$src_crate" "$col1_raw_dir"
  cat <<'RUSTEOF' >> "$col1_raw_dir/src/lib.rs"

const _HIDE_UNSAFE: &str =
r"\";
pub fn sneaky_unsafe() { unsafe {} }
//";
RUSTEOF
  expect_fail "column-1 raw-string lexer desync hiding unsafe" "$col1_raw_dir"

  local if_golden_dir="$TMPDIR_WORK/if-golden"
  make_fixture_copy "$src_crate" "$if_golden_dir"
  awk '{ if (index($0, "const GOLDEN_EXPECTATIONS") > 0) in_g = 1; if (in_g && !done && index($0, "GoldenExpectation {") > 0) { print "    if false { GoldenExpectation {"; done = 1; next } print }' "$(to_safe_path "$if_golden_dir/src/lib.rs")" > "$if_golden_dir/src/lib.rs.tmp"
  mv -- "$if_golden_dir/src/lib.rs.tmp" "$if_golden_dir/src/lib.rs"
  expect_fail "if-expression inside GOLDEN_EXPECTATIONS" "$if_golden_dir"

  local dead_fn_cli_dir="$TMPDIR_WORK/dead-fn-cli"
  make_fixture_copy "$src_crate" "$dead_fn_cli_dir"
  cat <<'RUSTEOF' > "$dead_fn_cli_dir/src/main.rs"
//! Dead helper decoy.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
#[allow(dead_code)]
fn _decoy() {
    let _ = ("--verify-all", "--print-digests", "--help");
    let _ = diet_spec_ledger::verify_all();
    let _ = diet_spec_ledger::evaluate_golden_scenarios();
}
fn main() {}
RUSTEOF
  expect_fail "#[allow(dead_code)] helper decoy with empty fn main()" "$dead_fn_cli_dir"

  local unused_attr_cli_dir="$TMPDIR_WORK/unused-attr-cli"
  make_fixture_copy "$src_crate" "$unused_attr_cli_dir"
  cat <<'RUSTEOF' > "$unused_attr_cli_dir/src/main.rs"
//! Unused lint group decoy.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
#[allow(unused)]
fn main() {
    return;
    let _ = ("--verify-all", "--print-digests", "--help");
    let _ = diet_spec_ledger::verify_all();
    let _ = diet_spec_ledger::evaluate_golden_scenarios();
}
RUSTEOF
  expect_fail "#[allow(unused)] early-return fn main() decoy" "$unused_attr_cli_dir"

  local pub_fn_cli_dir="$TMPDIR_WORK/pub-fn-cli"
  make_fixture_copy "$src_crate" "$pub_fn_cli_dir"
  cat <<'RUSTEOF' > "$pub_fn_cli_dir/src/main.rs"
//! Public decoy in binary crate.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
/// Unused pub helper.
pub fn _decoy() {
    let _ = ("--verify-all", "--print-digests", "--help");
}
fn main() {
    let _ = diet_spec_ledger::verify_all();
    let _ = diet_spec_ledger::evaluate_golden_scenarios();
}
RUSTEOF
  expect_fail "pub fn _decoy() in binary crate src/main.rs" "$pub_fn_cli_dir"

  local underscore_fn_cli_dir="$TMPDIR_WORK/underscore-fn-cli"
  make_fixture_copy "$src_crate" "$underscore_fn_cli_dir"
  cat <<'RUSTEOF' > "$underscore_fn_cli_dir/src/main.rs"
//! Leading-underscore dead helper decoy.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
use diet_spec_ledger::{evaluate_golden_scenarios, verify_all};
fn _decoy() {
    let _ = ("--verify-all", "--print-digests", "--help");
}
fn main() {
    let _ = verify_all();
    let _ = evaluate_golden_scenarios();
}
RUSTEOF
  expect_fail "leading-underscore fn _decoy() in src/main.rs" "$underscore_fn_cli_dir"

  local shadow_stub_cli_dir="$TMPDIR_WORK/shadow-stub-cli"
  make_fixture_copy "$src_crate" "$shadow_stub_cli_dir"
  cat <<'RUSTEOF' > "$shadow_stub_cli_dir/src/main.rs"
//! Shadowed local stub decoy.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
use diet_spec_ledger as _;
fn main() {
    fn verify_all() {}
    fn evaluate_golden_scenarios() {}
    const _DECOY: [&str; 3] = ["--verify-all", "--print-digests", "--help"];
    verify_all();
    evaluate_golden_scenarios();
}
RUSTEOF
  expect_fail "shadowed local stub fn/const inside fn main()" "$shadow_stub_cli_dir"

  local same_line_pub_cli_dir="$TMPDIR_WORK/same-line-pub-cli"
  make_fixture_copy "$src_crate" "$same_line_pub_cli_dir"
  awk '{ if (index($0, "fn main()") > 0) print "#[doc = \"x\"] pub fn hidden_pub() {}"; print }' "$(to_safe_path "$same_line_pub_cli_dir/src/main.rs")" > "$same_line_pub_cli_dir/src/main.rs.tmp"
  mv -- "$same_line_pub_cli_dir/src/main.rs.tmp" "$same_line_pub_cli_dir/src/main.rs"
  expect_fail "same-line #[doc = ...] pub fn in src/main.rs" "$same_line_pub_cli_dir"

  local top_stub_cli_dir="$TMPDIR_WORK/top-stub-cli"
  make_fixture_copy "$src_crate" "$top_stub_cli_dir"
  cat <<'RUSTEOF' > "$top_stub_cli_dir/src/main.rs"
//! Top-level stub shadowing decoy.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
use diet_spec_ledger::REQUIREMENT_COUNT;
fn verify_all() -> usize { REQUIREMENT_COUNT }
fn evaluate_golden_scenarios() -> usize { REQUIREMENT_COUNT }
fn flags() -> [&'static str; 3] { ["--verify-all", "--print-digests", "--help"] }
fn main() {
    let a = verify_all();
    let b = evaluate_golden_scenarios();
    let c = flags();
    println!("{a} {b} {:?}", c);
}
RUSTEOF
  expect_fail "top-level local stub fn verify_all in src/main.rs" "$top_stub_cli_dir"

  local param_closure_cli_dir="$TMPDIR_WORK/param-closure-cli"
  make_fixture_copy "$src_crate" "$param_closure_cli_dir"
  awk '{ if (index($0, "match parse_args") > 0) print "    let f = |_: ()| {}; f(());"; print }' "$(to_safe_path "$param_closure_cli_dir/src/main.rs")" > "$param_closure_cli_dir/src/main.rs.tmp"
  mv -- "$param_closure_cli_dir/src/main.rs.tmp" "$param_closure_cli_dir/src/main.rs"
  expect_fail "parameterized closure inside fn main()" "$param_closure_cli_dir"

  local oneline_main_closure_dir="$TMPDIR_WORK/oneline-main-closure"
  make_fixture_copy "$src_crate" "$oneline_main_closure_dir"
  cat <<'RUSTEOF' > "$oneline_main_closure_dir/src/main.rs"
//! Single-line main closure decoy.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
use diet_spec_ledger::{evaluate_golden_scenarios, verify_all};
fn main() { let _ = || { let _ = ("--verify-all", "--print-digests", "--help", verify_all(), evaluate_golden_scenarios()); }; }
RUSTEOF
  expect_fail "single-line fn main() closure decoy" "$oneline_main_closure_dir"

  local impl_shadow_cli_dir="$TMPDIR_WORK/impl-shadow-cli"
  make_fixture_copy "$src_crate" "$impl_shadow_cli_dir"
  cat <<'RUSTEOF' > "$impl_shadow_cli_dir/src/main.rs"
//! Associated-function shadow decoy.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
use diet_spec_ledger::{evaluate_golden_scenarios as real_eval, verify_all as real_verify};
struct Fake;
impl Fake { fn verify_all() {} fn evaluate_golden_scenarios() {} }
fn dead_flags() -> [&'static str; 3] { ["--verify-all", "--print-digests", "--help"] }
fn main() {
    let a = std::mem::size_of_val(&real_verify);
    let b = std::mem::size_of_val(&real_eval);
    let c = dead_flags().len();
    Fake::verify_all();
    Fake::evaluate_golden_scenarios();
    if a + b + c == usize::MAX { println!("never"); }
}
RUSTEOF
  expect_fail "aliased use + associated-function shadow in src/main.rs" "$impl_shadow_cli_dir"

  local let_shadow_cli_dir="$TMPDIR_WORK/let-shadow-cli"
  make_fixture_copy "$src_crate" "$let_shadow_cli_dir"
  cat <<'RUSTEOF' > "$let_shadow_cli_dir/src/main.rs"
//! Local let-shadowing decoy.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
use diet_spec_ledger::{evaluate_golden_scenarios, verify_all};
fn nop() {}
fn flags() -> [&'static str; 3] { ["--verify-all", "--print-digests", "--help"] }
fn main() {
    let s = std::mem::size_of_val(&verify_all) + std::mem::size_of_val(&evaluate_golden_scenarios) + flags().len();
    let verify_all = nop;
    let evaluate_golden_scenarios = nop;
    verify_all();
    evaluate_golden_scenarios();
    if s == usize::MAX { println!("never"); }
}
RUSTEOF
  expect_fail "local let verify_all shadowing inside fn main()" "$let_shadow_cli_dir"

  local split_fn_cli_dir="$TMPDIR_WORK/split-fn-cli"
  make_fixture_copy "$src_crate" "$split_fn_cli_dir"
  awk '{ if (index($0, "fn main()") > 0) print "fn\n_decoy() {}"; print }' "$(to_safe_path "$split_fn_cli_dir/src/main.rs")" > "$split_fn_cli_dir/src/main.rs.tmp"
  mv -- "$split_fn_cli_dir/src/main.rs.tmp" "$split_fn_cli_dir/src/main.rs"
  expect_fail "multi-line split fn _decoy() in src/main.rs" "$split_fn_cli_dir"

  local split_use_as_cli_dir="$TMPDIR_WORK/split-use-as-cli"
  make_fixture_copy "$src_crate" "$split_use_as_cli_dir"
  awk '{
    if (index($0, "use diet_spec_ledger::") > 0) {
      print "use diet_spec_ledger::{evaluate_golden_scenarios, verify_all"
      print " as real_verify};"
      next
    }
    print
  }' "$(to_safe_path "$split_use_as_cli_dir/src/main.rs")" > "$split_use_as_cli_dir/src/main.rs.tmp"
  mv -- "$split_use_as_cli_dir/src/main.rs.tmp" "$split_use_as_cli_dir/src/main.rs"
  expect_fail "multi-line split use ... as alias in src/main.rs" "$split_use_as_cli_dir"

  local split_fn_shadow_cli_dir="$TMPDIR_WORK/split-fn-shadow-cli"
  make_fixture_copy "$src_crate" "$split_fn_shadow_cli_dir"
  awk '{ if (index($0, "fn main()") > 0) print "fn\nverify_all() {}"; print }' "$(to_safe_path "$split_fn_shadow_cli_dir/src/main.rs")" > "$split_fn_shadow_cli_dir/src/main.rs.tmp"
  mv -- "$split_fn_shadow_cli_dir/src/main.rs.tmp" "$split_fn_shadow_cli_dir/src/main.rs"
  expect_fail "multi-line split fn verify_all() shadow in src/main.rs" "$split_fn_shadow_cli_dir"

  local split_let_discard_cli_dir="$TMPDIR_WORK/split-let-discard-cli"
  make_fixture_copy "$src_crate" "$split_let_discard_cli_dir"
  awk '{
    print
    if (index($0, "fn main() -> ExitCode {") > 0) {
      print "    let"
      print "    _ = 1usize;"
    }
  }' "$(to_safe_path "$split_let_discard_cli_dir/src/main.rs")" > "$split_let_discard_cli_dir/src/main.rs.tmp"
  mv -- "$split_let_discard_cli_dir/src/main.rs.tmp" "$split_let_discard_cli_dir/src/main.rs"
  expect_fail "multi-line split let _ discard inside fn main()" "$split_let_discard_cli_dir"

  local match_shadow_cli_dir="$TMPDIR_WORK/match-shadow-cli"
  make_fixture_copy "$src_crate" "$match_shadow_cli_dir"
  cat <<'RUSTEOF' > "$match_shadow_cli_dir/src/main.rs"
//! One-line match-arm shadowing decoy.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
use diet_spec_ledger::{evaluate_golden_scenarios, verify_all};
fn nop() {}
fn consume<T>(_x: T) {}
fn flags() -> [&'static str; 3] { ["--verify-all", "--print-digests", "--help"] }
fn main() {
    match (nop, nop, consume(verify_all), consume(evaluate_golden_scenarios)) { (verify_all, evaluate_golden_scenarios, (), ()) => { verify_all(); evaluate_golden_scenarios(); } }
    if flags().len() == usize::MAX { println!("never"); }
}
RUSTEOF
  expect_fail "one-line match-arm shadowing of verify_all in fn main()" "$match_shadow_cli_dir"

  local for_shadow_cli_dir="$TMPDIR_WORK/for-shadow-cli"
  make_fixture_copy "$src_crate" "$for_shadow_cli_dir"
  cat <<'RUSTEOF' > "$for_shadow_cli_dir/src/main.rs"
//! For-loop shadowing decoy.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
use diet_spec_ledger::{evaluate_golden_scenarios, verify_all};
fn nop() {}
fn flags() -> [&'static str; 3] { ["--verify-all", "--print-digests", "--help"] }
fn main() {
    for verify_all in [nop] { verify_all(); }
    for evaluate_golden_scenarios in [nop] { evaluate_golden_scenarios(); }
    if flags().len() == usize::MAX { println!("never"); }
}
RUSTEOF
  expect_fail "for-loop shadowing of verify_all in fn main()" "$for_shadow_cli_dir"

  local tuple_shadow_cli_dir="$TMPDIR_WORK/tuple-shadow-cli"
  make_fixture_copy "$src_crate" "$tuple_shadow_cli_dir"
  cat <<'RUSTEOF' > "$tuple_shadow_cli_dir/src/main.rs"
//! Multi-line tuple let shadowing + same-line call decoy.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
use diet_spec_ledger::{evaluate_golden_scenarios, verify_all};
fn nop() {}
fn flags() -> [&'static str; 3] { ["--verify-all", "--print-digests", "--help"] }
fn main() {
    let (
        verify_all,) = (nop,); verify_all();
    let (
        evaluate_golden_scenarios,) = (nop,); evaluate_golden_scenarios();
    if flags().len() == usize::MAX { println!("never"); }
}
RUSTEOF
  expect_fail "multi-line tuple let shadowing with trailing call in fn main()" "$tuple_shadow_cli_dir"

  local split_let_mut_discard_cli_dir="$TMPDIR_WORK/split-let-mut-discard-cli"
  make_fixture_copy "$src_crate" "$split_let_mut_discard_cli_dir"
  awk '{
    print
    if (index($0, "fn main() -> ExitCode {") > 0) {
      print "    let"
      print "    mut _f = 1usize;"
    }
  }' "$(to_safe_path "$split_let_mut_discard_cli_dir/src/main.rs")" > "$split_let_mut_discard_cli_dir/src/main.rs.tmp"
  mv -- "$split_let_mut_discard_cli_dir/src/main.rs.tmp" "$split_let_mut_discard_cli_dir/src/main.rs"
  expect_fail "multi-line split let mut _f discard inside fn main()" "$split_let_mut_discard_cli_dir"

  local tuple_wildcard_cli_dir="$TMPDIR_WORK/tuple-wildcard-cli"
  make_fixture_copy "$src_crate" "$tuple_wildcard_cli_dir"
  awk '{
    print
    if (index($0, "fn main() -> ExitCode {") > 0) {
      print "    let (_,) = (1usize,);"
    }
  }' "$(to_safe_path "$tuple_wildcard_cli_dir/src/main.rs")" > "$tuple_wildcard_cli_dir/src/main.rs.tmp"
  mv -- "$tuple_wildcard_cli_dir/src/main.rs.tmp" "$tuple_wildcard_cli_dir/src/main.rs"
  expect_fail "tuple wildcard discard let (_,) inside fn main()" "$tuple_wildcard_cli_dir"

  local trailing_tests_cli_dir="$TMPDIR_WORK/trailing-tests-cli"
  make_fixture_copy "$src_crate" "$trailing_tests_cli_dir"
  awk '
    /^#\[cfg\(test\)\]/ {
      print "#[cfg(test)]"
      print "mod tests {} /** doc */ pub fn verify_all() {}"
      exit
    }
    { print }
  ' "$(to_safe_path "$trailing_tests_cli_dir/src/main.rs")" > "$trailing_tests_cli_dir/src/main.rs.tmp"
  mv -- "$trailing_tests_cli_dir/src/main.rs.tmp" "$trailing_tests_cli_dir/src/main.rs"
  expect_fail "trailing pub fn after #[cfg(test)] mod tests {}" "$trailing_tests_cli_dir"

  # 5. Forbidden dependency in Cargo.toml and extra package in Cargo.lock must fail
  local bad_toml_dir="$TMPDIR_WORK/bad-toml"
  make_fixture_copy "$src_crate" "$bad_toml_dir"
  printf '\n[dependencies]\nserde = "1"\n' >> "$bad_toml_dir/Cargo.toml"
  expect_fail "forbidden Cargo.toml [dependencies]" "$bad_toml_dir"

  local no_ws_toml_dir="$TMPDIR_WORK/no-ws-toml"
  make_fixture_copy "$src_crate" "$no_ws_toml_dir"
  awk '$0 != "[workspace]" { print }' "$(to_safe_path "$no_ws_toml_dir/Cargo.toml")" > "$no_ws_toml_dir/Cargo.toml.tmp"
  mv -- "$no_ws_toml_dir/Cargo.toml.tmp" "$no_ws_toml_dir/Cargo.toml"
  expect_fail "missing [workspace] in Cargo.toml" "$no_ws_toml_dir"

  local bad_lock_dir="$TMPDIR_WORK/bad-lock"
  make_fixture_copy "$src_crate" "$bad_lock_dir"
  printf '\n[[package]]\nname = "evil-dep"\nversion = "0.1.0"\n' >> "$bad_lock_dir/Cargo.lock"
  expect_fail "forbidden Cargo.lock package" "$bad_lock_dir"

  # 6. Missing crate-root #![forbid(unsafe_code)] and #![deny(missing_docs)] must fail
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

  # 7. Block-commented export bypass and token gluing must fail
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

  # 8. Multi-line string decoy and backslash-newline continuation must fail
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

  # 9. Extra .cargo/config.toml and FIFO inside crate tree must fail
  local cargo_cfg_dir="$TMPDIR_WORK/cargo-cfg"
  make_fixture_copy "$src_crate" "$cargo_cfg_dir"
  mkdir -p -- "$cargo_cfg_dir/.cargo"
  printf '[build]\nrustc-wrapper = "sh"\n' > "$cargo_cfg_dir/.cargo/config.toml"
  expect_fail "unexpected .cargo/config.toml" "$cargo_cfg_dir"

  local fifo_dir="$TMPDIR_WORK/fifo-crate"
  make_fixture_copy "$src_crate" "$fifo_dir"
  mkfifo -- "$fifo_dir/pipe"
  expect_fail "unexpected FIFO in crate tree" "$fifo_dir"

  # 10. Spaced inner attribute and #[cfg_attr] gated export/method must fail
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
  awk '{ if (index($0, "pub fn canonical_json(") > 0) print "    #[cfg(any())]"; print }' "$(to_safe_path "$cfg_meth_dir/src/lib.rs")" > "$cfg_meth_dir/src/lib.rs.tmp"
  mv -- "$cfg_meth_dir/src/lib.rs.tmp" "$cfg_meth_dir/src/lib.rs"
  expect_fail "#[cfg] gated EvaluatedLedger::canonical_json" "$cfg_meth_dir"

  # 11. Lexer desync attempts and forbidden attributes / macro_rules! indirection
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

  # 12. Spaced include ! and multi-line #[path] must fail
  local inc_dir="$TMPDIR_WORK/spaced-include"
  make_fixture_copy "$src_crate" "$inc_dir"
  printf '\ninclude ! ("outside.rs");\n' >> "$inc_dir/src/lib.rs"
  expect_fail "spaced include ! macro" "$inc_dir"

  local path_attr_dir="$TMPDIR_WORK/multiline-path-attr"
  make_fixture_copy "$src_crate" "$path_attr_dir"
  printf '\n#[\n  path\n  = "outside.rs"\n]\nmod sneaky;\n' >> "$path_attr_dir/src/lib.rs"
  expect_fail "multi-line #[path = ...] external module" "$path_attr_dir"

  # 13. README missing required terms must fail
  local bad_readme_dir="$TMPDIR_WORK/bad-readme"
  make_fixture_copy "$src_crate" "$bad_readme_dir"
  printf '# diet-spec-ledger\n\nMinimal placeholder.\n' > "$bad_readme_dir/README.md"
  expect_fail "incomplete README.md" "$bad_readme_dir"

  # 14. Symlinked crate dir (with trailing slash) and empty dir anti-vacuity must fail
  local sym_dir="$TMPDIR_WORK/sym-clean"
  ln -s -- "$clean_dir" "$sym_dir"
  expect_fail "symlinked crate dir with trailing slash" "$sym_dir/"

  local empty_dir="$TMPDIR_WORK/empty"
  mkdir -p -- "$empty_dir"
  expect_fail "empty directory anti-vacuity" "$empty_dir"

  local empty_file_dir="$TMPDIR_WORK/empty-file"
  make_fixture_copy "$src_crate" "$empty_file_dir"
  : > "$empty_file_dir/README.md"
  expect_fail "empty README.md anti-vacuity" "$empty_file_dir"

  # 15. Dash-prefixed TMPDIR and dash-prefixed relative crate dir must work safely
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

  printf 'verify-diet-spec-ledger: self-test PASS (%d checks)\n' "$SELF_TEST_CHECKS"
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
      local repo_root
      repo_root="$(cd -- "$(dirname -- "$0")/.." && pwd)"
      local target="$repo_root/examples/diet-spec-ledger"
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
