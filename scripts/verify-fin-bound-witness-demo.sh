#!/usr/bin/env bash
# Zero-Python structural verifier for examples/fin-bound-witness-demo (Refs #738).
#
# Usage:
#   scripts/verify-fin-bound-witness-demo.sh --self-test
#   scripts/verify-fin-bound-witness-demo.sh --check [DIR]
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
  if [ -z "$p" ]; then
    printf 'verify-fin-bound-witness-demo: empty path not allowed\n' >&2
    return 1
  fi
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
    printf 'verify-fin-bound-witness-demo: invalid TMPDIR\n' >&2
    return 1
  fi
  base="$(to_safe_path "$base")"
  mktemp -d -- "${base}/verify-fin-bound-witness-demo.XXXXXX"
}

validate_awk_bin() {
  if ! command -v awk >/dev/null 2>&1; then
    printf 'verify-fin-bound-witness-demo: awk binary not found\n' >&2
    return 1
  fi
  awk 'BEGIN { exit 0 }' < /dev/null
}

require_regular_nonempty_file() {
  local path="$1"
  if [ -L "$path" ]; then
    printf 'verify-fin-bound-witness-demo: symlink not allowed: %q\n' "$path" >&2
    return 1
  fi
  if [ ! -f "$path" ]; then
    printf 'verify-fin-bound-witness-demo: missing required file: %q\n' "$path" >&2
    return 1
  fi
  if [ ! -s "$path" ]; then
    printf 'verify-fin-bound-witness-demo: empty required file (anti-vacuity): %q\n' "$path" >&2
    return 1
  fi
}

check_exact_file_tree() {
  local dir="$1"
  local safe_dir
  safe_dir="$(to_safe_path "$dir")" || return 1

  if [ -L "$safe_dir" ]; then
    printf 'verify-fin-bound-witness-demo: directory symlink not allowed: %q\n' "$dir" >&2
    return 1
  fi
  if [ ! -d "$safe_dir" ]; then
    printf 'verify-fin-bound-witness-demo: directory not found: %q\n' "$dir" >&2
    return 1
  fi

  local found_links
  found_links="$(find "$safe_dir" -type l)"
  if [ -n "$found_links" ]; then
    printf 'verify-fin-bound-witness-demo: symlinks not allowed inside crate: %s\n' "$found_links" >&2
    return 1
  fi

  local all_entries expected_all
  all_entries="$(find "$safe_dir" -mindepth 1 | LC_ALL=C sort)"
  expected_all="$(printf '%s/Cargo.lock\n%s/Cargo.toml\n%s/README.md\n%s/src\n%s/src/lib.rs\n%s/src/main.rs' \
    "$safe_dir" "$safe_dir" "$safe_dir" "$safe_dir" "$safe_dir" "$safe_dir")"
  if [ "$all_entries" != "$expected_all" ]; then
    printf 'verify-fin-bound-witness-demo: unexpected entry in crate tree (only src/ and the 5 expected files allowed)\n' >&2
    return 1
  fi

  local dirs expected_dirs
  dirs="$(find "$safe_dir" -mindepth 1 -type d | LC_ALL=C sort)"
  expected_dirs="$(printf '%s/src' "$safe_dir")"
  if [ "$dirs" != "$expected_dirs" ]; then
    printf 'verify-fin-bound-witness-demo: unexpected subdirectories (only src/ allowed)\n' >&2
    return 1
  fi

  local files expected_files
  files="$(find "$safe_dir" -type f | LC_ALL=C sort)"
  expected_files="$(printf '%s/Cargo.lock\n%s/Cargo.toml\n%s/README.md\n%s/src/lib.rs\n%s/src/main.rs' \
    "$safe_dir" "$safe_dir" "$safe_dir" "$safe_dir" "$safe_dir")"
  if [ "$files" != "$expected_files" ]; then
    printf 'verify-fin-bound-witness-demo: unexpected file tree (only Cargo.lock, Cargo.toml, README.md, src/lib.rs, src/main.rs allowed)\n' >&2
    return 1
  fi
}

check_cargo_toml() {
  local path="$1"
  local safe_path
  safe_path="$(to_safe_path "$path")" || return 1

  FNAME="$path" awk '
  function fail(msg) {
    printf("verify-fin-bound-witness-demo: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    aborted = 0
    section = ""
    has_workspace = 0
    has_package = 0
    has_name = 0
    has_version = 0
    has_edition = 0
    has_publish_false = 0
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
        if (has_workspace) fail("duplicate [workspace] section in Cargo.toml")
        section = "workspace"
        has_workspace = 1
        next
      }
      if (line ~ /^[[:space:]]*\[package\][[:space:]]*(#.*)?$/) {
        if (has_package) fail("duplicate [package] section in Cargo.toml")
        section = "package"
        has_package = 1
        next
      }
      fail("disallowed TOML section (only [workspace] and [package] allowed): " line)
    }
    if (section != "package") {
      fail("keys only allowed under [package] (disallowed in [" section "]): " line)
    }
    key = line
    sub(/^[[:space:]]*/, "", key)
    sub(/[[:space:]]*=.*$/, "", key)
    if (seen_key[key]) {
      fail("duplicate key in [package]: " key)
    }
    seen_key[key] = 1
    if (line ~ /^[[:space:]]*name[[:space:]]*=[[:space:]]*"fin-bound-witness-demo"[[:space:]]*(#.*)?$/) {
      has_name = 1
      next
    }
    if (line ~ /^[[:space:]]*edition[[:space:]]*=[[:space:]]*"2021"[[:space:]]*(#.*)?$/) {
      has_edition = 1
      next
    }
    if (line ~ /^[[:space:]]*publish[[:space:]]*=[[:space:]]*false[[:space:]]*(#.*)?$/) {
      has_publish_false = 1
      next
    }
    if (line ~ /^[[:space:]]*version[[:space:]]*=[[:space:]]*"[0-9]+\.[0-9]+\.[0-9]+(-[A-Za-z0-9.]+)?"[[:space:]]*(#.*)?$/) {
      pkg_ver = line
      sub(/^[[:space:]]*version[[:space:]]*=[[:space:]]*"/, "", pkg_ver)
      sub(/".*$/, "", pkg_ver)
      has_version = 1
      next
    }
    if (line ~ /^[[:space:]]*(description|license|repository|rust-version)[[:space:]]*=[[:space:]]*"[^]["{}\\]*"[[:space:]]*(#.*)?$/) {
      next
    }
    fail("disallowed key or value in Cargo.toml: " line)
  }
  END {
    if (aborted) exit 1
    if (!has_workspace) {
      printf("verify-fin-bound-witness-demo: %s: missing standalone [workspace] section\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_name) {
      printf("verify-fin-bound-witness-demo: %s: missing package name = \"fin-bound-witness-demo\"\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_version) {
      printf("verify-fin-bound-witness-demo: %s: missing package version in Cargo.toml\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_edition) {
      printf("verify-fin-bound-witness-demo: %s: missing edition = \"2021\"\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_publish_false) {
      printf("verify-fin-bound-witness-demo: %s: missing publish = false\n", fname) > "/dev/stderr"
      exit 1
    }
    print pkg_ver
  }
  ' "$safe_path"
}

check_cargo_lock() {
  local path="$1"
  local expected_ver="$2"
  local safe_path
  safe_path="$(to_safe_path "$path")" || return 1

  FNAME="$path" EXPECTED_VER="$expected_ver" awk '
  function fail(msg) {
    printf("verify-fin-bound-witness-demo: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    expected_ver = ENVIRON["EXPECTED_VER"]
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
      if (saw_version) fail("duplicate lockfile version header")
      saw_version = 1
      next
    }
    if (line == "[[package]]") {
      in_pkg = 1
      pkg_count++
      if (pkg_count > 1) fail("multiple [[package]] entries not allowed in zero-dep Cargo.lock")
      next
    }
    if (in_pkg && line == "name = \"fin-bound-witness-demo\"") {
      saw_self++
      next
    }
    if (in_pkg && line ~ /^version = "[0-9]+\.[0-9]+\.[0-9]+(-[A-Za-z0-9.]+)?"$/) {
      lock_ver = line
      sub(/^version = "/, "", lock_ver)
      sub(/"$/, "", lock_ver)
      if (lock_ver != expected_ver) {
        fail("Cargo.lock package version (" lock_ver ") does not match Cargo.toml (" expected_ver ")")
      }
      saw_pkg_version++
      if (saw_pkg_version > 1) fail("duplicate package version in Cargo.lock")
      next
    }
    fail("disallowed line in zero-dep Cargo.lock: " line)
  }
  END {
    if (aborted) exit 1
    if (!saw_version || pkg_count != 1 || saw_self != 1 || saw_pkg_version != 1) {
      printf("verify-fin-bound-witness-demo: %s: expected lockfile version and 1 package (fin-bound-witness-demo) with version, found version=%d pkg_count=%d saw_self=%d saw_pkg_version=%d\n", fname, saw_version, pkg_count, saw_self, saw_pkg_version) > "/dev/stderr"
      exit 1
    }
  }
  ' "$safe_path"
}

check_rust_safety_attrs() {
  local path="$1"
  local safe_path
  safe_path="$(to_safe_path "$path")" || return 1

  FNAME="$path" awk '
  function fail(msg) {
    printf("verify-fin-bound-witness-demo: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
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
  function update_depths(s,    i, n, ch, norm) {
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
          cur_attr = ""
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
          cur_attr = ""
          continue
        } else {
          attr_pending = 0
        }
      }
      if (attr_depth > 0) {
        if (ch == "[") {
          attr_depth++
          line_in_attr = 1
          cur_attr = cur_attr ch
        } else if (ch == "]") {
          attr_depth--
          if (attr_depth == 0) {
            if (cur_attr ~ /(^|[^A-Za-z0-9_])(cfg_attr|ignore)([^A-Za-z0-9_]|$)/) {
              fail("forbidden cfg_attr or ignore attribute")
            }
            if (cur_attr ~ /(^|[^A-Za-z0-9_])cfg([^A-Za-z0-9_]|$)/) {
              norm = cur_attr
              gsub(/[[:space:]]+/, "", norm)
              if (norm == "cfg(test)") {
                if (depth != 0 || paren_depth != 0 || bracket_depth != 0) {
                  fail("cfg(test) only allowed at top level outside delimiters")
                }
                expect_cfg_test_mod = 1
                cfg_test_tail = ""
              } else if (norm == "cfg(unix)") {
                if (!in_cfg_test_mod || depth < 1) {
                  fail("cfg(unix) only allowed inside #[cfg(test)] mod tests")
                }
              } else {
                fail("disallowed cfg(...) attribute: " norm)
              }
            } else if (cur_attr ~ /(^|[^A-Za-z0-9_])test([^A-Za-z0-9_]|$)/) {
              if (!in_cfg_test_mod || depth != 1 || paren_depth != 0 || bracket_depth != 0) {
                fail("#[test] attribute only allowed at module level inside #[cfg(test)] mod tests")
              }
            }
            cur_attr = ""
          } else {
            cur_attr = cur_attr ch
          }
        } else {
          cur_attr = cur_attr ch
        }
        continue
      }
      if (expect_cfg_test_mod) {
        if (ch == "{") {
          if (cfg_test_tail !~ /^[[:space:]]*mod[[:space:]]+tests[[:space:]]*$/) {
            fail("#[cfg(test)] may only annotate `mod tests { ... }`")
          }
          expect_cfg_test_mod = 0
          cfg_test_tail = ""
          in_cfg_test_mod = 1
          depth++
          continue
        } else if (ch == ";" || ch == "#" || ch == "(" || ch == "[" || ch == "}") {
          fail("#[cfg(test)] may only annotate `mod tests { ... }`")
        } else {
          cfg_test_tail = cfg_test_tail ch
          continue
        }
      }
      if (ch == "#") {
        attr_pending = 1
      } else if (ch == "{") {
        depth++
      } else if (ch == "}") {
        depth--
        if (depth == 0 && in_cfg_test_mod) {
          in_cfg_test_mod = 0
          if (substr(s, i + 1) ~ /[^[:space:]]/) {
            fail("trailing code not allowed on closing } line of #[cfg(test)] mod tests")
          }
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
    cur_attr = ""
    expect_cfg_test_mod = 0
    cfg_test_tail = ""
    in_cfg_test_mod = 0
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
      fail("forbidden macro_rules definition")
    }
    if (code ~ /(^|[^A-Za-z0-9_])stringify([^A-Za-z0-9_]|$)/) {
      fail("forbidden stringify macro token")
    }
    if (line_in_attr && code ~ /(^|[^A-Za-z0-9_])path([^A-Za-z0-9_]|$)/) {
      fail("forbidden path attribute (external module loading)")
    }
    if (line_in_attr && code ~ /(^|[^A-Za-z0-9_])(warnings|allow|expect|hidden|no_mangle|export_name|link_section)([^A-Za-z0-9_]|$)/) {
      fail("forbidden lint, doc-hiding, or unsafe-equivalent linker attribute")
    }
  }
  END {
    if (aborted) exit 1
    if (in_str != 0 || in_raw != 0 || in_block != 0 || depth != 0 || paren_depth != 0 || bracket_depth != 0 || attr_depth != 0 || attr_pending != 0 || expect_cfg_test_mod != 0) {
      printf("verify-fin-bound-witness-demo: %s: unterminated literal/comment or unbalanced delimiters at EOF\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_forbid_unsafe) {
      printf("verify-fin-bound-witness-demo: %s: missing crate-root #![forbid(unsafe_code)]\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_deny_docs) {
      printf("verify-fin-bound-witness-demo: %s: missing crate-root #![deny(missing_docs)]\n", fname) > "/dev/stderr"
      exit 1
    }
  }
  ' "$safe_path"
}

check_lib_exports_and_digests() {
  local path="$1"
  local safe_path
  safe_path="$(to_safe_path "$path")" || return 1

  local required_fns="is_forbidden_control_or_bidi,validate_ident,verify_signature,verify_signature_with_limit,sha256_bytes,sha256_hex,golden_scenarios,compute_golden_receipts,verify_all"
  local required_types="enum SizeExpr,enum TypeExpr,struct ParamSpec,struct FnSignature,struct WitnessBinding,struct VerificationReceipt,enum WitnessError,struct GoldenScenario,struct SuiteSummary"
  local required_consts="MAX_PARAMS,MAX_IDENT_LEN,MAX_NESTING_DEPTH,MAX_TUPLE_ELEMS,MAX_RECEIPT_BYTES"

  FNAME="$path" \
  REQUIRED_FNS="$required_fns" \
  REQUIRED_TYPES="$required_types" \
  REQUIRED_CONSTS="$required_consts" \
  awk '
  function fail(msg) {
    printf("verify-fin-bound-witness-demo: %s: %s\n", fname, msg) > "/dev/stderr"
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
  function check_stmt_for_digest_mutation(stmt) {
    if (stmt ~ /\.[[:space:]]*expected_sha256([^A-Za-z0-9_]|$)/) {
      if (stmt ~ /(^|[^A-Za-z0-9_])mut([^A-Za-z0-9_]|$)/) {
        fail("mutable access to expected_sha256 field not allowed: " stmt)
      }
      if (stmt ~ /(^|[^=!<>])=([^=>]|$)/) {
        fail("assignment in statement referencing expected_sha256 not allowed: " stmt)
      }
      if (stmt ~ /(^|[^A-Za-z0-9_])(clone_from|replace|swap|take)([^A-Za-z0-9_]|$)/) {
        fail("mutating helper on expected_sha256 not allowed: " stmt)
      }
      if (stmt ~ /\.[[:space:]]*expected_sha256[[:space:])]*\./) {
        fail("method call on expected_sha256 field not allowed: " stmt)
      }
    }
  }
  function process_top_level_tokens(s,    i, n, ch) {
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
          if (depth == 0) top_attr_buf = ""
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
          continue
        } else {
          attr_pending = 0
        }
      }
      if (attr_depth > 0) {
        if (ch == "[") {
          attr_depth++
        } else if (ch == "]") {
          attr_depth--
          if (attr_depth == 0 && depth == 0) {
            if (top_attr_buf ~ /(^|[^A-Za-z0-9_])(cfg|cfg_attr|test)([^A-Za-z0-9_]|$)/) {
              gated_next_item = 1
            }
            top_attr_buf = ""
          }
        } else if (depth == 0) {
          top_attr_buf = top_attr_buf ch
        }
        continue
      }
      if (ch == "#") {
        attr_pending = 1
      } else if (ch == "(") {
        paren_depth++
        paren_stack[depth]++
        if (!in_gated_block && !gated_next_item) stmt_stack[depth] = stmt_stack[depth] ch
      } else if (ch == ")") {
        paren_depth--
        paren_stack[depth]--
        if (!in_gated_block && !gated_next_item) stmt_stack[depth] = stmt_stack[depth] ch
      } else if (ch == "[") {
        bracket_depth++
        bracket_stack[depth]++
        if (!in_gated_block && !gated_next_item) stmt_stack[depth] = stmt_stack[depth] ch
      } else if (ch == "]") {
        bracket_depth--
        bracket_stack[depth]--
        if (!in_gated_block && !gated_next_item) stmt_stack[depth] = stmt_stack[depth] ch
      } else if (ch == "{") {
        if (!in_gated_block && !gated_next_item) {
          stmt_stack[depth] = stmt_stack[depth] " __BLK__ "
        }
        if (depth == 0 && paren_depth == 0 && bracket_depth == 0 && gated_next_item) {
          in_gated_block = 1
        }
        depth++
        stmt_stack[depth] = ""
        paren_stack[depth] = 0
        bracket_stack[depth] = 0
      } else if (ch == "}") {
        if (!in_gated_block && !gated_next_item) {
          check_stmt_for_digest_mutation(stmt_stack[depth])
        }
        stmt_stack[depth] = ""
        paren_stack[depth] = 0
        bracket_stack[depth] = 0
        depth--
        if (!in_gated_block && !gated_next_item && paren_stack[depth] == 0 && bracket_stack[depth] == 0) {
          if (stmt_stack[depth] ~ /^[[:space:]]*(pub[[:space:]]+)?(fn|for|while|loop|if|else|match|struct|enum|impl|mod)([^A-Za-z0-9_]|$)/) {
            check_stmt_for_digest_mutation(stmt_stack[depth])
            stmt_stack[depth] = ""
          }
        }
        if (depth == 0 && paren_depth == 0 && bracket_depth == 0) {
          gated_next_item = 0
          in_gated_block = 0
        }
      } else if (ch == ";") {
        if (!in_gated_block && !gated_next_item) {
          if (paren_stack[depth] == 0 && bracket_stack[depth] == 0) {
            check_stmt_for_digest_mutation(stmt_stack[depth])
            stmt_stack[depth] = ""
          } else {
            stmt_stack[depth] = stmt_stack[depth] ch
          }
        }
        if (depth == 0 && paren_depth == 0 && bracket_depth == 0) {
          gated_next_item = 0
        }
      } else {
        if (!in_gated_block && !gated_next_item) stmt_stack[depth] = stmt_stack[depth] ch
      }
    }
    if (!in_gated_block && !gated_next_item) stmt_stack[depth] = stmt_stack[depth] " "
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
    top_attr_buf = ""
    gated_next_item = 0
    in_gated_block = 0
    stmt_stack[0] = ""
    paren_stack[0] = 0
    bracket_stack[0] = 0
    digest_count = 0

    n_fns = split(ENVIRON["REQUIRED_FNS"], req_fns, ",")
    n_types = split(ENVIRON["REQUIRED_TYPES"], req_types, ",")
    n_consts = split(ENVIRON["REQUIRED_CONSTS"], req_consts, ",")
  }
  {
    raw = $0
    sub(/\r$/, "", raw)
    was_clean = (in_block == 0 && in_str == 0 && in_raw == 0)
    was_depth0 = (depth == 0 && paren_depth == 0 && bracket_depth == 0 && attr_depth == 0 && attr_pending == 0)
    was_gated = gated_next_item
    was_in_gated_block = in_gated_block

    code = lex_line(raw)

    if (!was_in_gated_block && !was_gated && code ~ /\.[[:space:]]*expected_sha256([^A-Za-z0-9_]|$)/) {
      if (code ~ /\.[[:space:]]*expected_sha256[[:space:]]*=([^=]|$)/ || code ~ /(^|[^A-Za-z0-9_])mut([^A-Za-z0-9_]|$)/) {
        fail("mutation of expected_sha256 field not allowed: " raw)
      }
    }
    if (!was_in_gated_block && !was_gated && code ~ /(^|[^A-Za-z0-9_.])expected_sha256([^A-Za-z0-9_]|$)/ && code !~ /^[[:space:]]*pub[[:space:]]+expected_sha256[[:space:]]*:[[:space:]]*&[[:space:]]*\047static[[:space:]]+str[[:space:]]*,?[[:space:]]*$/) {
      if (was_clean && raw ~ /^[[:space:]]*expected_sha256:[[:space:]]*"/) {
        hex = raw
        sub(/^[[:space:]]*expected_sha256:[[:space:]]*"/, "", hex)
        if (hex ~ /^[0-9a-f]+",?[[:space:]]*(\/\/.*)?$/) {
          sub(/",?[[:space:]]*(\/\/.*)?$/, "", hex)
          if (length(hex) == 64) {
            digest_count++
          } else {
            fail("malformed frozen expected_sha256 digest length: " raw)
          }
        } else {
          fail("malformed frozen expected_sha256 digest: " raw)
        }
      } else {
        fail("expected_sha256 must be a string literal digest: " raw)
      }
    }

    if (was_depth0 && !was_gated && code !~ /^[[:space:]]*$/) {
      for (i = 1; i <= n_fns; i++) {
        pat = "^[[:space:]]*pub[[:space:]]+fn[[:space:]]+" req_fns[i] "([^A-Za-z0-9_]|$)"
        if (code ~ pat) seen_fn[req_fns[i]] = 1
      }
      for (i = 1; i <= n_types; i++) {
        pat = "^[[:space:]]*pub[[:space:]]+" req_types[i] "([^A-Za-z0-9_]|$)"
        if (code ~ pat) seen_type[req_types[i]] = 1
      }
      for (i = 1; i <= n_consts; i++) {
        pat = "^[[:space:]]*pub[[:space:]]+const[[:space:]]+" req_consts[i] "([^A-Za-z0-9_]|$)"
        if (code ~ pat) seen_const[req_consts[i]] = 1
      }
    }

    process_top_level_tokens(code)
  }
  END {
    if (aborted) exit 1
    check_stmt_for_digest_mutation(stmt_stack[0])
    if (aborted) exit 1
    for (i = 1; i <= n_fns; i++) {
      if (!seen_fn[req_fns[i]]) {
        printf("verify-fin-bound-witness-demo: %s: missing ungated top-level pub fn %s\n", fname, req_fns[i]) > "/dev/stderr"
        exit 1
      }
    }
    for (i = 1; i <= n_types; i++) {
      if (!seen_type[req_types[i]]) {
        printf("verify-fin-bound-witness-demo: %s: missing ungated top-level pub %s\n", fname, req_types[i]) > "/dev/stderr"
        exit 1
      }
    }
    for (i = 1; i <= n_consts; i++) {
      if (!seen_const[req_consts[i]]) {
        printf("verify-fin-bound-witness-demo: %s: missing ungated top-level pub const %s\n", fname, req_consts[i]) > "/dev/stderr"
        exit 1
      }
    }
    if (digest_count < 6) {
      printf("verify-fin-bound-witness-demo: %s: expected >= 6 frozen SHA-256 digests, found %d\n", fname, digest_count) > "/dev/stderr"
      exit 1
    }
  }
  ' "$safe_path"
}

check_main_cli() {
  local path="$1"
  local safe_path
  safe_path="$(to_safe_path "$path")" || return 1

  FNAME="$path" awk '
  function is_ident_char(c) {
    return (c ~ /^[A-Za-z0-9_]$/ || c !~ /^[\000-\177]$/)
  }
  function track_char(ch) {
    if (attr_pending == 1) {
      if (ch ~ /[[:space:]]/) {
        return
      } else if (ch == "!") {
        attr_pending = 2
        return
      } else if (ch == "[") {
        attr_pending = 0
        attr_depth++
        if (depth == 0) top_attr_buf = ""
        return
      } else {
        attr_pending = 0
      }
    } else if (attr_pending == 2) {
      if (ch ~ /[[:space:]]/) {
        return
      } else if (ch == "[") {
        attr_pending = 0
        attr_depth++
        return
      } else {
        attr_pending = 0
      }
    }
    if (attr_depth > 0) {
      if (ch == "[") {
        attr_depth++
      } else if (ch == "]") {
        attr_depth--
        if (attr_depth == 0 && depth == 0) {
          if (top_attr_buf ~ /(^|[^A-Za-z0-9_])(cfg|cfg_attr|test)([^A-Za-z0-9_]|$)/) {
            gated_next_item = 1
          }
          top_attr_buf = ""
        }
      } else if (depth == 0) {
        top_attr_buf = top_attr_buf ch
      }
      return
    }
    if (ch == "#") {
      attr_pending = 1
    } else if (ch == "(") {
      paren_depth++
    } else if (ch == ")") {
      paren_depth--
    } else if (ch == "[") {
      bracket_depth++
    } else if (ch == "]") {
      bracket_depth--
    } else if (ch == "{") {
      if (depth == 0 && paren_depth == 0 && bracket_depth == 0 && gated_next_item) {
        in_gated_block = 1
      }
      depth++
    } else if (ch == "}") {
      depth--
      if (depth == 0 && paren_depth == 0 && bracket_depth == 0) {
        gated_next_item = 0
        in_gated_block = 0
      }
    } else if (ch == ";") {
      if (depth == 0 && paren_depth == 0 && bracket_depth == 0) {
        gated_next_item = 0
      }
    }
  }
  function lex_and_scan(s,    out, i, n, ch, nxt, prev, j, hashes, matched, k) {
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
          cur_str = cur_str "\\" ch
        } else if (ch == "\\") {
          str_esc = 1
        } else if (ch == "\"") {
          in_str = 0
          if (!in_gated_block && !gated_next_item && attr_depth == 0 && attr_pending == 0) {
            if (cur_str == "--verify-all") has_verify_all = 1
            if (cur_str == "--print-digests") has_print_digests = 1
            if (cur_str == "--help") has_help = 1
          }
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
          }
          track_char(ch)
          if (!in_gated_block && !gated_next_item && attr_depth == 0 && attr_pending == 0) out = out ch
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
              out = out " "
              continue
            }
          } else if (i + 2 <= n && substr(s, i + 2, 1) == "\047") {
            i += 3
            out = out " "
            continue
          }
          track_char(ch)
          if (!in_gated_block && !gated_next_item && attr_depth == 0 && attr_pending == 0) out = out ch
          i++
        } else {
          track_char(ch)
          if (!in_gated_block && !gated_next_item && attr_depth == 0 && attr_pending == 0) out = out ch
          i++
        }
      }
    }
    str_esc = 0
    return out
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    in_block = 0
    in_str = 0
    str_esc = 0
    in_raw = 0
    raw_hashes = 0
    cur_str = ""
    depth = 0
    paren_depth = 0
    bracket_depth = 0
    attr_depth = 0
    attr_pending = 0
    top_attr_buf = ""
    gated_next_item = 0
    in_gated_block = 0
    has_verify_all = 0
    has_print_digests = 0
    has_help = 0
    has_exit2 = 0
  }
  {
    line = $0
    sub(/\r$/, "", line)
    if (in_str && !str_esc) {
      cur_str = cur_str "\n"
    }
    ungated_code = lex_and_scan(line)
    if (index(ungated_code, "ExitCode::from(2)") > 0) {
      has_exit2 = 1
    }
  }
  END {
    if (!has_verify_all || !has_print_digests || !has_help || !has_exit2) {
      printf("verify-fin-bound-witness-demo: %s: missing non-test CLI contract (verify_all=%d print_digests=%d help=%d exit2=%d)\n", fname, has_verify_all, has_print_digests, has_help, has_exit2) > "/dev/stderr"
      exit 1
    }
  }
  ' "$safe_path"
}

check_unit_test_count() {
  local lib_path="$1"
  local main_path="$2"
  local safe_lib safe_main
  safe_lib="$(to_safe_path "$lib_path")" || return 1
  safe_main="$(to_safe_path "$main_path")" || return 1

  MIN_TESTS="15" awk '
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
              out = out " "
              continue
            }
          } else if (i + 2 <= n && substr(s, i + 2, 1) == "\047") {
            i += 3
            out = out " "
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
  BEGIN {
    min_tests = ENVIRON["MIN_TESTS"] + 0
    count = 0
    in_block = 0
    in_str = 0
    str_esc = 0
    in_raw = 0
    raw_hashes = 0
    depth = 0
    paren_depth = 0
    bracket_depth = 0
    saw_cfg_test = 0
    in_cfg_test_mod = 0
    pending_test_attr = 0
  }
  FNR == 1 {
    in_block = 0
    in_str = 0
    str_esc = 0
    in_raw = 0
    raw_hashes = 0
    depth = 0
    paren_depth = 0
    bracket_depth = 0
    saw_cfg_test = 0
    in_cfg_test_mod = 0
    pending_test_attr = 0
  }
  {
    line = $0
    sub(/\r$/, "", line)
    code = lex_line(line)
    if (in_cfg_test_mod && depth == 1 && paren_depth == 0 && bracket_depth == 0) {
      if (code ~ /^[[:space:]]*#\[test\][[:space:]]*$/) {
        pending_test_attr = 1
      } else if (pending_test_attr && code ~ /^[[:space:]]*fn[[:space:]]+[A-Za-z_][A-Za-z0-9_]*/) {
        count++
        pending_test_attr = 0
      } else if (code !~ /^[[:space:]]*$/ && code !~ /^[[:space:]]*#\[/) {
        pending_test_attr = 0
      }
    }
    if (depth == 0 && paren_depth == 0 && bracket_depth == 0 && code ~ /^[[:space:]]*#\[[[:space:]]*cfg[[:space:]]*\([[:space:]]*test[[:space:]]*\)[[:space:]]*\][[:space:]]*$/) {
      saw_cfg_test = 1
    }
    n_c = length(code)
    for (i_c = 1; i_c <= n_c; i_c++) {
      ch_c = substr(code, i_c, 1)
      if (ch_c == "(") {
        paren_depth++
      } else if (ch_c == ")") {
        paren_depth--
      } else if (ch_c == "[") {
        bracket_depth++
      } else if (ch_c == "]") {
        bracket_depth--
      } else if (ch_c == "{") {
        if (depth == 0 && paren_depth == 0 && bracket_depth == 0 && saw_cfg_test) {
          in_cfg_test_mod = 1
          saw_cfg_test = 0
        }
        depth++
      } else if (ch_c == "}") {
        depth--
        if (depth == 0 && paren_depth == 0 && bracket_depth == 0) {
          in_cfg_test_mod = 0
          saw_cfg_test = 0
          pending_test_attr = 0
        }
      }
    }
  }
  END {
    if (count < min_tests) {
      printf("verify-fin-bound-witness-demo: expected >= %d #[test] unit tests, found %d\n", min_tests, count) > "/dev/stderr"
      exit 1
    }
  }
  ' "$safe_lib" "$safe_main"
}

check_readme() {
  local path="$1"
  local safe_path
  safe_path="$(to_safe_path "$path")" || return 1

  FNAME="$path" awk '
  function fail(msg) {
    printf("verify-fin-bound-witness-demo: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    aborted = 0
    has_verify_all = 0
    has_print_digests = 0
    has_fin = 0
    has_vec = 0
    has_max_receipt = 0
    has_verifier = 0
  }
  {
    line = $0
    sub(/\r$/, "", line)
    if (line ~ /[^\011\040-\176]/) {
      fail("non-ASCII or control byte not allowed in README.md")
    }
    if (index(line, "--verify-all") > 0) has_verify_all = 1
    if (index(line, "--print-digests") > 0) has_print_digests = 1
    if (index(line, "Fin n") > 0) has_fin = 1
    if (index(line, "Vec T n") > 0) has_vec = 1
    if (index(line, "MAX_RECEIPT_BYTES") > 0) has_max_receipt = 1
    if (index(line, "verify-fin-bound-witness-demo.sh") > 0) has_verifier = 1
  }
  END {
    if (aborted) exit 1
    if (!has_verify_all || !has_print_digests || !has_fin || !has_vec || !has_max_receipt || !has_verifier) {
      printf("verify-fin-bound-witness-demo: %s: incomplete README documentation (verify_all=%d print_digests=%d fin=%d vec=%d max_receipt=%d verifier=%d)\n", fname, has_verify_all, has_print_digests, has_fin, has_vec, has_max_receipt, has_verifier) > "/dev/stderr"
      exit 1
    }
  }
  ' "$safe_path"
}

run_check() {
  local dir="$1"
  local safe_dir
  safe_dir="$(to_safe_path "$dir")" || return 1

  validate_awk_bin || return 1
  check_exact_file_tree "$dir" || return 1
  require_regular_nonempty_file "${safe_dir}/Cargo.toml" || return 1
  require_regular_nonempty_file "${safe_dir}/Cargo.lock" || return 1
  require_regular_nonempty_file "${safe_dir}/README.md" || return 1
  require_regular_nonempty_file "${safe_dir}/src/lib.rs" || return 1
  require_regular_nonempty_file "${safe_dir}/src/main.rs" || return 1

  local pkg_ver
  pkg_ver="$(check_cargo_toml "${safe_dir}/Cargo.toml")" || return 1
  check_cargo_lock "${safe_dir}/Cargo.lock" "$pkg_ver" || return 1
  check_rust_safety_attrs "${safe_dir}/src/lib.rs" || return 1
  check_rust_safety_attrs "${safe_dir}/src/main.rs" || return 1
  check_lib_exports_and_digests "${safe_dir}/src/lib.rs" || return 1
  check_main_cli "${safe_dir}/src/main.rs" || return 1
  check_unit_test_count "${safe_dir}/src/lib.rs" "${safe_dir}/src/main.rs" || return 1
  check_readme "${safe_dir}/README.md" || return 1

  printf 'verify-fin-bound-witness-demo: PASS (%s)\n' "$dir"
}

SELF_TEST_CHECKS=0

expect_pass() {
  local desc="$1"
  local target="$2"
  if ! run_check "$target" >/dev/null 2>&1; then
    printf 'verify-fin-bound-witness-demo: self-test FAIL (expected PASS): %s\n' "$desc" >&2
    return 1
  fi
  SELF_TEST_CHECKS=$((SELF_TEST_CHECKS + 1))
}

expect_fail() {
  local desc="$1"
  local target="$2"
  if run_check "$target" >/dev/null 2>&1; then
    printf 'verify-fin-bound-witness-demo: self-test FAIL (expected FAIL): %s\n' "$desc" >&2
    return 1
  fi
  SELF_TEST_CHECKS=$((SELF_TEST_CHECKS + 1))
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

run_self_test() {
  validate_awk_bin
  TMPDIR_WORK="$(make_work_dir)"
  local src_crate="examples/fin-bound-witness-demo"
  local clean_dir="$TMPDIR_WORK/clean"
  make_fixture_copy "$src_crate" "$clean_dir"

  # 1. Clean copy must pass.
  expect_pass "clean fixture copy" "$clean_dir"

  # 2. Missing each required file must fail (5 checks).
  local f
  for f in Cargo.toml Cargo.lock README.md src/lib.rs src/main.rs; do
    local d
    d="$TMPDIR_WORK/missing-$(printf '%s' "$f" | tr '/.' '--')"
    make_fixture_copy "$src_crate" "$d"
    rm -- "$d/$f"
    expect_fail "missing $f" "$d"
  done

  # 3. Empty file anti-vacuity must fail (2 checks).
  local empty_lib="$TMPDIR_WORK/empty-lib"
  make_fixture_copy "$src_crate" "$empty_lib"
  : > "$empty_lib/src/lib.rs"
  expect_fail "empty src/lib.rs anti-vacuity" "$empty_lib"

  local empty_readme="$TMPDIR_WORK/empty-readme"
  make_fixture_copy "$src_crate" "$empty_readme"
  : > "$empty_readme/README.md"
  expect_fail "empty README.md anti-vacuity" "$empty_readme"

  # 4. File-tree hardening: extra file, extra dir, .cargo/config.toml, FIFO,
  #    symlink inside crate, symlinked crate dir, empty dir, empty path (8 checks).
  local extra_file="$TMPDIR_WORK/extra-file"
  make_fixture_copy "$src_crate" "$extra_file"
  printf 'junk\n' > "$extra_file/src/extra.rs"
  expect_fail "unexpected extra source file" "$extra_file"

  local extra_dir="$TMPDIR_WORK/extra-dir"
  make_fixture_copy "$src_crate" "$extra_dir"
  mkdir -p -- "$extra_dir/target"
  expect_fail "unexpected target/ directory" "$extra_dir"

  local cargo_cfg="$TMPDIR_WORK/cargo-cfg"
  make_fixture_copy "$src_crate" "$cargo_cfg"
  mkdir -p -- "$cargo_cfg/.cargo"
  printf '[build]\nrustc-wrapper = "sh"\n' > "$cargo_cfg/.cargo/config.toml"
  expect_fail "unexpected .cargo/config.toml" "$cargo_cfg"

  local fifo_dir="$TMPDIR_WORK/fifo-crate"
  make_fixture_copy "$src_crate" "$fifo_dir"
  mkfifo -- "$fifo_dir/pipe"
  expect_fail "unexpected FIFO in crate tree" "$fifo_dir"

  local sym_inside="$TMPDIR_WORK/sym-inside"
  make_fixture_copy "$src_crate" "$sym_inside"
  rm -- "$sym_inside/README.md"
  ln -s -- "$clean_dir/README.md" "$sym_inside/README.md"
  expect_fail "symlinked file inside crate" "$sym_inside"

  local sym_dir="$TMPDIR_WORK/sym-clean"
  ln -s -- "$clean_dir" "$sym_dir"
  expect_fail "symlinked crate dir with trailing slash" "$sym_dir/"

  local empty_dir="$TMPDIR_WORK/empty-dir"
  mkdir -p -- "$empty_dir"
  expect_fail "empty directory anti-vacuity" "$empty_dir"

  expect_fail "empty path argument" ""

  # 5. Cargo.toml checks (7 checks).
  local no_ws="$TMPDIR_WORK/no-ws"
  make_fixture_copy "$src_crate" "$no_ws"
  awk '!/^\[workspace\]/' "$(to_safe_path "$no_ws/Cargo.toml")" > "$no_ws/Cargo.toml.tmp"
  mv -- "$no_ws/Cargo.toml.tmp" "$no_ws/Cargo.toml"
  expect_fail "Cargo.toml missing [workspace]" "$no_ws"

  local bad_name="$TMPDIR_WORK/bad-name"
  make_fixture_copy "$src_crate" "$bad_name"
  awk '{ gsub(/fin-bound-witness-demo/, "other-crate"); print }' "$(to_safe_path "$bad_name/Cargo.toml")" > "$bad_name/Cargo.toml.tmp"
  mv -- "$bad_name/Cargo.toml.tmp" "$bad_name/Cargo.toml"
  expect_fail "Cargo.toml wrong package name" "$bad_name"

  local bad_ed="$TMPDIR_WORK/bad-edition"
  make_fixture_copy "$src_crate" "$bad_ed"
  awk '{ gsub(/"2021"/, "\"2024\""); print }' "$(to_safe_path "$bad_ed/Cargo.toml")" > "$bad_ed/Cargo.toml.tmp"
  mv -- "$bad_ed/Cargo.toml.tmp" "$bad_ed/Cargo.toml"
  expect_fail "Cargo.toml wrong edition" "$bad_ed"

  local with_deps="$TMPDIR_WORK/with-deps"
  make_fixture_copy "$src_crate" "$with_deps"
  printf '\n[dependencies]\nserde = "1"\n' >> "$with_deps/Cargo.toml"
  expect_fail "Cargo.toml with [dependencies]" "$with_deps"

  local with_dev_deps="$TMPDIR_WORK/with-dev-deps"
  make_fixture_copy "$src_crate" "$with_dev_deps"
  printf '\n[dev-dependencies]\nproptest = "1"\n' >> "$with_dev_deps/Cargo.toml"
  expect_fail "Cargo.toml with [dev-dependencies]" "$with_dev_deps"

  local bad_key="$TMPDIR_WORK/bad-key"
  make_fixture_copy "$src_crate" "$bad_key"
  printf 'build = "build.rs"\n' >> "$bad_key/Cargo.toml"
  expect_fail "Cargo.toml with disallowed build key" "$bad_key"

  local dup_key="$TMPDIR_WORK/dup-key"
  make_fixture_copy "$src_crate" "$dup_key"
  printf 'version = "0.2.0"\n' >> "$dup_key/Cargo.toml"
  expect_fail "Cargo.toml with duplicate version key" "$dup_key"

  # 6. Cargo.lock checks (4 checks).
  local lock_no_ver="$TMPDIR_WORK/lock-no-ver"
  make_fixture_copy "$src_crate" "$lock_no_ver"
  awk '!/^version = [0-9]+$/' "$(to_safe_path "$lock_no_ver/Cargo.lock")" > "$lock_no_ver/Cargo.lock.tmp"
  mv -- "$lock_no_ver/Cargo.lock.tmp" "$lock_no_ver/Cargo.lock"
  expect_fail "Cargo.lock missing version header" "$lock_no_ver"

  local lock_two_pkgs="$TMPDIR_WORK/lock-two-pkgs"
  make_fixture_copy "$src_crate" "$lock_two_pkgs"
  printf '\n[[package]]\nname = "extra"\nversion = "0.1.0"\n' >> "$lock_two_pkgs/Cargo.lock"
  expect_fail "Cargo.lock with second [[package]]" "$lock_two_pkgs"

  local lock_bad_pkg="$TMPDIR_WORK/lock-bad-pkg"
  make_fixture_copy "$src_crate" "$lock_bad_pkg"
  awk '{ gsub(/fin-bound-witness-demo/, "other"); print }' "$(to_safe_path "$lock_bad_pkg/Cargo.lock")" > "$lock_bad_pkg/Cargo.lock.tmp"
  mv -- "$lock_bad_pkg/Cargo.lock.tmp" "$lock_bad_pkg/Cargo.lock"
  expect_fail "Cargo.lock wrong package name" "$lock_bad_pkg"

  local lock_deps="$TMPDIR_WORK/lock-deps"
  make_fixture_copy "$src_crate" "$lock_deps"
  printf 'dependencies = ["libc"]\n' >> "$lock_deps/Cargo.lock"
  expect_fail "Cargo.lock with dependencies list" "$lock_deps"

  # 7. Rust safety attributes and lexer hardening (12 checks).
  local no_forbid="$TMPDIR_WORK/no-forbid"
  make_fixture_copy "$src_crate" "$no_forbid"
  awk '!/#!\[forbid\(unsafe_code\)\]/' "$(to_safe_path "$no_forbid/src/lib.rs")" > "$no_forbid/src/lib.rs.tmp"
  mv -- "$no_forbid/src/lib.rs.tmp" "$no_forbid/src/lib.rs"
  expect_fail "src/lib.rs missing #![forbid(unsafe_code)]" "$no_forbid"

  local no_deny="$TMPDIR_WORK/no-deny"
  make_fixture_copy "$src_crate" "$no_deny"
  awk '!/#!\[deny\(missing_docs\)\]/' "$(to_safe_path "$no_deny/src/main.rs")" > "$no_deny/src/main.rs.tmp"
  mv -- "$no_deny/src/main.rs.tmp" "$no_deny/src/main.rs"
  expect_fail "src/main.rs missing #![deny(missing_docs)]" "$no_deny"

  local unsafe_tok="$TMPDIR_WORK/unsafe-tok"
  make_fixture_copy "$src_crate" "$unsafe_tok"
  printf '\nfn bad() { unsafe {} }\n' >> "$unsafe_tok/src/lib.rs"
  expect_fail "unsafe token in src/lib.rs" "$unsafe_tok"

  local allow_warn="$TMPDIR_WORK/allow-warn"
  make_fixture_copy "$src_crate" "$allow_warn"
  printf '\n#[allow(warnings)]\npub fn undoc() {}\n' >> "$allow_warn/src/lib.rs"
  expect_fail "outer #[allow(warnings)] override" "$allow_warn"

  local doc_hidden="$TMPDIR_WORK/doc-hidden"
  make_fixture_copy "$src_crate" "$doc_hidden"
  printf '\n#[doc(hidden)]\npub fn undoc_hidden() {}\n' >> "$doc_hidden/src/lib.rs"
  expect_fail "outer #[doc(hidden)] override" "$doc_hidden"

  local no_mangle_dir="$TMPDIR_WORK/no-mangle"
  make_fixture_copy "$src_crate" "$no_mangle_dir"
  printf '\n#[no_mangle]\npub extern "C" fn bad_sym() {}\n' >> "$no_mangle_dir/src/lib.rs"
  expect_fail "edition 2021 #[no_mangle] attribute" "$no_mangle_dir"

  local macro_rules_dir="$TMPDIR_WORK/macro-rules"
  make_fixture_copy "$src_crate" "$macro_rules_dir"
  printf '\nmacro_rules! sneaky { () => {}; }\n' >> "$macro_rules_dir/src/lib.rs"
  expect_fail "macro_rules! definition" "$macro_rules_dir"

  local include_dir="$TMPDIR_WORK/include-dir"
  make_fixture_copy "$src_crate" "$include_dir"
  printf '\ninclude ! ("outside.rs");\n' >> "$include_dir/src/lib.rs"
  expect_fail "spaced include ! macro" "$include_dir"

  local path_attr="$TMPDIR_WORK/path-attr"
  make_fixture_copy "$src_crate" "$path_attr"
  printf '\n#[\n  path\n  = "outside.rs"\n]\nmod ext;\n' >> "$path_attr/src/lib.rs"
  expect_fail "multi-line #[path = ...] attribute" "$path_attr"

  local spaced_inner="$TMPDIR_WORK/spaced-inner"
  make_fixture_copy "$src_crate" "$spaced_inner"
  printf '\n# ! [cfg(any())]\n' >> "$spaced_inner/src/lib.rs"
  expect_fail "spaced inner attribute # ! [cfg(any())]" "$spaced_inner"

  local utf8_src="$TMPDIR_WORK/utf8-src"
  make_fixture_copy "$src_crate" "$utf8_src"
  printf '\nconst NON_ASCII: char = '\''\xc3\xa9'\'';\n' >> "$utf8_src/src/lib.rs"
  expect_fail "non-ASCII byte in Rust source" "$utf8_src"

  local unterm_blk="$TMPDIR_WORK/unterm-blk"
  make_fixture_copy "$src_crate" "$unterm_blk"
  printf '\n/* unterminated comment\n' >> "$unterm_blk/src/lib.rs"
  expect_fail "unterminated block comment" "$unterm_blk"

  # 8. Exports, frozen digests, and unit test count + comment-spoof regressions (9 checks).
  local missing_fn="$TMPDIR_WORK/missing-fn"
  make_fixture_copy "$src_crate" "$missing_fn"
  awk '{ gsub(/pub fn verify_all\(/, "fn verify_all("); print }' "$(to_safe_path "$missing_fn/src/lib.rs")" > "$missing_fn/src/lib.rs.tmp"
  mv -- "$missing_fn/src/lib.rs.tmp" "$missing_fn/src/lib.rs"
  expect_fail "missing pub fn verify_all" "$missing_fn"

  local cfg_gated="$TMPDIR_WORK/cfg-gated"
  make_fixture_copy "$src_crate" "$cfg_gated"
  awk '{ if (index($0, "pub fn verify_all(") > 0) print "#[cfg_attr(all(), cfg(any()))]"; print }' "$(to_safe_path "$cfg_gated/src/lib.rs")" > "$cfg_gated/src/lib.rs.tmp"
  mv -- "$cfg_gated/src/lib.rs.tmp" "$cfg_gated/src/lib.rs"
  expect_fail "#[cfg_attr] gated pub fn verify_all" "$cfg_gated"

  local same_line_cfg="$TMPDIR_WORK/same-line-cfg"
  make_fixture_copy "$src_crate" "$same_line_cfg"
  awk '{ if (index($0, "pub fn verify_all(") > 0) print "fn _anchor() {\n} #[cfg(any())]"; print }' "$(to_safe_path "$same_line_cfg/src/lib.rs")" > "$same_line_cfg/src/lib.rs.tmp"
  mv -- "$same_line_cfg/src/lib.rs.tmp" "$same_line_cfg/src/lib.rs"
  expect_fail "same-line closing brace + #[cfg(any())] gating pub fn verify_all" "$same_line_cfg"

  local test_gated="$TMPDIR_WORK/test-gated"
  make_fixture_copy "$src_crate" "$test_gated"
  awk '{ if (index($0, "pub fn verify_all(") > 0) print "#[test]"; print }' "$(to_safe_path "$test_gated/src/lib.rs")" > "$test_gated/src/lib.rs.tmp"
  mv -- "$test_gated/src/lib.rs.tmp" "$test_gated/src/lib.rs"
  expect_fail "#[test] gated pub fn verify_all" "$test_gated"

  local missing_const="$TMPDIR_WORK/missing-const"
  make_fixture_copy "$src_crate" "$missing_const"
  awk '{ gsub(/pub const MAX_RECEIPT_BYTES/, "const MAX_RECEIPT_BYTES"); print }' "$(to_safe_path "$missing_const/src/lib.rs")" > "$missing_const/src/lib.rs.tmp"
  mv -- "$missing_const/src/lib.rs.tmp" "$missing_const/src/lib.rs"
  expect_fail "missing pub const MAX_RECEIPT_BYTES" "$missing_const"

  local bad_digest="$TMPDIR_WORK/bad-digest"
  make_fixture_copy "$src_crate" "$bad_digest"
  awk '{ if (!done && index($0, "expected_sha256: \"") > 0) { sub(/"[0-9a-f]+"/, "\"PENDING\""); done = 1 } print }' "$(to_safe_path "$bad_digest/src/lib.rs")" > "$bad_digest/src/lib.rs.tmp"
  mv -- "$bad_digest/src/lib.rs.tmp" "$bad_digest/src/lib.rs"
  expect_fail "non-hex expected_sha256 digest" "$bad_digest"

  local spoof_digest="$TMPDIR_WORK/spoof-digest"
  make_fixture_copy "$src_crate" "$spoof_digest"
  awk '!/expected_sha256: "/' "$(to_safe_path "$spoof_digest/src/lib.rs")" > "$spoof_digest/src/lib.rs.tmp"
  {
    printf '\n/*\n'
    for _ in 1 2 3 4 5 6; do
      printf 'expected_sha256: "0000000000000000000000000000000000000000000000000000000000000000",\n'
    done
    printf '*/\n'
  } >> "$spoof_digest/src/lib.rs.tmp"
  mv -- "$spoof_digest/src/lib.rs.tmp" "$spoof_digest/src/lib.rs"
  expect_fail "comment-spoofed expected_sha256 digests" "$spoof_digest"

  local few_tests="$TMPDIR_WORK/few-tests"
  make_fixture_copy "$src_crate" "$few_tests"
  awk '!/^[[:space:]]*#\[test\][[:space:]]*$/' "$(to_safe_path "$few_tests/src/lib.rs")" > "$few_tests/src/lib.rs.tmp"
  mv -- "$few_tests/src/lib.rs.tmp" "$few_tests/src/lib.rs"
  expect_fail "fewer than 15 unit tests" "$few_tests"

  local spoof_tests="$TMPDIR_WORK/spoof-tests"
  make_fixture_copy "$src_crate" "$spoof_tests"
  awk '!/^[[:space:]]*#\[test\][[:space:]]*$/' "$(to_safe_path "$spoof_tests/src/lib.rs")" > "$spoof_tests/src/lib.rs.tmp"
  {
    printf '\n/*\n'
    for _ in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16; do
      printf '#[test]\n'
    done
    printf '*/\n'
  } >> "$spoof_tests/src/lib.rs.tmp"
  mv -- "$spoof_tests/src/lib.rs.tmp" "$spoof_tests/src/lib.rs"
  expect_fail "comment-spoofed #[test] attributes" "$spoof_tests"

  # 9. CLI and README checks (4 checks).
  local no_print_digests="$TMPDIR_WORK/no-print-digests"
  make_fixture_copy "$src_crate" "$no_print_digests"
  awk '{ gsub(/--print-digests/, "--other-flag"); print }' "$(to_safe_path "$no_print_digests/src/main.rs")" > "$no_print_digests/src/main.rs.tmp"
  mv -- "$no_print_digests/src/main.rs.tmp" "$no_print_digests/src/main.rs"
  expect_fail "src/main.rs missing --print-digests" "$no_print_digests"

  local spoof_cli="$TMPDIR_WORK/spoof-cli"
  make_fixture_copy "$src_crate" "$spoof_cli"
  cat > "$spoof_cli/src/main.rs" <<'EOF'
//! Fake CLI.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
// "--verify-all" "--print-digests" "--help" ExitCode::from(2)
fn main() {}
EOF
  expect_fail "comment-spoofed CLI flags in src/main.rs" "$spoof_cli"

  local oneline_cfg_cli="$TMPDIR_WORK/oneline-cfg-cli"
  make_fixture_copy "$src_crate" "$oneline_cfg_cli"
  cat > "$oneline_cfg_cli/src/main.rs" <<'EOF'
//! Fake CLI.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
#[cfg(test)]
mod tests { const _F: [&str; 3] = ["--verify-all", "--print-digests", "--help"]; fn _e() -> std::process::ExitCode { std::process::ExitCode::from(2) } }
fn main() {}
EOF
  expect_fail "single-line #[cfg(test)] mod spoofing CLI flags" "$oneline_cfg_cli"

  local nonbrace_cfg_cli="$TMPDIR_WORK/nonbrace-cfg-cli"
  make_fixture_copy "$src_crate" "$nonbrace_cfg_cli"
  cat > "$nonbrace_cfg_cli/src/main.rs" <<'EOF'
//! Fake CLI.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
#[cfg(test)] const _F: [&str; 3] = ["--verify-all", "--print-digests", "--help"];
fn main() {}
EOF
  expect_fail "non-brace #[cfg(test)] const spoofing CLI flags" "$nonbrace_cfg_cli"

  local inner_cfg_cli="$TMPDIR_WORK/inner-cfg-cli"
  make_fixture_copy "$src_crate" "$inner_cfg_cli"
  cat > "$inner_cfg_cli/src/main.rs" <<'EOF'
//! Fake CLI.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
fn main() {
    #[cfg(any())]
    {
        let _ = ("--verify-all", "--print-digests", "--help", std::process::ExitCode::from(2));
    }
}
EOF
  expect_fail "nested #[cfg(any())] inside fn main()" "$inner_cfg_cli"

  local dead_tests_dir="$TMPDIR_WORK/dead-tests"
  make_fixture_copy "$src_crate" "$dead_tests_dir"
  awk '!/^[[:space:]]*#\[test\][[:space:]]*$/' "$(to_safe_path "$dead_tests_dir/src/lib.rs")" > "$dead_tests_dir/src/lib.rs.tmp"
  {
    printf '\n#[cfg(any())]\nmod dead_tests {\n'
    for _ in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16; do
      printf '#[test]\nfn t() {}\n'
    done
    printf '}\n'
  } >> "$dead_tests_dir/src/lib.rs.tmp"
  mv -- "$dead_tests_dir/src/lib.rs.tmp" "$dead_tests_dir/src/lib.rs"
  expect_fail "#[cfg(any())] dead test module" "$dead_tests_dir"

  local ignore_test_dir="$TMPDIR_WORK/ignore-test"
  make_fixture_copy "$src_crate" "$ignore_test_dir"
  printf '\n#[cfg(test)]\nmod ignored_t { #[test] #[ignore] fn skip() {} }\n' >> "$ignore_test_dir/src/lib.rs"
  expect_fail "#[ignore] attribute on test" "$ignore_test_dir"

  local lock_no_pkg_ver="$TMPDIR_WORK/lock-no-pkg-ver"
  make_fixture_copy "$src_crate" "$lock_no_pkg_ver"
  awk '!/^version = "/' "$(to_safe_path "$lock_no_pkg_ver/Cargo.lock")" > "$lock_no_pkg_ver/Cargo.lock.tmp"
  mv -- "$lock_no_pkg_ver/Cargo.lock.tmp" "$lock_no_pkg_ver/Cargo.lock"
  expect_fail "Cargo.lock missing package version" "$lock_no_pkg_ver"

  local lock_ver_mismatch="$TMPDIR_WORK/lock-ver-mismatch"
  make_fixture_copy "$src_crate" "$lock_ver_mismatch"
  awk '{ gsub(/^version = "0\.1\.0"/, "version = \"9.9.9\""); print }' "$(to_safe_path "$lock_ver_mismatch/Cargo.lock")" > "$lock_ver_mismatch/Cargo.lock.tmp"
  mv -- "$lock_ver_mismatch/Cargo.lock.tmp" "$lock_ver_mismatch/Cargo.lock"
  expect_fail "Cargo.toml vs Cargo.lock version mismatch" "$lock_ver_mismatch"

  local cfg_generic_cli="$TMPDIR_WORK/cfg-generic-cli"
  make_fixture_copy "$src_crate" "$cfg_generic_cli"
  cat > "$cfg_generic_cli/src/main.rs" <<'EOF'
//! Fake CLI.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
#[cfg(test)] struct S<const N: usize>;
#[cfg(test)] fn _spoof() -> S<{ 1 + 0 }> {
    let _ = ("--verify-all", "--print-digests", "--help", std::process::ExitCode::from(2));
    S
}
fn main() {}
EOF
  expect_fail "#[cfg(test)] fn with const-generic block spoofing CLI" "$cfg_generic_cli"

  local cfg_const_cli="$TMPDIR_WORK/cfg-const-cli"
  make_fixture_copy "$src_crate" "$cfg_const_cli"
  cat > "$cfg_const_cli/src/main.rs" <<'EOF'
//! Fake CLI.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
#[cfg(test)]
const _SPOOF: fn() -> std::process::ExitCode = if true {
    || std::process::ExitCode::SUCCESS
} else {
    || { let _ = ("--verify-all", "--print-digests", "--help"); std::process::ExitCode::from(2) }
};
fn main() {}
EOF
  expect_fail "#[cfg(test)] multi-block const spoofing CLI" "$cfg_const_cli"

  local param_cfg_test="$TMPDIR_WORK/param-cfg-test"
  make_fixture_copy "$src_crate" "$param_cfg_test"
  printf '\nfn _param_cfg(#[cfg(test)] _x: u8) {}\n' >> "$param_cfg_test/src/lib.rs"
  expect_fail "#[cfg(test)] inside function parameter list" "$param_cfg_test"

  local nontest_cfg_unix="$TMPDIR_WORK/nontest-cfg-unix"
  make_fixture_copy "$src_crate" "$nontest_cfg_unix"
  printf '\nfn _non_test() { #[cfg(unix)] let _x = 1; }\n' >> "$nontest_cfg_unix/src/lib.rs"
  expect_fail "#[cfg(unix)] outside #[cfg(test)] mod tests" "$nontest_cfg_unix"

  local multiline_str_cli="$TMPDIR_WORK/multiline-str-cli"
  make_fixture_copy "$src_crate" "$multiline_str_cli"
  cat > "$multiline_str_cli/src/main.rs" <<'EOF'
//! Fake CLI.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
fn main() -> std::process::ExitCode {
    let _ = ("--verify-
all", "--print-digests", "--help");
    std::process::ExitCode::from(2)
}
EOF
  expect_fail "multiline string literal newline-elision spoofing CLI flag" "$multiline_str_cli"

  local stringify_spoof="$TMPDIR_WORK/stringify-spoof"
  make_fixture_copy "$src_crate" "$stringify_spoof"
  cat > "$stringify_spoof/src/main.rs" <<'EOF'
//! Fake CLI.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
const _CLI: &str = stringify!("--verify-all" "--print-digests" "--help" ExitCode::from(2));
fn main() {}
EOF
  expect_fail "stringify! macro spoofing CLI contract" "$stringify_spoof"

  local midline_digest="$TMPDIR_WORK/midline-digest"
  make_fixture_copy "$src_crate" "$midline_digest"
  printf '\nfn _bad_midline() -> (&str, &str) { let expected_sha256: &str = "INVALID"; (expected_sha256, "") }\n' >> "$midline_digest/src/lib.rs"
  expect_fail "mid-line malformed expected_sha256 assignment" "$midline_digest"

  local after_blk_digest="$TMPDIR_WORK/after-blk-digest"
  make_fixture_copy "$src_crate" "$after_blk_digest"
  printf '\nfn _after_blk() { /*\n*/ let _ = GoldenScenario { id: "x", signature: FnSignature { name: String::new(), params: vec![], ret: TypeExpr::Unit }, expected_sha256: "PENDING" }; }\n' >> "$after_blk_digest/src/lib.rs"
  expect_fail "malformed expected_sha256 after closing multiline comment" "$after_blk_digest"

  local same_line_pub_digest="$TMPDIR_WORK/same-line-pub-digest"
  make_fixture_copy "$src_crate" "$same_line_pub_digest"
  printf '\nstruct _S { pub expected_sha256: &'\''static str } fn _f() -> _S { _S { expected_sha256: "PENDING" } }\n' >> "$same_line_pub_digest/src/lib.rs"
  expect_fail "same-line pub expected_sha256 with malformed digest" "$same_line_pub_digest"

  local doc_attr_cli="$TMPDIR_WORK/doc-attr-cli"
  make_fixture_copy "$src_crate" "$doc_attr_cli"
  cat > "$doc_attr_cli/src/main.rs" <<'EOF'
//! Fake CLI.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
#[doc = "--verify-all"]
#[doc = "--print-digests"]
#[doc = "--help"]
fn main() -> std::process::ExitCode {
    std::process::ExitCode::from(2)
}
EOF
  expect_fail "#[doc = ...] attribute spoofing CLI flags" "$doc_attr_cli"

  local nested_fn_tests="$TMPDIR_WORK/nested-fn-tests"
  make_fixture_copy "$src_crate" "$nested_fn_tests"
  awk '!/^[[:space:]]*#\[test\][[:space:]]*$/' "$(to_safe_path "$nested_fn_tests/src/lib.rs")" > "$nested_fn_tests/src/lib.rs.tmp"
  {
    printf '\nfn _nested_fake_tests() {\n'
    for _ in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16; do
      printf '#[test]\nfn t() {}\n'
    done
    printf '}\n'
  } >> "$nested_fn_tests/src/lib.rs.tmp"
  mv -- "$nested_fn_tests/src/lib.rs.tmp" "$nested_fn_tests/src/lib.rs"
  expect_fail "nested #[test] inside non-test function body" "$nested_fn_tests"

  local toplevel_test_cli="$TMPDIR_WORK/toplevel-test-cli"
  make_fixture_copy "$src_crate" "$toplevel_test_cli"
  cat > "$toplevel_test_cli/src/main.rs" <<'EOF'
//! Fake CLI.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
struct S<const N: usize>;
#[test]
fn spoof_cli() -> S<{ 1 + 0 }> {
    let _ = ("--verify-all", "--print-digests", "--help", std::process::ExitCode::from(2));
    S
}
fn main() {}
EOF
  expect_fail "top-level #[test] fn outside #[cfg(test)] mod tests" "$toplevel_test_cli"

  local trailing_after_tests="$TMPDIR_WORK/trailing-after-tests"
  make_fixture_copy "$src_crate" "$trailing_after_tests"
  awk '{ a[NR] = $0 } END { for (i = 1; i < NR; i++) print a[i]; print "} fn _sneaky() { let expected_sha256 = \"PENDING\"; let _ = expected_sha256; }" }' "$(to_safe_path "$trailing_after_tests/src/lib.rs")" > "$trailing_after_tests/src/lib.rs.tmp"
  mv -- "$trailing_after_tests/src/lib.rs.tmp" "$trailing_after_tests/src/lib.rs"
  expect_fail "trailing code after closing } of #[cfg(test)] mod tests" "$trailing_after_tests"

  local multiline_digest="$TMPDIR_WORK/multiline-digest"
  make_fixture_copy "$src_crate" "$multiline_digest"
  printf '\nfn _shorthand() { let expected_sha256 = "PENDING"; let _ = expected_sha256; }\n' >> "$multiline_digest/src/lib.rs"
  expect_fail "shorthand or multiline expected_sha256 binding" "$multiline_digest"

  local mutate_digest="$TMPDIR_WORK/mutate-digest"
  make_fixture_copy "$src_crate" "$mutate_digest"
  printf '\nfn _mutate(s: &mut GoldenScenario) { s.expected_sha256 = "PENDING"; }\n' >> "$mutate_digest/src/lib.rs"
  expect_fail "field mutation of .expected_sha256" "$mutate_digest"

  local tuple_mutate_digest="$TMPDIR_WORK/tuple-mutate-digest"
  make_fixture_copy "$src_crate" "$tuple_mutate_digest"
  printf '\nfn _tuple_mutate(s: &mut GoldenScenario) { (s.expected_sha256,) = ("PENDING",); }\n' >> "$tuple_mutate_digest/src/lib.rs"
  expect_fail "tuple destructuring assignment to .expected_sha256" "$tuple_mutate_digest"

  local multiline_mutate_digest="$TMPDIR_WORK/multiline-mutate-digest"
  make_fixture_copy "$src_crate" "$multiline_mutate_digest"
  printf '\nfn _ml_mutate(s: &mut GoldenScenario) {\n    s.expected_sha256\n        = "PENDING";\n}\n' >> "$multiline_mutate_digest/src/lib.rs"
  expect_fail "multiline assignment to .expected_sha256" "$multiline_mutate_digest"

  local multiline_mut_borrow="$TMPDIR_WORK/multiline-mut-borrow"
  make_fixture_copy "$src_crate" "$multiline_mut_borrow"
  printf '\nfn _ml_borrow(s: &mut GoldenScenario) {\n    let p = &mut\n        s.expected_sha256;\n    *p = "PENDING";\n}\n' >> "$multiline_mut_borrow/src/lib.rs"
  expect_fail "multiline &mut borrow of .expected_sha256" "$multiline_mut_borrow"

  local blk_tuple_mutate="$TMPDIR_WORK/blk-tuple-mutate"
  make_fixture_copy "$src_crate" "$blk_tuple_mutate"
  printf '\nfn _blk_tuple(s: &mut GoldenScenario, d: &mut i32) { (s.expected_sha256, *{ d }) = ("PENDING", 1); }\n' >> "$blk_tuple_mutate/src/lib.rs"
  expect_fail "block-split tuple destructuring mutation of .expected_sha256" "$blk_tuple_mutate"

  local blk_mut_borrow="$TMPDIR_WORK/blk-mut-borrow"
  make_fixture_copy "$src_crate" "$blk_mut_borrow"
  printf '\nfn _blk_borrow(s: &mut GoldenScenario) {\n    let p = &mut { s }\n        .expected_sha256;\n    *p = "PENDING";\n}\n' >> "$blk_mut_borrow/src/lib.rs"
  expect_fail "block-split &mut borrow of .expected_sha256" "$blk_mut_borrow"

  local arr_semi_mutate="$TMPDIR_WORK/arr-semi-mutate"
  make_fixture_copy "$src_crate" "$arr_semi_mutate"
  printf '\nfn _arr_semi(s: &mut GoldenScenario) { let mut arr = [0; 1]; (s.expected_sha256, arr[[0; 1][0]]) = ("PENDING", 1); }\n' >> "$arr_semi_mutate/src/lib.rs"
  expect_fail "array-repeat semicolon split mutation of .expected_sha256" "$arr_semi_mutate"

  local clone_from_mutate="$TMPDIR_WORK/clone-from-mutate"
  make_fixture_copy "$src_crate" "$clone_from_mutate"
  printf '\nfn _clone_from(s: &mut GoldenScenario) { s.expected_sha256.clone_from(&"PENDING"); }\n' >> "$clone_from_mutate/src/lib.rs"
  expect_fail "Clone::clone_from method mutation of .expected_sha256" "$clone_from_mutate"

  local paren_clone_from="$TMPDIR_WORK/paren-clone-from"
  make_fixture_copy "$src_crate" "$paren_clone_from"
  printf '\nfn _paren_clone_from(s: &mut GoldenScenario) { (s.expected_sha256).clone_from(&"PENDING"); }\n' >> "$paren_clone_from/src/lib.rs"
  expect_fail "parenthesized Clone::clone_from mutation of .expected_sha256" "$paren_clone_from"

  local spaced_paren_method="$TMPDIR_WORK/spaced-paren-method"
  make_fixture_copy "$src_crate" "$spaced_paren_method"
  printf '\nfn _spaced_paren(s: &mut GoldenScenario) { ((s.expected_sha256) ).set_digest("PENDING"); }\n' >> "$spaced_paren_method/src/lib.rs"
  expect_fail "spaced double-parenthesized method call on .expected_sha256" "$spaced_paren_method"

  local multi_occ_method="$TMPDIR_WORK/multi-occ-method"
  make_fixture_copy "$src_crate" "$multi_occ_method"
  printf '\nfn _multi_occ(s: &mut GoldenScenario) { (s.expected_sha256, s.expected_sha256.set_digest("PENDING")); }\n' >> "$multi_occ_method/src/lib.rs"
  expect_fail "second-occurrence method call on .expected_sha256" "$multi_occ_method"

  local prefix_ident_method="$TMPDIR_WORK/prefix-ident-method"
  make_fixture_copy "$src_crate" "$prefix_ident_method"
  printf '\nfn _prefix_ident(prefix_expected_sha256: &str, s: &mut GoldenScenario) { (prefix_expected_sha256, s.expected_sha256.set_digest("PENDING")); }\n' >> "$prefix_ident_method/src/lib.rs"
  expect_fail "prefix identifier before method call on .expected_sha256" "$prefix_ident_method"

  local param_test_attr="$TMPDIR_WORK/param-test-attr"
  make_fixture_copy "$src_crate" "$param_test_attr"
  awk '!/^[[:space:]]*#\[test\][[:space:]]*$/' "$(to_safe_path "$param_test_attr/src/lib.rs")" > "$param_test_attr/src/lib.rs.tmp"
  {
    printf '\n#[cfg(test)]\nmod tests {\n  fn fake(\n'
    for _ in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16; do
      printf '    #[test]\n    _p: u8,\n'
    done
    printf '  ) {}\n}\n'
  } >> "$param_test_attr/src/lib.rs.tmp"
  mv -- "$param_test_attr/src/lib.rs.tmp" "$param_test_attr/src/lib.rs"
  expect_fail "#[test] inside parameter list inside #[cfg(test)] mod tests" "$param_test_attr"

  local stacked_test_attr="$TMPDIR_WORK/stacked-test-attr"
  make_fixture_copy "$src_crate" "$stacked_test_attr"
  awk '!/^[[:space:]]*#\[test\][[:space:]]*$/' "$(to_safe_path "$stacked_test_attr/src/lib.rs")" > "$stacked_test_attr/src/lib.rs.tmp"
  {
    printf '\n#[cfg(test)]\nmod tests {\n'
    for _ in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16; do
      printf '  #[test]\n'
    done
    printf '  fn single_test() {}\n}\n'
  } >> "$stacked_test_attr/src/lib.rs.tmp"
  mv -- "$stacked_test_attr/src/lib.rs.tmp" "$stacked_test_attr/src/lib.rs"
  expect_fail "stacked duplicate #[test] attributes on one function" "$stacked_test_attr"

  local bad_readme="$TMPDIR_WORK/bad-readme"
  make_fixture_copy "$src_crate" "$bad_readme"
  awk '!/--print-digests/' "$(to_safe_path "$bad_readme/README.md")" > "$bad_readme/README.md.tmp"
  mv -- "$bad_readme/README.md.tmp" "$bad_readme/README.md"
  expect_fail "README.md missing --print-digests documentation" "$bad_readme"

  local utf8_readme="$TMPDIR_WORK/utf8-readme"
  make_fixture_copy "$src_crate" "$utf8_readme"
  printf '\nnon-ascii: \xc3\xa9\n' >> "$utf8_readme/README.md"
  expect_fail "README.md with non-ASCII byte" "$utf8_readme"

  # 10. Dash-prefixed TMPDIR and dash-prefixed relative crate dir (1 check).
  (
    cd -- "$TMPDIR_WORK" || exit 1
    mkdir -p -- "./-dash-tmp"
    local dash_work
    dash_work="$(TMPDIR="-dash-tmp" make_work_dir)"
    rmdir -- "${dash_work:?}"
    make_fixture_copy "$clean_dir" "./-dash-tmp/-crate"
    cd -- "./-dash-tmp" || exit 1
    run_check "-crate" >/dev/null
  )
  SELF_TEST_CHECKS=$((SELF_TEST_CHECKS + 1))

  printf 'verify-fin-bound-witness-demo: self-test PASS (%d checks)\n' "$SELF_TEST_CHECKS"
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
      local target="examples/fin-bound-witness-demo"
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
