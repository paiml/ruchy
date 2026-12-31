#!/usr/bin/env bash
# Zero-Python structural verifier for examples/replace-definition-search (Refs #745).
#
# Usage:
#   scripts/verify-replace-definition-search.sh --self-test
#   scripts/verify-replace-definition-search.sh --check [DIR]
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
    printf 'verify-replace-definition-search: invalid TMPDIR\n' >&2
    return 1
  fi
  base="$(to_safe_path "$base")"
  mktemp -d -- "${base}/verify-replace-def-search.XXXXXX"
}

require_regular_nonempty_file() {
  local path="$1"
  if [ -L "$path" ]; then
    printf 'verify-replace-definition-search: symlink not allowed: %q\n' "$path" >&2
    return 1
  fi
  if [ ! -f "$path" ]; then
    printf 'verify-replace-definition-search: missing required file: %q\n' "$path" >&2
    return 1
  fi
  if [ ! -s "$path" ]; then
    printf 'verify-replace-definition-search: empty required file (anti-vacuity): %q\n' "$path" >&2
    return 1
  fi
}

check_exact_file_tree() {
  local dir="$1"
  local safe_dir
  safe_dir="$(to_safe_path "$dir")"

  if [ -L "$safe_dir" ]; then
    printf 'verify-replace-definition-search: directory symlink not allowed: %q\n' "$dir" >&2
    return 1
  fi

  local found_links
  found_links="$(find "$safe_dir" -type l)"
  if [ -n "$found_links" ]; then
    printf 'verify-replace-definition-search: symlinks not allowed inside crate: %s\n' "$found_links" >&2
    return 1
  fi

  local all_entries expected_all
  all_entries="$(find "$safe_dir" -mindepth 1 | LC_ALL=C sort)"
  expected_all="$(printf '%s/Cargo.lock\n%s/Cargo.toml\n%s/README.md\n%s/src\n%s/src/lib.rs\n%s/src/main.rs' \
    "$safe_dir" "$safe_dir" "$safe_dir" "$safe_dir" "$safe_dir" "$safe_dir")"
  if [ "$all_entries" != "$expected_all" ]; then
    printf 'verify-replace-definition-search: unexpected entry in crate tree (only src/ and the 5 expected files allowed)\n' >&2
    return 1
  fi

  local dirs expected_dirs
  dirs="$(find "$safe_dir" -mindepth 1 -type d | LC_ALL=C sort)"
  expected_dirs="$(printf '%s/src' "$safe_dir")"
  if [ "$dirs" != "$expected_dirs" ]; then
    printf 'verify-replace-definition-search: unexpected subdirectories (only src/ allowed)\n' >&2
    return 1
  fi

  local files expected_files
  files="$(find "$safe_dir" -type f | LC_ALL=C sort)"
  expected_files="$(printf '%s/Cargo.lock\n%s/Cargo.toml\n%s/README.md\n%s/src/lib.rs\n%s/src/main.rs' \
    "$safe_dir" "$safe_dir" "$safe_dir" "$safe_dir" "$safe_dir")"
  if [ "$files" != "$expected_files" ]; then
    printf 'verify-replace-definition-search: unexpected file tree (only Cargo.lock, Cargo.toml, README.md, src/lib.rs, src/main.rs allowed)\n' >&2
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
    printf("verify-replace-definition-search: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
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
    if (line ~ /^[[:space:]]*name[[:space:]]*=[[:space:]]*"replace-definition-search"[[:space:]]*(#.*)?$/) {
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
      printf("verify-replace-definition-search: %s: missing standalone [workspace] section\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_name) {
      printf("verify-replace-definition-search: %s: missing package name = \"replace-definition-search\"\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_edition) {
      printf("verify-replace-definition-search: %s: missing edition = \"2021\"\n", fname) > "/dev/stderr"
      exit 1
    }
  }
  ' "$safe_path"
}

check_cargo_lock() {
  local path="$1"
  local safe_path
  safe_path="$(to_safe_path "$path")"

  # Strict allowlist: only version header and a single [[package]] for replace-definition-search.
  FNAME="$path" awk '
  function fail(msg) {
    printf("verify-replace-definition-search: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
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
    if (in_pkg && line == "name = \"replace-definition-search\"") {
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
      printf("verify-replace-definition-search: %s: expected lockfile version and 1 package (replace-definition-search), found version=%d pkg_count=%d saw_self=%d\n", fname, saw_version, pkg_count, saw_self) > "/dev/stderr"
      exit 1
    }
  }
  ' "$safe_path"
}

check_rust_safety_attrs() {
  local path="$1"
  local safe_path
  safe_path="$(to_safe_path "$path")"

  # Stateful Rust lexer: strips nested /*...*/ comments (emitting a separating
  # space on close so adjacent tokens never glue), //... comments, multi-line
  # "..." strings (clearing backslash-newline continuation at EOL), raw strings,
  # and char literals. Tracks {}, (), [], attribute nesting, and spaced # ! [.
  FNAME="$path" awk '
  function fail(msg) {
    printf("verify-replace-definition-search: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  function is_ident_char(c) {
    return (c ~ /^[A-Za-z0-9_]$/ || c !~ /^[\000-\177]$/)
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
        } else if (ch == "\x27") {
          if (nxt == "\\") {
            j = i + 2
            if (j <= n) j++
            while (j <= n && substr(s, j, 1) != "\x27") j++
            if (j <= n) {
              i = j + 1
              while (i <= n && is_ident_char(substr(s, i, 1))) i++
              out = out " "
              continue
            }
          } else if (i + 2 <= n && substr(s, i + 2, 1) == "\x27") {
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
      fail("forbidden macro_rules definition (prevents attribute/module synthesis)")
    }
    if (line_in_attr && code ~ /(^|[^A-Za-z0-9_])path([^A-Za-z0-9_]|$)/) {
      fail("forbidden path attribute (external module loading)")
    }
    if (line_in_attr && code ~ /(^|[^A-Za-z0-9_])(warnings|allow|hidden)([^A-Za-z0-9_]|$)/) {
      fail("forbidden lint or doc-hiding override in attribute")
    }
  }
  END {
    if (aborted) exit 1
    if (in_str != 0 || in_raw != 0 || in_block != 0 || depth != 0 || paren_depth != 0 || bracket_depth != 0 || attr_depth != 0 || attr_pending != 0) {
      printf("verify-replace-definition-search: %s: unterminated literal/comment or unbalanced delimiters at EOF\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_forbid_unsafe) {
      printf("verify-replace-definition-search: %s: missing crate-root #![forbid(unsafe_code)]\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_deny_docs) {
      printf("verify-replace-definition-search: %s: missing crate-root #![deny(missing_docs)]\n", fname) > "/dev/stderr"
      exit 1
    }
  }
  ' "$safe_path"
}

check_lib_exports() {
  local path="$1"
  local safe_path
  safe_path="$(to_safe_path "$path")"

  local required_csv="poly_eval_naive,poly_eval_horner,prefix_sum_scalar,prefix_sum_unrolled4,variance_two_pass,variance_welford,l2_norm_raw,l2_norm_scaled,exp_taylor_naive,exp_pade_reduced,ordered_f64_key,ulp_distance,check_scalar_equivalence,select_winner,verify_all_definitions"

  # Requires unconditional top-level (all delimiter depths == 0) `pub fn <name>(`.
  FNAME="$path" REQUIRED_FNS="$required_csv" awk '
  function fail(msg) {
    printf("verify-replace-definition-search: %s: %s\n", fname, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  function is_ident_char(c) {
    return (c ~ /^[A-Za-z0-9_]$/ || c !~ /^[\000-\177]$/)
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
        } else if (ch == "\x27") {
          if (nxt == "\\") {
            j = i + 2
            if (j <= n) j++
            while (j <= n && substr(s, j, 1) != "\x27") j++
            if (j <= n) {
              i = j + 1
              while (i <= n && is_ident_char(substr(s, i, 1))) i++
              out = out " "
              continue
            }
          } else if (i + 2 <= n && substr(s, i + 2, 1) == "\x27") {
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
  function update_depths(s,    i, n, ch) {
    line_in_attr = (attr_depth > 0)
    line_top_attr = (attr_depth > 0 && attr_at_top)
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
          if (attr_depth == 0) attr_at_top = 0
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
    attr_at_top = 0
    pending_cfg = 0
    n_req = split(ENVIRON["REQUIRED_FNS"], req, ",")
    for (i = 1; i <= n_req; i++) {
      found[req[i]] = 0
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
    if (was_top) {
      for (i = 1; i <= n_req; i++) {
        fn_name = req[i]
        if (code ~ "^[[:space:]]*pub fn " fn_name "\\(") {
          if (pending_cfg) {
            fail("required exported function must not be gated by #[cfg/cfg_attr]: pub fn " fn_name "(")
          }
          found[fn_name] = 1
        }
      }
      if (code ~ /^[[:space:]]*(pub[[:space:]]+)?(fn|struct|enum|const|static|mod|trait|type|impl|use)([^A-Za-z0-9_]|$)/) {
        pending_cfg = 0
      }
    }
    update_depths(code)
    if (line_top_attr && code ~ /(^|[^A-Za-z0-9_])(cfg|cfg_attr|test|bench)([^A-Za-z0-9_]|$)/) {
      pending_cfg = 1
    }
  }
  END {
    if (aborted) exit 1
    if (in_str != 0 || in_raw != 0 || in_block != 0 || depth != 0 || paren_depth != 0 || bracket_depth != 0 || attr_depth != 0 || attr_pending != 0) {
      fail("unterminated literal/comment or unbalanced delimiters at EOF")
    }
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
    has_745 = 0
    has_poly = 0
    has_prefix = 0
    has_var = 0
    has_l2 = 0
    has_exp = 0
    has_select = 0
    has_verify = 0
  }
  {
    if (index($0, "#745") > 0) has_745 = 1
    if (index($0, "poly_eval") > 0) has_poly = 1
    if (index($0, "prefix_sum") > 0) has_prefix = 1
    if (index($0, "variance_centered") > 0) has_var = 1
    if (index($0, "l2_norm") > 0) has_l2 = 1
    if (index($0, "exp_approx") > 0) has_exp = 1
    if (index($0, "select_winner") > 0) has_select = 1
    if (index($0, "verify_all_definitions") > 0) has_verify = 1
  }
  END {
    if (!has_745 || !has_poly || !has_prefix || !has_var || !has_l2 || !has_exp || !has_select || !has_verify) {
      printf("verify-replace-definition-search: %s: README missing required documentation (#745, 5 kernels, select_winner, verify_all_definitions)\n", fname) > "/dev/stderr"
      exit 1
    }
  }
  ' "$safe_path"
}

run_check() {
  local dir="$1"

  if [[ "$dir" == *$'\n'* ]] || [ -z "$dir" ]; then
    printf 'verify-replace-definition-search: invalid directory argument: %q\n' "$dir" >&2
    return 1
  fi
  local safe_dir
  safe_dir="$(to_safe_path "$dir")"
  if [ ! -d "$safe_dir" ]; then
    printf 'verify-replace-definition-search: directory does not exist: %q\n' "$dir" >&2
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
    printf 'verify-replace-definition-search: anti-vacuity check failed (file_count=%d)\n' "$file_count" >&2
    return 1
  fi

  check_cargo_toml "$safe_dir/Cargo.toml" || return 1
  check_cargo_lock "$safe_dir/Cargo.lock" || return 1
  check_rust_safety_attrs "$safe_dir/src/lib.rs" || return 1
  check_rust_safety_attrs "$safe_dir/src/main.rs" || return 1
  check_lib_exports "$safe_dir/src/lib.rs" || return 1
  check_readme "$safe_dir/README.md" || return 1

  printf 'verify-replace-definition-search: OK (%s: %d files verified)\n' "$dir" "$file_count"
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
    printf 'verify-replace-definition-search: self-test FAILED (expected rejection for %s)\n' "$label" >&2
    return 1
  fi
  SELF_TEST_CHECKS=$((SELF_TEST_CHECKS + 1))
}

run_self_test() {
  local repo_root
  repo_root="$(cd -- "$(dirname -- "$0")/.." && pwd)"
  local src_crate="$repo_root/examples/replace-definition-search"

  TMPDIR_WORK="$(make_work_dir)"

  SELF_TEST_CHECKS=0

  # 1. Clean copy (with and without trailing slash) must pass
  local clean_dir="$TMPDIR_WORK/clean"
  make_fixture_copy "$src_crate" "$clean_dir"
  run_check "$clean_dir" >/dev/null
  SELF_TEST_CHECKS=$((SELF_TEST_CHECKS + 1))
  run_check "$clean_dir/" >/dev/null
  SELF_TEST_CHECKS=$((SELF_TEST_CHECKS + 1))

  # 2. Missing required function must fail
  local missing_fn_dir="$TMPDIR_WORK/missing-fn"
  make_fixture_copy "$src_crate" "$missing_fn_dir"
  awk '{ gsub(/pub fn select_winner\(/, "fn _select_winner("); print }' "$(to_safe_path "$missing_fn_dir/src/lib.rs")" > "$missing_fn_dir/src/lib.rs.tmp"
  mv -- "$missing_fn_dir/src/lib.rs.tmp" "$missing_fn_dir/src/lib.rs"
  expect_fail "missing pub fn select_winner" "$missing_fn_dir"

  # 3. Forbidden dependency in Cargo.toml ([workspace.dependencies]) must fail
  local bad_toml_dir="$TMPDIR_WORK/bad-toml"
  make_fixture_copy "$src_crate" "$bad_toml_dir"
  printf '\n[workspace.dependencies]\nserde = "1"\n' >> "$bad_toml_dir/Cargo.toml"
  expect_fail "forbidden Cargo.toml [workspace.dependencies]" "$bad_toml_dir"

  # 4. Forbidden package in Cargo.lock (with comment on header) must fail
  local bad_lock_dir="$TMPDIR_WORK/bad-lock"
  make_fixture_copy "$src_crate" "$bad_lock_dir"
  printf '\n[[package]] # bypass\nname = "evil-dep"\nversion = "0.1.0"\n' >> "$bad_lock_dir/Cargo.lock"
  expect_fail "forbidden Cargo.lock package" "$bad_lock_dir"

  # 5. Missing crate-root #![forbid(unsafe_code)] (with char-literal brace skew in decoy mod) must fail
  local no_forbid_dir="$TMPDIR_WORK/no-forbid"
  make_fixture_copy "$src_crate" "$no_forbid_dir"
  awk 'index($0, "#![forbid(unsafe_code)]") == 0 { print }' "$(to_safe_path "$no_forbid_dir/src/lib.rs")" > "$no_forbid_dir/src/lib.rs.tmp"
  printf "\nmod decoy {\nconst C: char = '}';\n#![forbid(unsafe_code)]\n}\n" >> "$no_forbid_dir/src/lib.rs.tmp"
  mv -- "$no_forbid_dir/src/lib.rs.tmp" "$no_forbid_dir/src/lib.rs"
  expect_fail "missing crate-root #![forbid(unsafe_code)]" "$no_forbid_dir"

  # 6. Block-commented pub fn bypass and block-comment token gluing must fail
  local comment_fn_dir="$TMPDIR_WORK/comment-fn"
  make_fixture_copy "$src_crate" "$comment_fn_dir"
  awk '{ gsub(/pub fn poly_eval_horner\(/, "fn _poly_eval_horner("); print }' "$(to_safe_path "$comment_fn_dir/src/lib.rs")" > "$comment_fn_dir/src/lib.rs.tmp"
  printf '\n/*\npub fn poly_eval_horner(c: &[f64], x: f64) -> f64 { x }\n*/\n' >> "$comment_fn_dir/src/lib.rs.tmp"
  mv -- "$comment_fn_dir/src/lib.rs.tmp" "$comment_fn_dir/src/lib.rs"
  expect_fail "block-commented pub fn poly_eval_horner" "$comment_fn_dir"

  local glue_dir="$TMPDIR_WORK/comment-glue"
  make_fixture_copy "$src_crate" "$glue_dir"
  printf '\nfn sneaky() { return/* */unsafe { () }; }\n' >> "$glue_dir/src/lib.rs"
  expect_fail "block-comment token gluing unsafe" "$glue_dir"

  # 7. Multi-line string literal decoy and backslash-newline continuation desync must fail
  local str_fn_dir="$TMPDIR_WORK/str-fn"
  make_fixture_copy "$src_crate" "$str_fn_dir"
  awk '{ gsub(/pub fn poly_eval_horner\(/, "fn _poly_eval_horner("); print }' "$(to_safe_path "$str_fn_dir/src/lib.rs")" > "$str_fn_dir/src/lib.rs.tmp"
  printf '\nconst FAKE: &str = "\npub fn poly_eval_horner(c: &[f64], x: f64) -> f64 { x }\n";\n' >> "$str_fn_dir/src/lib.rs.tmp"
  mv -- "$str_fn_dir/src/lib.rs.tmp" "$str_fn_dir/src/lib.rs"
  expect_fail "multi-line string decoy pub fn poly_eval_horner" "$str_fn_dir"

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

  # 9. Spaced inner attribute # ! [cfg(any())] and #[cfg_attr]/#[cfg] gated export must fail
  local spaced_attr_dir="$TMPDIR_WORK/spaced-inner-attr"
  make_fixture_copy "$src_crate" "$spaced_attr_dir"
  printf '\n# ! [cfg(any())]\n' >> "$spaced_attr_dir/src/lib.rs"
  expect_fail "spaced inner attribute # ! [cfg(any())]" "$spaced_attr_dir"

  local cfg_attr_dir="$TMPDIR_WORK/cfg-attr-fn"
  make_fixture_copy "$src_crate" "$cfg_attr_dir"
  awk '{ if (index($0, "pub fn poly_eval_horner(") > 0) print "# [\n cfg_attr(all(), cfg(any()))\n]"; print }' "$(to_safe_path "$cfg_attr_dir/src/lib.rs")" > "$cfg_attr_dir/src/lib.rs.tmp"
  mv -- "$cfg_attr_dir/src/lib.rs.tmp" "$cfg_attr_dir/src/lib.rs"
  expect_fail "multi-line spaced #[cfg_attr] gated pub fn poly_eval_horner" "$cfg_attr_dir"

  local ml_cfg_dir="$TMPDIR_WORK/multiline-cfg-fn"
  make_fixture_copy "$src_crate" "$ml_cfg_dir"
  awk '{ if (index($0, "pub fn poly_eval_horner(") > 0) print "#[cfg(\n    any()\n)]"; print }' "$(to_safe_path "$ml_cfg_dir/src/lib.rs")" > "$ml_cfg_dir/src/lib.rs.tmp"
  mv -- "$ml_cfg_dir/src/lib.rs.tmp" "$ml_cfg_dir/src/lib.rs"
  expect_fail "multi-line #[cfg(\\n any() \\n)] gated pub fn poly_eval_horner" "$ml_cfg_dir"

  # 9b. Multi-byte UTF-8 char literal and non-ASCII identifier before r\" must fail
  local utf8_char_dir="$TMPDIR_WORK/utf8-char"
  make_fixture_copy "$src_crate" "$utf8_char_dir"
  printf '\nconst A: bool = '\''\xc3\xa9'\''<'\''"'\'';\n' >> "$utf8_char_dir/src/lib.rs"
  expect_fail "multi-byte UTF-8 char literal" "$utf8_char_dir"

  local utf8_raw_dir="$TMPDIR_WORK/utf8-raw"
  make_fixture_copy "$src_crate" "$utf8_raw_dir"
  printf '\nfn non_ascii() { let _ = m!(\xc3\xa9r"\\""); }\n' >> "$utf8_raw_dir/src/lib.rs"
  expect_fail "non-ASCII identifier before raw string" "$utf8_raw_dir"

  # 9c. Lifetime ('r), raw ident (r#r), and literal suffix (""r) before "\"" must not desync lexer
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

  # 9d. Outer #[allow(warnings)], #[doc(hidden)], macro_rules! path synthesis, and #[test] export gating must fail
  local allow_warn_dir="$TMPDIR_WORK/allow-warnings"
  make_fixture_copy "$src_crate" "$allow_warn_dir"
  printf '\n#[allow(warnings)]\npub fn undoc() {}\n' >> "$allow_warn_dir/src/lib.rs"
  expect_fail "outer #[allow(warnings)] override" "$allow_warn_dir"

  local doc_hidden_dir="$TMPDIR_WORK/doc-hidden"
  make_fixture_copy "$src_crate" "$doc_hidden_dir"
  printf '\n#[doc(hidden)]\npub fn undoc_hidden() {}\n' >> "$doc_hidden_dir/src/lib.rs"
  expect_fail "outer #[doc(hidden)] missing_docs bypass" "$doc_hidden_dir"

  local macro_path_dir="$TMPDIR_WORK/macro-path"
  make_fixture_copy "$src_crate" "$macro_path_dir"
  printf '\nmacro_rules! load_ext { (\044k:ident) => { #[\044k = "/outside.rs"] pub mod evil; }; }\nload_ext!(path);\n' >> "$macro_path_dir/src/lib.rs"
  expect_fail "macro_rules! path attribute synthesis" "$macro_path_dir"

  local test_gate_dir="$TMPDIR_WORK/test-gate-fn"
  make_fixture_copy "$src_crate" "$test_gate_dir"
  awk '{ if (index($0, "pub fn verify_all_definitions(") > 0) print "#[test]"; print }' "$(to_safe_path "$test_gate_dir/src/lib.rs")" > "$test_gate_dir/src/lib.rs.tmp"
  mv -- "$test_gate_dir/src/lib.rs.tmp" "$test_gate_dir/src/lib.rs"
  expect_fail "#[test] gated required pub fn verify_all_definitions" "$test_gate_dir"

  # 10. Parenthesized macro invocation wrapping pub fn must fail
  local macro_fn_dir="$TMPDIR_WORK/macro-fn"
  make_fixture_copy "$src_crate" "$macro_fn_dir"
  awk '{ gsub(/pub fn poly_eval_horner\(/, "fn _poly_eval_horner("); print }' "$(to_safe_path "$macro_fn_dir/src/lib.rs")" > "$macro_fn_dir/src/lib.rs.tmp"
  printf '\nnoop!(\npub fn poly_eval_horner(c: &[f64], x: f64) -> f64 { x }\n);\n' >> "$macro_fn_dir/src/lib.rs.tmp"
  mv -- "$macro_fn_dir/src/lib.rs.tmp" "$macro_fn_dir/src/lib.rs"
  expect_fail "macro-wrapped pub fn poly_eval_horner" "$macro_fn_dir"

  # 11. Spaced include ! and multi-line #[path\n = ...] must fail
  local inc_dir="$TMPDIR_WORK/spaced-include"
  make_fixture_copy "$src_crate" "$inc_dir"
  printf '\ninclude ! ("outside.rs");\n' >> "$inc_dir/src/lib.rs"
  expect_fail "spaced include ! macro" "$inc_dir"

  local path_attr_dir="$TMPDIR_WORK/multiline-path-attr"
  make_fixture_copy "$src_crate" "$path_attr_dir"
  printf '\n#[\n  path\n  = "outside.rs"\n]\nmod sneaky;\n' >> "$path_attr_dir/src/lib.rs"
  expect_fail "multi-line #[path = ...] external module" "$path_attr_dir"

  # 12. Symlinked crate directory (even with trailing slash) must fail
  local sym_dir="$TMPDIR_WORK/sym-clean"
  ln -s -- "$clean_dir" "$sym_dir"
  expect_fail "symlinked crate dir with trailing slash" "$sym_dir/"

  # 13. Empty directory (anti-vacuity) must fail
  local empty_dir="$TMPDIR_WORK/empty"
  mkdir -p -- "$empty_dir"
  expect_fail "empty directory anti-vacuity" "$empty_dir"

  # 14. Dash-prefixed TMPDIR (make_work_dir) and dash-prefixed relative crate dir must work safely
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

  printf 'verify-replace-definition-search: self-test PASS (%d checks)\n' "$SELF_TEST_CHECKS"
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
      local target="examples/replace-definition-search"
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
