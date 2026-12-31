#!/usr/bin/env bash
# Zero-Python structural verifier for examples/neuro-symbolic-oracle (Refs #773, #164, #769).
#
# Usage:
#   scripts/verify-neuro-symbolic-oracle.sh --self-test
#   scripts/verify-neuro-symbolic-oracle.sh --check [DIR]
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
  if [ -z "$p" ]; then
    printf 'verify-neuro-symbolic-oracle: empty path not allowed\n' >&2
    return 1
  fi
  if [[ "$p" == *$'\n'* ]]; then
    printf 'verify-neuro-symbolic-oracle: newline in path not allowed\n' >&2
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
    printf 'verify-neuro-symbolic-oracle: invalid TMPDIR\n' >&2
    return 1
  fi
  base="$(to_safe_path "$base")"
  mktemp -d -- "${base}/verify-ns-oracle.XXXXXX"
}

require_regular_nonempty_file() {
  local path="$1"
  if [ -L "$path" ]; then
    printf 'verify-neuro-symbolic-oracle: symlink not allowed: %q\n' "$path" >&2
    return 1
  fi
  if [ ! -f "$path" ]; then
    printf 'verify-neuro-symbolic-oracle: missing required file: %q\n' "$path" >&2
    return 1
  fi
  if [ ! -s "$path" ]; then
    printf 'verify-neuro-symbolic-oracle: empty required file (anti-vacuity): %q\n' "$path" >&2
    return 1
  fi
}

check_exact_file_tree() {
  local dir="$1"
  local safe_dir
  safe_dir="$(to_safe_path "$dir")" || return 1

  if [ -L "$safe_dir" ]; then
    printf 'verify-neuro-symbolic-oracle: directory symlink not allowed: %q\n' "$dir" >&2
    return 1
  fi
  if [ ! -d "$safe_dir" ]; then
    printf 'verify-neuro-symbolic-oracle: target directory not found: %q\n' "$dir" >&2
    return 1
  fi

  if [ -L "$safe_dir/target" ]; then
    printf 'verify-neuro-symbolic-oracle: symlinked target/ not allowed: %q\n' "$safe_dir/target" >&2
    return 1
  fi
  if [ -e "$safe_dir/target" ] && [ ! -d "$safe_dir/target" ]; then
    printf 'verify-neuro-symbolic-oracle: non-directory target entry not allowed: %q\n' "$safe_dir/target" >&2
    return 1
  fi

  local found_links
  found_links="$(cd -- "$safe_dir" && find . -path ./target -prune -o -type l -print)"
  if [ -n "$found_links" ]; then
    printf 'verify-neuro-symbolic-oracle: symlinks not allowed inside crate: %s\n' "$found_links" >&2
    return 1
  fi

  local all_entries expected_all
  all_entries="$(cd -- "$safe_dir" && find . -mindepth 1 \( -path ./target -prune \) -o -print | LC_ALL=C sort)"
  expected_all="$(printf './Cargo.lock\n./Cargo.toml\n./README.md\n./src\n./src/lib.rs\n./src/main.rs')"
  if [ "$all_entries" != "$expected_all" ]; then
    printf 'verify-neuro-symbolic-oracle: unexpected entry in crate tree (only src/ and the 5 expected files allowed)\n' >&2
    return 1
  fi

  local dirs expected_dirs
  dirs="$(cd -- "$safe_dir" && find . -mindepth 1 \( -path ./target -prune \) -o -type d -print | LC_ALL=C sort)"
  expected_dirs="./src"
  if [ "$dirs" != "$expected_dirs" ]; then
    printf 'verify-neuro-symbolic-oracle: unexpected subdirectories (only src/ allowed)\n' >&2
    return 1
  fi

  local files expected_files
  files="$(cd -- "$safe_dir" && find . \( -path ./target -prune \) -o -type f -print | LC_ALL=C sort)"
  expected_files="$(printf './Cargo.lock\n./Cargo.toml\n./README.md\n./src/lib.rs\n./src/main.rs')"
  if [ "$files" != "$expected_files" ]; then
    printf 'verify-neuro-symbolic-oracle: unexpected file tree (only Cargo.lock, Cargo.toml, README.md, src/lib.rs, src/main.rs allowed)\n' >&2
    return 1
  fi
}

check_cargo_toml() {
  local path="$1"
  local safe_path
  safe_path="$(to_safe_path "$path")" || return 1

  FNAME="$path" awk '
  function fail(msg) {
    printf("verify-neuro-symbolic-oracle: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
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
    if (line ~ /^[[:space:]]*name[[:space:]]*=[[:space:]]*"neuro-symbolic-oracle"[[:space:]]*(#.*)?$/) {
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
      printf("verify-neuro-symbolic-oracle: %s: missing standalone [workspace] section\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_name) {
      printf("verify-neuro-symbolic-oracle: %s: missing package name = \"neuro-symbolic-oracle\"\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_version) {
      printf("verify-neuro-symbolic-oracle: %s: missing package version\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_edition) {
      printf("verify-neuro-symbolic-oracle: %s: missing edition = \"2021\"\n", fname) > "/dev/stderr"
      exit 1
    }
  }
  ' "$safe_path"
}

check_cargo_lock() {
  local path="$1"
  local safe_path
  safe_path="$(to_safe_path "$path")" || return 1

  FNAME="$path" awk '
  function fail(msg) {
    printf("verify-neuro-symbolic-oracle: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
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
    if (in_pkg && line == "name = \"neuro-symbolic-oracle\"") {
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
      printf("verify-neuro-symbolic-oracle: %s: expected lockfile version and 1 package (neuro-symbolic-oracle), found version=%d pkg_count=%d saw_self=%d saw_pkg_version=%d\n", fname, saw_version, pkg_count, saw_self, saw_pkg_version) > "/dev/stderr"
      exit 1
    }
  }
  ' "$safe_path"
}

# Shared POSIX-portable stateful Rust lexer (gawk + mawk compatible under LC_ALL=C).
# Strips nested /*...*/ comments (emitting a space on close to prevent token
# gluing), //... comments, multi-line "..." strings, raw strings (including at
# column 1), and ASCII + multi-byte UTF-8 char literals. Captures each string
# literal into str_lits[1..str_lit_count] and emits a __STR_<id>__ placeholder.
readonly RUST_LEXER_AWK='
  function is_ident_char(c) {
    return (length(c) == 1 && (c ~ /^[A-Za-z0-9_]$/ || c !~ /^[\000-\177]$/))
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
            str_lit_count++
            str_lits[str_lit_count] = cur_str
            cur_str = ""
            i += 1 + raw_hashes
            while (i <= n && is_ident_char(substr(s, i, 1))) i++
            out = out " __STR_" str_lit_count "__ "
          } else {
            cur_str = cur_str ch
            i++
          }
        } else {
          cur_str = cur_str ch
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
          str_lit_count++
          str_lits[str_lit_count] = cur_str
          cur_str = ""
          i++
          while (i <= n && is_ident_char(substr(s, i, 1))) i++
          out = out " __STR_" str_lit_count "__ "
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
              cur_str = ""
              i = j + 1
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
          } else if (nxt != "" && nxt !~ /^[\000-\177]$/) {
            # Multi-byte UTF-8 char literal (2..4 bytes under LC_ALL=C)
            k = i + 1
            while (k <= n && k <= i + 4 && substr(s, k, 1) !~ /^[\000-\177]$/) k++
            if (k <= n && substr(s, k, 1) == "\047") {
              i = k + 1
              while (i <= n && is_ident_char(substr(s, i, 1))) i++
              out = out " "
              continue
            }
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
    if (in_raw || in_str) cur_str = cur_str "\n"
    str_esc = 0
    return out
  }
'

check_rust_safety_and_purity() {
  local path="$1"
  local allow_cfg_test="${2:-0}"
  local safe_path
  safe_path="$(to_safe_path "$path")" || return 1

  FNAME="$path" ALLOW_CFG_TEST="$allow_cfg_test" awk "${RUST_LEXER_AWK}"'
  function fail(msg) {
    printf("verify-neuro-symbolic-oracle: %s: %s\n", fname, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  function check_attr_body(body, is_inner, after_attr,    norm) {
    # Collapse whitespace for uniform inspection across newlines.
    gsub(/[[:space:]]+/, " ", body)
    sub(/^ /, "", body)
    sub(/ $/, "", body)

    if (body ~ /(^|[^A-Za-z0-9_])(no_mangle|export_name|cfg_attr|ignore)([^A-Za-z0-9_]|$)/) {
      fail("disallowed attribute: #[" body "]")
    }
    if (body ~ /(^|[^A-Za-z0-9_])link[[:space:]]*\(/) {
      fail("disallowed #[link(...)] attribute: #[" body "]")
    }
    if (body ~ /(^|[^A-Za-z0-9_])path[[:space:]]*=/) {
      fail("#[path = ...] external module loading is forbidden: #[" body "]")
    }
    if (body ~ /(^|[^A-Za-z0-9_])(allow|expect|warn)[[:space:]]*\(/) {
      if (body ~ /(^|[^A-Za-z0-9_])(unsafe_code|warnings|missing_docs)([^A-Za-z0-9_]|$)/) {
        fail("lint suppression or downgrade is forbidden: #[" body "]")
      }
    }
    if (body ~ /(^|[^A-Za-z0-9_])doc[[:space:]]*\(/) {
      if (body ~ /(^|[^A-Za-z0-9_])hidden([^A-Za-z0-9_]|$)/) {
        fail("#[doc(...hidden...)] is forbidden: #[" body "]")
      }
    }
    if (body ~ /(^|[^A-Za-z0-9_])cfg[[:space:]]*\(/) {
      if (is_inner) {
        fail("inner #![cfg(...)] is forbidden: #![" body "]")
      }
      if (!allow_cfg_test) {
        fail("#[cfg(...)] is forbidden in this file: #[" body "]")
      }
      norm = body
      gsub(/[[:space:]]+/, "", norm)
      if (norm != "cfg(test)") {
        fail("only standalone #[cfg(test)] is allowed; disallowed #[" body "]")
      }
      if (after_attr !~ /^[[:space:]]*mod[[:space:]]+tests[[:space:]]*\{/) {
        fail("#[cfg(test)] is only permitted directly on mod tests { ... }")
      }
    }
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    allow_cfg_test = ENVIRON["ALLOW_CFG_TEST"] + 0
    aborted = 0
    in_block = 0
    in_raw = 0
    raw_hashes = 0
    in_str = 0
    str_esc = 0
    cur_str = ""
    str_lit_count = 0
    all_code = ""
  }
  {
    raw_line = $0
    sub(/\r$/, "", raw_line)
    code = lex_line(raw_line)
    if (code !~ /^[[:space:]]*$/) {
      all_code = all_code " " code
    }
  }
  END {
    if (aborted) exit 1
    if (in_block > 0 || in_raw || in_str) {
      fail("unterminated comment or string literal")
    }

    # 1. Verify strict crate-header inner attributes BEFORE any non-inner-attribute token.
    has_forbid_unsafe = 0
    has_deny_docs = 0
    n = length(all_code)
    pos = 1
    while (pos <= n) {
      while (pos <= n && substr(all_code, pos, 1) ~ /[[:space:]]/) pos++
      if (pos > n) break
      if (substr(all_code, pos, 1) != "#") break
      p = pos + 1
      while (p <= n && substr(all_code, p, 1) ~ /[[:space:]]/) p++
      if (p > n || substr(all_code, p, 1) != "!") break
      p++
      while (p <= n && substr(all_code, p, 1) ~ /[[:space:]]/) p++
      if (p > n || substr(all_code, p, 1) != "[") break
      # Match balanced [...] for this inner attribute
      p++
      adepth = 1
      attr_start = p
      while (p <= n && adepth > 0) {
        c = substr(all_code, p, 1)
        if (c == "[") adepth++
        else if (c == "]") adepth--
        p++
      }
      if (adepth != 0) fail("unbalanced crate-header inner attribute")
      body = substr(all_code, attr_start, p - attr_start - 1)
      norm = body
      gsub(/[[:space:]]+/, "", norm)
      if (norm == "forbid(unsafe_code)") has_forbid_unsafe = 1
      if (norm == "deny(missing_docs)") has_deny_docs = 1
      pos = p
    }
    if (!has_forbid_unsafe) {
      fail("missing crate-header #![forbid(unsafe_code)]")
    }
    if (!has_deny_docs) {
      fail("missing crate-header #![deny(missing_docs)]")
    }

    # 2. Scan ALL attributes (#[...] and #![...]) across the entire file.
    pos = 1
    while (pos <= n) {
      if (substr(all_code, pos, 1) == "#") {
        p = pos + 1
        is_inner = 0
        while (p <= n && substr(all_code, p, 1) ~ /[[:space:]]/) p++
        if (p <= n && substr(all_code, p, 1) == "!") {
          is_inner = 1
          p++
          while (p <= n && substr(all_code, p, 1) ~ /[[:space:]]/) p++
        }
        if (p <= n && substr(all_code, p, 1) == "[") {
          p++
          adepth = 1
          attr_start = p
          while (p <= n && adepth > 0) {
            c = substr(all_code, p, 1)
            if (c == "[") adepth++
            else if (c == "]") adepth--
            p++
          }
          if (adepth != 0) fail("unbalanced attribute brackets")
          body = substr(all_code, attr_start, p - attr_start - 1)
          check_attr_body(body, is_inner, substr(all_code, p, 64))
          pos = p
          continue
        }
      }
      pos++
    }

    # 3. Full-stream keyword, float, and macro bans (immune to multi-line splitting).
    if (all_code ~ /(^|[^A-Za-z0-9_])unsafe([^A-Za-z0-9_]|$)/) {
      fail("unsafe keyword is forbidden")
    }
    if (all_code ~ /(^|[^A-Za-z0-9_])(f32|f64)([^A-Za-z0-9_]|$)/) {
      fail("floating-point types (f32/f64) are forbidden in fixed-point oracle")
    }
    if (all_code ~ /[0-9_]f(32|64)([^A-Za-z0-9_]|$)/) {
      fail("suffixed floating-point literal (f32/f64) is forbidden")
    }
    if (all_code ~ /(^|[^A-Za-z0-9_.]|\.\.=?)[0-9][0-9_]*\.[0-9]/) {
      fail("floating-point decimal literal is forbidden")
    }
    if (all_code ~ /(^|[^A-Za-z0-9_.]|\.\.=?)[0-9][0-9_]*\.([^A-Za-z0-9_.]|$)/) {
      fail("trailing-dot floating-point literal is forbidden")
    }
    if (all_code ~ /(^|[^A-Za-z0-9_])[0-9][0-9_]*[eE][+-]?_*[0-9]/) {
      fail("floating-point scientific literal is forbidden")
    }
    if (all_code ~ /(^|[^A-Za-z0-9_])macro_rules([^A-Za-z0-9_]|$)/) {
      fail("macro_rules! is forbidden")
    }
    if (all_code ~ /(^|[^A-Za-z0-9_])extern([^A-Za-z0-9_]|$)/) {
      fail("extern block/crate is forbidden")
    }
    if (all_code ~ /(^|[^A-Za-z0-9_])(include|include_str|include_bytes)[[:space:]]*!/) {
      fail("include!/include_str!/include_bytes! macros are forbidden")
    }
  }
  ' "$safe_path"
}

check_lib_exports_and_fixtures() {
  local path="$1"
  local safe_path
  safe_path="$(to_safe_path "$path")" || return 1

  FNAME="$path" awk "${RUST_LEXER_AWK}"'
  function fail(msg) {
    printf("verify-neuro-symbolic-oracle: %s: %s\n", fname, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    aborted = 0
    in_block = 0
    in_raw = 0
    raw_hashes = 0
    in_str = 0
    str_esc = 0
    cur_str = ""
    str_lit_count = 0
    all_code = ""
    split("OracleReward ValidationReport ShaclSeverity ShaclResult RuchyChannelReport OracleDiagnostic EvalTaskOutcome RewardWeights OracleVerdict RejectionReason OracleError FixtureDigest verify_all golden_digests sha256_hex BPS_SCALE MAX_REPORT_BYTES", req, " ")
    for (k in req) {
      found[req[k]] = 0
    }
  }
  {
    raw_line = $0
    sub(/\r$/, "", raw_line)
    code = lex_line(raw_line)
    if (code !~ /^[[:space:]]*$/) {
      all_code = all_code " " code
    }
  }
  END {
    if (aborted) exit 1

    # 1. Strip #[cfg(test)] mod tests { ... } blocks to form prod_code so
    #    test-only code cannot satisfy crate-root exports or golden digests.
    prod_code = all_code
    while (match(prod_code, /#[[:space:]]*\[[[:space:]]*cfg[[:space:]]*\([[:space:]]*test[[:space:]]*\)[[:space:]]*\][[:space:]]*mod[[:space:]]+tests[[:space:]]*\{/)) {
      pre = substr(prod_code, 1, RSTART - 1)
      bstart = RSTART + RLENGTH
      bdepth = 1
      k = bstart
      plen = length(prod_code)
      while (k <= plen && bdepth > 0) {
        c = substr(prod_code, k, 1)
        if (c == "{") bdepth++
        else if (c == "}") bdepth--
        k++
      }
      if (bdepth != 0) fail("unbalanced braces in #[cfg(test)] mod tests")
      prod_code = pre " " substr(prod_code, k)
    }

    # 2. Extract brace-depth-0 stream from prod_code for crate-root public API verification.
    root_code = ""
    depth = 0
    n = length(prod_code)
    for (i = 1; i <= n; i++) {
      c = substr(prod_code, i, 1)
      if (c == "{") {
        if (depth == 0) root_code = root_code " "
        depth++
      } else if (c == "}") {
        depth--
        if (depth == 0) root_code = root_code " "
      } else if (depth == 0) {
        root_code = root_code c
      }
    }

    # Check every required public export appears at crate root (depth == 0) in prod_code.
    for (k in req) {
      sym = req[k]
      pat = "(^|[^A-Za-z0-9_])pub[[:space:]]+(struct|enum|fn|const)[[:space:]]+" sym "([^A-Za-z0-9_]|$)"
      if (root_code ~ pat) {
        found[sym] = 1
      }
    }
    for (k in req) {
      sym = req[k]
      if (!found[sym]) {
        fail("missing required crate-root public export: " sym)
      }
    }

    # 3. Verify frozen golden SHA-256 digests in prod_code only (immune to comments/line splits/raw strings/mod tests).
    digest_count = 0
    rest = prod_code
    while (match(rest, /expected_sha256[[:space:]]*:[[:space:]]*__STR_[0-9]+__/)) {
      tok = substr(rest, RSTART, RLENGTH)
      rest = substr(rest, RSTART + RLENGTH)
      sub(/^.*__STR_/, "", tok)
      sub(/__$/, "", tok)
      sid = tok + 0
      val = str_lits[sid]
      if (length(val) != 64 || val !~ /^[0-9a-f]+$/) {
        fail("expected_sha256 must be 64 lowercase hex characters: " val)
      }
      if (val == "0000000000000000000000000000000000000000000000000000000000000000") {
        fail("unfrozen all-zero SHA-256 placeholder in GOLDEN_CASES")
      }
      if (seen_digest[val]) {
        fail("duplicate frozen SHA-256 digest in GOLDEN_CASES: " val)
      }
      seen_digest[val] = 1
      digest_count++
    }
    if (digest_count < 5) {
      fail("expected >= 5 frozen golden SHA-256 digests, found " digest_count)
    }

    # 3. Count live #[test] attributes from lexed code (comments stripped; cfg/ignore banned above).
    test_count = 0
    rest = all_code
    while (match(rest, /#[[:space:]]*\[[[:space:]]*test[[:space:]]*\]/)) {
      test_count++
      rest = substr(rest, RSTART + RLENGTH)
    }
    if (test_count < 15) {
      fail("expected >= 15 unit tests, found " test_count)
    }
  }
  ' "$safe_path"
}

check_main_cli_flags() {
  local path="$1"
  local safe_path
  safe_path="$(to_safe_path "$path")" || return 1

  FNAME="$path" awk "${RUST_LEXER_AWK}"'
  BEGIN {
    fname = ENVIRON["FNAME"]
    in_block = 0
    in_raw = 0
    raw_hashes = 0
    in_str = 0
    str_esc = 0
    cur_str = ""
    str_lit_count = 0
    has_verify = 0
    has_print = 0
    has_help = 0
  }
  {
    raw_line = $0
    sub(/\r$/, "", raw_line)
    lex_line(raw_line)
  }
  END {
    for (i = 1; i <= str_lit_count; i++) {
      if (str_lits[i] == "--verify-all") has_verify = 1
      if (str_lits[i] == "--print-digests") has_print = 1
      if (str_lits[i] == "--help") has_help = 1
    }
    if (!has_verify || !has_print || !has_help) {
      printf("verify-neuro-symbolic-oracle: %s: missing required CLI flag literals outside comments (verify=%d print=%d help=%d)\n", fname, has_verify, has_print, has_help) > "/dev/stderr"
      exit 1
    }
  }
  ' "$safe_path"
}

check_readme() {
  local path="$1"
  local safe_path
  safe_path="$(to_safe_path "$path")" || return 1

  FNAME="$path" awk '
  BEGIN {
    fname = ENVIRON["FNAME"]
    has_crate = 0
    has_verify_flag = 0
    has_print_flag = 0
    has_script = 0
  }
  {
    line = $0
    sub(/\r$/, "", line)
    if (index(line, "neuro-symbolic-oracle") > 0) has_crate = 1
    if (index(line, "--verify-all") > 0) has_verify_flag = 1
    if (index(line, "--print-digests") > 0) has_print_flag = 1
    if (index(line, "verify-neuro-symbolic-oracle.sh") > 0) has_script = 1
  }
  END {
    if (!has_crate || !has_verify_flag || !has_print_flag || !has_script) {
      printf("verify-neuro-symbolic-oracle: %s: README missing required documentation markers (crate=%d verify=%d print=%d script=%d)\n", fname, has_crate, has_verify_flag, has_print_flag, has_script) > "/dev/stderr"
      exit 1
    }
  }
  ' "$safe_path"
}

run_check() {
  local dir="$1"
  if [ -z "$dir" ]; then
    printf 'verify-neuro-symbolic-oracle: empty target directory not allowed\n' >&2
    return 1
  fi
  local safe_dir
  safe_dir="$(to_safe_path "$dir")" || return 1

  check_exact_file_tree "$dir" || return 1
  require_regular_nonempty_file "$safe_dir/Cargo.toml" || return 1
  require_regular_nonempty_file "$safe_dir/Cargo.lock" || return 1
  require_regular_nonempty_file "$safe_dir/README.md" || return 1
  require_regular_nonempty_file "$safe_dir/src/lib.rs" || return 1
  require_regular_nonempty_file "$safe_dir/src/main.rs" || return 1

  check_cargo_toml "$safe_dir/Cargo.toml" || return 1
  check_cargo_lock "$safe_dir/Cargo.lock" || return 1
  check_rust_safety_and_purity "$safe_dir/src/lib.rs" 1 || return 1
  check_rust_safety_and_purity "$safe_dir/src/main.rs" 0 || return 1
  check_lib_exports_and_fixtures "$safe_dir/src/lib.rs" || return 1
  check_main_cli_flags "$safe_dir/src/main.rs" || return 1
  check_readme "$safe_dir/README.md" || return 1

  printf 'verify-neuro-symbolic-oracle: PASS (%s)\n' "$dir"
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

expect_pass() {
  local label="$1"
  local dir="$2"
  if ! run_check "$dir" >/dev/null 2>&1; then
    printf 'verify-neuro-symbolic-oracle: self-test FAIL (expected PASS): %s\n' "$label" >&2
    return 1
  fi
  SELF_TEST_CHECKS=$((SELF_TEST_CHECKS + 1))
}

expect_fail() {
  local label="$1"
  local dir="$2"
  if run_check "$dir" >/dev/null 2>&1; then
    printf 'verify-neuro-symbolic-oracle: self-test FAIL (expected FAIL): %s\n' "$label" >&2
    return 1
  fi
  SELF_TEST_CHECKS=$((SELF_TEST_CHECKS + 1))
}

run_self_test() {
  local repo_root
  repo_root="$(cd -- "$(dirname -- "$0")/.." && pwd)"
  local src_crate="$repo_root/examples/neuro-symbolic-oracle"

  # 0. Sanity-check BEGIN-only awk portability with explicit exit 0 and < /dev/null.
  local awk_probe
  awk_probe="$(PROBE_VAL="ok" awk 'BEGIN { print ENVIRON["PROBE_VAL"]; exit 0 }' < /dev/null)"
  if [ "$awk_probe" != "ok" ]; then
    printf 'verify-neuro-symbolic-oracle: self-test FAIL: BEGIN-only awk ENVIRON probe failed\n' >&2
    return 1
  fi
  SELF_TEST_CHECKS=$((SELF_TEST_CHECKS + 1))

  TMPDIR_WORK="$(make_work_dir)"

  # 1. Clean copy must pass (with and without a real target/ dir)
  local clean_dir="$TMPDIR_WORK/clean"
  make_fixture_copy "$src_crate" "$clean_dir"
  expect_pass "clean crate copy" "$clean_dir"

  mkdir -p -- "$clean_dir/target/debug"
  printf 'dummy\n' > "$clean_dir/target/debug/stamp"
  expect_pass "clean crate copy with real target/" "$clean_dir"
  rm -rf -- "${clean_dir:?}/target"

  # 2. Missing files & empty files (anti-vacuity)
  local d
  for rel in Cargo.toml Cargo.lock README.md src/lib.rs src/main.rs; do
    d="$TMPDIR_WORK/missing-${rel//\//-}"
    make_fixture_copy "$src_crate" "$d"
    rm -f -- "$d/$rel"
    expect_fail "missing $rel" "$d"

    d="$TMPDIR_WORK/empty-${rel//\//-}"
    make_fixture_copy "$src_crate" "$d"
    : > "$d/$rel"
    expect_fail "empty $rel" "$d"
  done

  # 3. File tree integrity, empty path, and newline path rejection
  expect_fail "empty directory argument" ""
  expect_fail "trailing-newline directory argument" "${clean_dir}"$'\n'

  d="$TMPDIR_WORK/extra-file"
  make_fixture_copy "$src_crate" "$d"
  printf 'extra\n' > "$d/extra.txt"
  expect_fail "unexpected extra file" "$d"

  d="$TMPDIR_WORK/extra-dir"
  make_fixture_copy "$src_crate" "$d"
  mkdir -p -- "$d/tests"
  expect_fail "unexpected extra dir" "$d"

  d="$TMPDIR_WORK/symlink-readme"
  make_fixture_copy "$src_crate" "$d"
  rm -f -- "$d/README.md"
  ln -s -- "$clean_dir/README.md" "$d/README.md"
  expect_fail "symlinked README.md" "$d"

  d="$TMPDIR_WORK/symlink-target"
  make_fixture_copy "$src_crate" "$d"
  ln -s -- "$clean_dir" "$d/target"
  expect_fail "symlinked target/" "$d"

  d="$TMPDIR_WORK/file-target"
  make_fixture_copy "$src_crate" "$d"
  printf 'not a dir\n' > "$d/target"
  expect_fail "non-directory target file" "$d"

  d="$TMPDIR_WORK/fifo-entry"
  make_fixture_copy "$src_crate" "$d"
  mkfifo -- "$d/pipe"
  expect_fail "unexpected FIFO in crate tree" "$d"

  local sym_root="$TMPDIR_WORK/sym-root"
  ln -s -- "$clean_dir" "$sym_root"
  expect_fail "symlinked crate root with trailing slash" "$sym_root/"

  local empty_dir="$TMPDIR_WORK/empty-dir"
  mkdir -p -- "$empty_dir"
  expect_fail "empty directory anti-vacuity" "$empty_dir"

  # 4. Cargo.toml & Cargo.lock tamper tests
  d="$TMPDIR_WORK/toml-deps"
  make_fixture_copy "$src_crate" "$d"
  printf '\n[dependencies]\nserde = "1"\n' >> "$d/Cargo.toml"
  expect_fail "Cargo.toml with [dependencies]" "$d"

  d="$TMPDIR_WORK/toml-no-ws"
  make_fixture_copy "$src_crate" "$d"
  awk '!/^\[workspace\]/' "$(to_safe_path "$d/Cargo.toml")" > "$d/Cargo.toml.tmp"
  mv -- "$d/Cargo.toml.tmp" "$d/Cargo.toml"
  expect_fail "Cargo.toml missing [workspace]" "$d"

  d="$TMPDIR_WORK/toml-bad-name"
  make_fixture_copy "$src_crate" "$d"
  awk '{ gsub(/neuro-symbolic-oracle/, "other-crate"); print }' "$(to_safe_path "$d/Cargo.toml")" > "$d/Cargo.toml.tmp"
  mv -- "$d/Cargo.toml.tmp" "$d/Cargo.toml"
  expect_fail "Cargo.toml wrong package name" "$d"

  d="$TMPDIR_WORK/toml-bad-key"
  make_fixture_copy "$src_crate" "$d"
  printf 'build = "build.rs"\n' >> "$d/Cargo.toml"
  expect_fail "Cargo.toml disallowed build key" "$d"

  d="$TMPDIR_WORK/lock-two-pkgs"
  make_fixture_copy "$src_crate" "$d"
  printf '\n[[package]]\nname = "evil"\nversion = "0.1.0"\n' >> "$d/Cargo.lock"
  expect_fail "Cargo.lock with second package" "$d"

  d="$TMPDIR_WORK/lock-wrong-name"
  make_fixture_copy "$src_crate" "$d"
  awk '{ gsub(/neuro-symbolic-oracle/, "other-crate"); print }' "$(to_safe_path "$d/Cargo.lock")" > "$d/Cargo.lock.tmp"
  mv -- "$d/Cargo.lock.tmp" "$d/Cargo.lock"
  expect_fail "Cargo.lock wrong package name" "$d"

  d="$TMPDIR_WORK/lock-no-version"
  make_fixture_copy "$src_crate" "$d"
  awk '!/^version = [0-9]+$/' "$(to_safe_path "$d/Cargo.lock")" > "$d/Cargo.lock.tmp"
  mv -- "$d/Cargo.lock.tmp" "$d/Cargo.lock"
  expect_fail "Cargo.lock missing version header" "$d"

  # 5. Rust safety, header attributes, floats, and adversarial lexer bypass tests
  d="$TMPDIR_WORK/no-forbid-unsafe"
  make_fixture_copy "$src_crate" "$d"
  awk '!/forbid\(unsafe_code\)/' "$(to_safe_path "$d/src/lib.rs")" > "$d/src/lib.rs.tmp"
  mv -- "$d/src/lib.rs.tmp" "$d/src/lib.rs"
  expect_fail "missing #![forbid(unsafe_code)] in lib.rs" "$d"

  d="$TMPDIR_WORK/fake-mod-header"
  make_fixture_copy "$src_crate" "$d"
  awk '!/forbid\(unsafe_code\)/ && !/deny\(missing_docs\)/' "$(to_safe_path "$d/src/lib.rs")" > "$d/src/lib.rs.tmp"
  printf '\nmod fake { #![forbid(unsafe_code)] #![deny(missing_docs)] }\n' >> "$d/src/lib.rs.tmp"
  mv -- "$d/src/lib.rs.tmp" "$d/src/lib.rs"
  expect_fail "same-line mod fake { #![forbid(unsafe_code)] } bypass" "$d"

  d="$TMPDIR_WORK/no-deny-docs"
  make_fixture_copy "$src_crate" "$d"
  awk '!/deny\(missing_docs\)/' "$(to_safe_path "$d/src/main.rs")" > "$d/src/main.rs.tmp"
  mv -- "$d/src/main.rs.tmp" "$d/src/main.rs"
  expect_fail "missing #![deny(missing_docs)] in main.rs" "$d"

  d="$TMPDIR_WORK/unsafe-block"
  make_fixture_copy "$src_crate" "$d"
  printf '\nfn bad() { unsafe {} }\n' >> "$d/src/lib.rs"
  expect_fail "unsafe block in lib.rs" "$d"

  d="$TMPDIR_WORK/col1-raw-str-bypass"
  make_fixture_copy "$src_crate" "$d"
  printf '\nconst S: &str =\nr#"\\"#; fn bad() { unsafe {} } // "\n' >> "$d/src/lib.rs"
  expect_fail "column-1 raw string lexer bypass" "$d"

  d="$TMPDIR_WORK/utf8-char-bypass"
  make_fixture_copy "$src_crate" "$d"
  printf '\nfn bad() { let _ = ('\''\xc3\xa9'\'','\''"'\''); unsafe {} /* " */ }\n' >> "$d/src/lib.rs"
  expect_fail "multi-byte UTF-8 char literal lexer bypass" "$d"

  d="$TMPDIR_WORK/comment-glue-unsafe"
  make_fixture_copy "$src_crate" "$d"
  printf '\nfn bad() { return/* */unsafe { () }; }\n' >> "$d/src/lib.rs"
  expect_fail "comment-glued unsafe in lib.rs" "$d"

  d="$TMPDIR_WORK/float-f64"
  make_fixture_copy "$src_crate" "$d"
  printf '\nfn bad_float(x: f64) -> f64 { x }\n' >> "$d/src/lib.rs"
  expect_fail "f64 type in fixed-point oracle" "$d"

  d="$TMPDIR_WORK/float-suffixed-literal"
  make_fixture_copy "$src_crate" "$d"
  printf '\nfn bad_float() { let _ = 1.0f64; }\n' >> "$d/src/lib.rs"
  expect_fail "suffixed 1.0f64 literal" "$d"

  d="$TMPDIR_WORK/float-unsuffixed-literal"
  make_fixture_copy "$src_crate" "$d"
  printf '\nfn bad_float() { let _ = 1.5; }\n' >> "$d/src/lib.rs"
  expect_fail "unsuffixed 1.5 float literal" "$d"

  d="$TMPDIR_WORK/float-sci-literal"
  make_fixture_copy "$src_crate" "$d"
  printf '\nfn bad_float() { let _ = 1e-3; }\n' >> "$d/src/lib.rs"
  expect_fail "scientific 1e-3 float literal" "$d"

  d="$TMPDIR_WORK/float-trailing-dot"
  make_fixture_copy "$src_crate" "$d"
  printf '\nfn bad_float() { let _ = 1. / 3.; }\n' >> "$d/src/lib.rs"
  expect_fail "trailing-dot 1. float literal" "$d"

  d="$TMPDIR_WORK/float-range-preceded"
  make_fixture_copy "$src_crate" "$d"
  printf '\nfn bad_float() { let _ = (..1.5).end; }\n' >> "$d/src/lib.rs"
  expect_fail "range-preceded ..1.5 float literal" "$d"

  d="$TMPDIR_WORK/float-underscore-exp"
  make_fixture_copy "$src_crate" "$d"
  printf '\nfn bad_float() { let _ = 1e_3; }\n' >> "$d/src/lib.rs"
  expect_fail "underscore-padded 1e_3 scientific float literal" "$d"

  d="$TMPDIR_WORK/warn-missing-docs"
  make_fixture_copy "$src_crate" "$d"
  printf '\n#[warn(missing_docs)]\npub fn undoc() {}\n' >> "$d/src/lib.rs"
  expect_fail "#[warn(missing_docs)] downgrade" "$d"

  d="$TMPDIR_WORK/inner-cfg-test"
  make_fixture_copy "$src_crate" "$d"
  awk '{ print; if (/deny\(missing_docs\)/) print "#![cfg(test)]" }' "$(to_safe_path "$d/src/lib.rs")" > "$d/src/lib.rs.tmp"
  mv -- "$d/src/lib.rs.tmp" "$d/src/lib.rs"
  expect_fail "inner #![cfg(test)] vacuous library" "$d"

  d="$TMPDIR_WORK/cfg-test-on-export"
  make_fixture_copy "$src_crate" "$d"
  awk '{ if (index($0, "pub fn verify_all(") > 0) print "#[cfg(test)]"; print }' "$(to_safe_path "$d/src/lib.rs")" > "$d/src/lib.rs.tmp"
  mv -- "$d/src/lib.rs.tmp" "$d/src/lib.rs"
  expect_fail "#[cfg(test)] gating on pub fn verify_all" "$d"

  d="$TMPDIR_WORK/cfg-test-in-main"
  make_fixture_copy "$src_crate" "$d"
  printf '\n#[cfg(test)]\nconst _X: &str = "ok";\n' >> "$d/src/main.rs"
  expect_fail "#[cfg(test)] disallowed in main.rs" "$d"

  d="$TMPDIR_WORK/multiline-allow-warnings"
  make_fixture_copy "$src_crate" "$d"
  printf '\n#[allow(\n  dead_code,\n  warnings\n)]\nfn silent() {}\n' >> "$d/src/lib.rs"
  expect_fail "multi-line multi-item #[allow(warnings)] override" "$d"

  d="$TMPDIR_WORK/expect-missing-docs"
  make_fixture_copy "$src_crate" "$d"
  printf '\n#[expect(missing_docs)]\npub fn undoc() {}\n' >> "$d/src/lib.rs"
  expect_fail "#[expect(missing_docs)] override" "$d"

  d="$TMPDIR_WORK/multiline-doc-hidden"
  make_fixture_copy "$src_crate" "$d"
  printf '\n#[doc(\n  inline,\n  hidden\n)]\npub fn hidden() {}\n' >> "$d/src/lib.rs"
  expect_fail "multi-line multi-item #[doc(hidden)] suppression" "$d"

  d="$TMPDIR_WORK/no-mangle"
  make_fixture_copy "$src_crate" "$d"
  printf '\n#[no_mangle]\npub fn clash() {}\n' >> "$d/src/lib.rs"
  expect_fail "#[no_mangle] attribute" "$d"

  d="$TMPDIR_WORK/extern-block"
  make_fixture_copy "$src_crate" "$d"
  printf '\nextern "C" {}\n' >> "$d/src/lib.rs"
  expect_fail "extern block" "$d"

  d="$TMPDIR_WORK/multiline-include"
  make_fixture_copy "$src_crate" "$d"
  printf '\ninclude\n!("outside.rs");\n' >> "$d/src/lib.rs"
  expect_fail "multi-line include! macro" "$d"

  d="$TMPDIR_WORK/cfg-attr-path"
  make_fixture_copy "$src_crate" "$d"
  printf '\n#[cfg_attr(all(), path = "outside.rs")]\nmod sneaky;\n' >> "$d/src/lib.rs"
  expect_fail "#[cfg_attr(..., path = ...)] external module" "$d"

  d="$TMPDIR_WORK/cfg-any-dead"
  make_fixture_copy "$src_crate" "$d"
  printf '\n#[cfg(any())]\nmod dead {}\n' >> "$d/src/lib.rs"
  expect_fail "#[cfg(any())] gating" "$d"

  d="$TMPDIR_WORK/macro-rules"
  make_fixture_copy "$src_crate" "$d"
  printf '\nmacro_rules! m { () => {}; }\n' >> "$d/src/lib.rs"
  expect_fail "macro_rules! indirection" "$d"

  # 6. Public API export (crate-root), frozen digest (comment-immune/multiline), and test count checks
  d="$TMPDIR_WORK/missing-export"
  make_fixture_copy "$src_crate" "$d"
  awk '{ gsub(/pub fn verify_all\(/, "fn _verify_all("); print }' "$(to_safe_path "$d/src/lib.rs")" > "$d/src/lib.rs.tmp"
  mv -- "$d/src/lib.rs.tmp" "$d/src/lib.rs"
  expect_fail "missing pub fn verify_all" "$d"

  d="$TMPDIR_WORK/nested-mod-export"
  make_fixture_copy "$src_crate" "$d"
  awk '{ gsub(/pub fn verify_all\(/, "fn _verify_all("); print }' "$(to_safe_path "$d/src/lib.rs")" > "$d/src/lib.rs.tmp"
  printf '\nmod inner { pub fn verify_all() {} }\n' >> "$d/src/lib.rs.tmp"
  mv -- "$d/src/lib.rs.tmp" "$d/src/lib.rs"
  expect_fail "nested mod pub fn verify_all decoy" "$d"

  d="$TMPDIR_WORK/zero-digest"
  make_fixture_copy "$src_crate" "$d"
  awk '{ if (!done && /expected_sha256:[[:space:]]*"[0-9a-f]+"/) { sub(/"[0-9a-f]+"/, "\n\"0000000000000000000000000000000000000000000000000000000000000000\""); done = 1 } print }' "$(to_safe_path "$d/src/lib.rs")" > "$d/src/lib.rs.tmp"
  mv -- "$d/src/lib.rs.tmp" "$d/src/lib.rs"
  expect_fail "split-line unfrozen all-zero SHA-256 placeholder" "$d"

  d="$TMPDIR_WORK/comment-digests-only"
  make_fixture_copy "$src_crate" "$d"
  awk '{ gsub(/expected_sha256:/, "// expected_sha256:"); print }' "$(to_safe_path "$d/src/lib.rs")" > "$d/src/lib.rs.tmp"
  mv -- "$d/src/lib.rs.tmp" "$d/src/lib.rs"
  expect_fail "commented-out expected_sha256 digests" "$d"

  d="$TMPDIR_WORK/test-only-digests"
  make_fixture_copy "$src_crate" "$d"
  awk '{ gsub(/expected_sha256:/, "// expected_sha256:"); print }' "$(to_safe_path "$d/src/lib.rs")" > "$d/src/lib.rs.tmp"
  cat <<'RUSTEOF' >> "$d/src/lib.rs.tmp"
#[cfg(test)]
mod tests {
    struct D { expected_sha256: &'static str }
    const _D: &[D] = &[
        D { expected_sha256: "1111111111111111111111111111111111111111111111111111111111111111" },
        D { expected_sha256: "2222222222222222222222222222222222222222222222222222222222222222" },
        D { expected_sha256: "3333333333333333333333333333333333333333333333333333333333333333" },
        D { expected_sha256: "4444444444444444444444444444444444444444444444444444444444444444" },
        D { expected_sha256: "5555555555555555555555555555555555555555555555555555555555555555" },
    ];
}
RUSTEOF
  mv -- "$d/src/lib.rs.tmp" "$d/src/lib.rs"
  expect_fail "expected_sha256 digests hidden inside #[cfg(test)] mod tests" "$d"

  d="$TMPDIR_WORK/few-tests"
  make_fixture_copy "$src_crate" "$d"
  awk '!/#\[test\]/' "$(to_safe_path "$d/src/lib.rs")" > "$d/src/lib.rs.tmp"
  mv -- "$d/src/lib.rs.tmp" "$d/src/lib.rs"
  expect_fail "insufficient unit tests (< 15)" "$d"

  # 7. CLI flag (comment-immune) & README checks
  d="$TMPDIR_WORK/commented-cli-flag"
  make_fixture_copy "$src_crate" "$d"
  cat <<'RUSTEOF' > "$d/src/main.rs"
//! Minimal decoy main.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
// "--verify-all" "--print-digests" "--help"
fn main() {}
RUSTEOF
  expect_fail "comment-only CLI flags in main.rs" "$d"

  d="$TMPDIR_WORK/bad-readme"
  make_fixture_copy "$src_crate" "$d"
  printf '# Placeholder README\n' > "$d/README.md"
  expect_fail "README missing required markers" "$d"

  # 8. Dash-prefixed TMPDIR and dash-prefixed relative directory must work safely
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

  printf 'verify-neuro-symbolic-oracle: self-test PASS (%d checks)\n' "$SELF_TEST_CHECKS"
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
      local target="$repo_root/examples/neuro-symbolic-oracle"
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
