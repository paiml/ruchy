#!/usr/bin/env bash
# Zero-Python static verifier for the standalone lang-next compiler demo
# crate (examples/lang-next-compiler-demo).
#
# Usage:
#   scripts/verify-lang-next-compiler-demo.sh --check [--] [DIR]
#   scripts/verify-lang-next-compiler-demo.sh --self-test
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

strip_trailing_slashes() {
  local raw="$1"
  local outvar="$2"
  local prev=""
  while [ "$raw" != "$prev" ]; do
    prev="$raw"
    while [ "${#raw}" -gt 1 ] && [ "${raw%/}" != "$raw" ]; do
      raw="${raw%/}"
    done
    if [ "${#raw}" -gt 2 ] && [ "${raw%/.}" != "$raw" ]; then
      raw="${raw%/.}"
    fi
  done
  printf -v "$outvar" '%s' "$raw"
}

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
  created="$(mktemp -d -- "${tmp_base}/verify-lang-next-demo.XXXXXX")" || return 1
  created="$(cd -- "$created" && pwd -P)" || return 1
  printf -v "$outvar" '%s' "$created"
}

reject_symlink_path() {
  local raw="$1"
  local label="$2"
  local cur=""
  local part=""
  local -a parts=()
  if [ -z "$raw" ]; then
    printf 'verify-lang-next-compiler-demo: %s: empty path not allowed\n' "$label" >&2
    return 1
  fi
  local cntrl_re='[[:cntrl:]]'
  if [[ "$raw" =~ $cntrl_re ]]; then
    printf 'verify-lang-next-compiler-demo: %s: control character not allowed in path: %q\n' "$label" "$raw" >&2
    return 1
  fi
  if [[ "$raw" != /* ]]; then
    if [ "$(pwd -L)" != "$(pwd -P)" ]; then
      printf 'verify-lang-next-compiler-demo: %s: current working directory contains a symlink\n' "$label" >&2
      return 1
    fi
  fi
  if [[ "$raw" == /* ]]; then
    cur=""
  fi
  IFS='/' read -r -d '' -a parts < <(printf '%s\0' "$raw") || true
  for part in "${parts[@]}"; do
    if [ -z "$part" ] || [ "$part" = "." ]; then
      continue
    fi
    if [ "$part" = ".." ]; then
      printf 'verify-lang-next-compiler-demo: %s: parent traversal (..) not allowed in path: %q\n' "$label" "$raw" >&2
      return 1
    fi
    if [ -z "$cur" ]; then
      if [[ "$raw" == /* ]]; then
        cur="/${part}"
      else
        cur="$part"
      fi
    else
      cur="${cur}/${part}"
    fi
    if [ -L "$cur" ]; then
      printf 'verify-lang-next-compiler-demo: %s: symlink not allowed in path: %q\n' "$label" "$raw" >&2
      return 1
    fi
  done
}

reject_symlink_components() {
  local root=""
  strip_trailing_slashes "$1" root
  local relpath="$2"
  local label="$3"
  local cur="$root"
  local part=""
  local -a parts=()
  if [ -L "$root" ]; then
    printf 'verify-lang-next-compiler-demo: %s: root directory must not be a symlink: %q\n' "$label" "$root" >&2
    return 1
  fi
  if [ -z "$relpath" ]; then
    return 0
  fi
  IFS='/' read -r -d '' -a parts < <(printf '%s\0' "$relpath") || true
  for part in "${parts[@]}"; do
    cur="${cur}/${part}"
    if [ -L "$cur" ]; then
      printf 'verify-lang-next-compiler-demo: %s: symlink not allowed in path: %q\n' "$label" "$relpath" >&2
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
    printf 'verify-lang-next-compiler-demo: missing or unreadable file: %q\n' "$path" >&2
    return 1
  fi
  if [ ! -s "$path" ]; then
    printf 'verify-lang-next-compiler-demo: empty file (anti-vacuity): %q\n' "$path" >&2
    return 1
  fi
}

check_crate_layout() {
  local dir="$1"
  local entry=""
  local base=""
  local root_found=0
  local src_found=0
  shopt -s dotglob nullglob
  for entry in "${dir}/"*; do
    root_found=$((root_found + 1))
    base="${entry##*/}"
    if [ -L "$entry" ]; then
      shopt -u dotglob nullglob
      printf 'verify-lang-next-compiler-demo: symlink forbidden in crate root: %q\n' "$base" >&2
      return 1
    fi
    case "$base" in
      Cargo.toml|Cargo.lock|README.md)
        if [ ! -f "$entry" ]; then
          shopt -u dotglob nullglob
          printf 'verify-lang-next-compiler-demo: expected regular file in crate root: %q\n' "$base" >&2
          return 1
        fi
        ;;
      src)
        if [ ! -d "$entry" ]; then
          shopt -u dotglob nullglob
          printf 'verify-lang-next-compiler-demo: expected directory for src/\n' >&2
          return 1
        fi
        ;;
      *)
        shopt -u dotglob nullglob
        printf 'verify-lang-next-compiler-demo: unexpected entry in crate root: %q\n' "$base" >&2
        return 1
        ;;
    esac
  done
  for entry in "${dir}/src/"*; do
    src_found=$((src_found + 1))
    base="${entry##*/}"
    if [ -L "$entry" ] || [ ! -f "$entry" ]; then
      shopt -u dotglob nullglob
      printf 'verify-lang-next-compiler-demo: unexpected non-regular entry in src/: %q\n' "$base" >&2
      return 1
    fi
    case "$base" in
      lib.rs|main.rs) ;;
      *)
        shopt -u dotglob nullglob
        printf 'verify-lang-next-compiler-demo: unexpected source file in src/: %q\n' "$base" >&2
        return 1
        ;;
    esac
  done
  shopt -u dotglob nullglob
  if [ "$root_found" -ne 4 ]; then
    printf 'verify-lang-next-compiler-demo: expected exactly 4 entries in crate root (found %d)\n' "$root_found" >&2
    return 1
  fi
  if [ "$src_found" -ne 2 ]; then
    printf 'verify-lang-next-compiler-demo: expected exactly 2 files in src/ (found %d)\n' "$src_found" >&2
    return 1
  fi
}

check_cargo_toml() {
  local file="$1"
  local outvar="$2"
  local awk_file=""
  local detected_version=""
  awk_safe_path "$file" awk_file

  detected_version="$(FNAME="Cargo.toml" awk '
  function fail(msg) {
    printf("verify-lang-next-compiler-demo: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  function strip_toml_comment(s,    i, n, in_q, esc, ch, out) {
    n = length(s)
    in_q = 0
    esc = 0
    out = ""
    for (i = 1; i <= n; i++) {
      ch = substr(s, i, 1)
      if (in_q) {
        out = out ch
        if (esc) {
          esc = 0
        } else if (ch == "\\") {
          esc = 1
        } else if (ch == "\"") {
          in_q = 0
        }
      } else {
        if (ch == "#") break
        if (ch == "\"") in_q = 1
        out = out ch
      }
    }
    if (in_q || esc) fail("unterminated quoted string in Cargo.toml")
    return out
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    aborted = 0
    section = ""
    has_package = 0
    has_name = 0
    has_version = 0
    pkg_version = ""
    has_edition = 0
    has_publish = 0
    has_description = 0
    has_workspace = 0
    has_deps = 0
  }
  {
    line = $0
    sub(/\r$/, "", line)
    if (line ~ /[\000-\010\013-\037\177]/) fail("control character not allowed")
    if (line ~ /\302[\200-\237]|\330\234|\342\200[\213-\217\250-\256]|\342\201[\246-\251]|\357\273\277/) fail("C1/format/Bidi control character not allowed")
    line = strip_toml_comment(line)
    gsub(/^[[:space:]]+|[[:space:]]+$/, "", line)
    if (line == "") next

    if (line ~ /^\[/) {
      if (line == "[package]") {
        if (has_package) fail("duplicate [package] section")
        section = "package"
        has_package = 1
      } else if (line == "[workspace]") {
        if (has_workspace) fail("duplicate [workspace] section")
        section = "workspace"
        has_workspace = 1
      } else if (line == "[dependencies]") {
        if (has_deps) fail("duplicate [dependencies] section")
        section = "dependencies"
        has_deps = 1
      } else {
        fail("disallowed TOML section header: " line)
      }
      next
    }

    if (section == "package") {
      if (line ~ /^name[[:space:]]*=[[:space:]]*"lang-next-compiler-demo"$/) {
        if (has_name) fail("duplicate package name")
        has_name = 1
      } else if (line ~ /^version[[:space:]]*=[[:space:]]*"[0-9]+\.[0-9]+\.[0-9]+"$/) {
        if (has_version) fail("duplicate package version")
        has_version = 1
        v = line
        sub(/^version[[:space:]]*=[[:space:]]*"/, "", v)
        sub(/"$/, "", v)
        pkg_version = v
      } else if (line ~ /^edition[[:space:]]*=[[:space:]]*"2021"$/) {
        if (has_edition) fail("duplicate edition")
        has_edition = 1
      } else if (line ~ /^publish[[:space:]]*=[[:space:]]*false$/) {
        if (has_publish) fail("duplicate publish key")
        has_publish = 1
      } else if (line ~ /^description[[:space:]]*=[[:space:]]*"([^"\\]|\\["\\ntrb])*"$/) {
        if (has_description) fail("duplicate description key")
        has_description = 1
      } else {
        fail("disallowed [package] entry: " line)
      }
      next
    }

    if (section == "workspace") {
      fail("standalone [workspace] must be empty, found: " line)
    }
    if (section == "dependencies") {
      fail("third-party dependencies are forbidden, found: " line)
    }
    fail("entry outside allowed TOML section: " line)
  }
  END {
    if (aborted) exit 1
    if (!has_package || !has_name || !has_version || !has_edition || !has_publish || !has_description) {
      printf("verify-lang-next-compiler-demo: %s: missing required [package] fields\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_workspace || !has_deps) {
      printf("verify-lang-next-compiler-demo: %s: missing [workspace] or [dependencies] section\n", fname) > "/dev/stderr"
      exit 1
    }
    print pkg_version
  }
  ' "$awk_file")" || return 1

  if [[ ! "$detected_version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    printf 'verify-lang-next-compiler-demo: invalid parsed package version: %q\n' "$detected_version" >&2
    return 1
  fi
  printf -v "$outvar" '%s' "$detected_version"
}

check_cargo_lock() {
  local file="$1"
  local expected_version="$2"
  local awk_file=""
  awk_safe_path "$file" awk_file

  FNAME="Cargo.lock" EXPECTED_VER="$expected_version" awk '
  function fail(msg) {
    printf("verify-lang-next-compiler-demo: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    expected_ver = ENVIRON["EXPECTED_VER"]
    aborted = 0
    has_lock_ver = 0
    pkg_count = 0
    in_pkg = 0
    has_pkg_name = 0
    has_pkg_ver = 0
  }
  {
    line = $0
    sub(/\r$/, "", line)
    if (line ~ /[\000-\010\013-\037\177]/) fail("control character not allowed")
    if (line ~ /\302[\200-\237]|\330\234|\342\200[\213-\217\250-\256]|\342\201[\246-\251]|\357\273\277/) fail("C1/format/Bidi control character not allowed")
    sub(/#.*$/, "", line)
    gsub(/^[[:space:]]+|[[:space:]]+$/, "", line)
    if (line == "") next

    if (line ~ /^version[[:space:]]*=[[:space:]]*[34]$/) {
      if (in_pkg || has_lock_ver) fail("unexpected lockfile version line")
      has_lock_ver = 1
      next
    }
    if (line == "[[package]]") {
      pkg_count++
      if (pkg_count > 1) fail("Cargo.lock must contain exactly one [[package]] entry")
      in_pkg = 1
      next
    }
    if (!in_pkg) fail("unexpected top-level Cargo.lock entry: " line)

    if (line ~ /^name[[:space:]]*=[[:space:]]*"lang-next-compiler-demo"$/) {
      if (has_pkg_name) fail("duplicate package name in Cargo.lock")
      has_pkg_name = 1
    } else if (line ~ /^version[[:space:]]*=[[:space:]]*"[0-9]+\.[0-9]+\.[0-9]+"$/) {
      if (has_pkg_ver) fail("duplicate package version in Cargo.lock")
      v = line
      sub(/^version[[:space:]]*=[[:space:]]*"/, "", v)
      sub(/"$/, "", v)
      if (v != expected_ver) fail("Cargo.lock version " v " != Cargo.toml version " expected_ver)
      has_pkg_ver = 1
    } else {
      fail("disallowed Cargo.lock package field (dependencies/source/checksum forbidden): " line)
    }
  }
  END {
    if (aborted) exit 1
    if (!has_lock_ver || pkg_count != 1 || !has_pkg_name || !has_pkg_ver) {
      printf("verify-lang-next-compiler-demo: %s: incomplete Cargo.lock\n", fname) > "/dev/stderr"
      exit 1
    }
  }
  ' "$awk_file"
}

# Lexer-aware Rust source verifier: strips line comments, nested block
# comments, char/byte literals, normal strings (including backslash-newline
# continuations), and raw strings (r/br/cr) before checking crate-root
# attributes, forbidden unsafe/lint-downgrade/include directives, and required
# public API/CLI symbols.
check_rust_source() {
  local file="$1"
  local rel="$2"
  local awk_file=""
  awk_safe_path "$file" awk_file

  FNAME="$rel" awk '
  function fail(msg) {
    printf("verify-lang-next-compiler-demo: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    aborted = 0
    block_depth = 0
    brace_depth = 0
    paren_depth = 0
    bracket_depth = 0
    in_test_mod = 0
    preamble_done = 0
    in_preamble_attr = 0
    cur_preamble_attr = ""
    has_forbid_unsafe = 0
    has_deny_missing_docs = 0
    in_str = 0
    str_esc = 0
    in_raw = 0
    raw_hashes = 0
    code_all = ""
    non_test_code = ""
    test_mod_code = ""
    root_code = ""
    str_all = ""
    non_test_str = ""
  }
  {
    line = $0
    sub(/\r$/, "", line)
    if (line ~ /[\000-\010\013-\037\177]/) fail("control character not allowed")
    if (line ~ /\302[\200-\237]|\330\234|\342\200[\213-\217\250-\256]|\342\201[\246-\251]|\357\273\277/) fail("C1/format/Bidi control character not allowed")

    n = length(line)
    i = 1
    code_line = ""
    non_test_line = ""
    test_mod_line = ""
    root_line = ""
    while (i <= n) {
      ch = substr(line, i, 1)
      nxt = (i < n) ? substr(line, i + 1, 1) : ""

      if (block_depth > 0) {
        if (ch == "/" && nxt == "*") {
          block_depth++
          i += 2
        } else if (ch == "*" && nxt == "/") {
          block_depth--
          i += 2
          code_line = code_line " "
          if (!in_test_mod) non_test_line = non_test_line " "
          if (brace_depth == 0 && paren_depth == 0 && bracket_depth == 0) root_line = root_line " "
        } else {
          i++
        }
        continue
      }

      if (in_raw) {
        if (ch == "\"") {
          ok = 1
          for (h = 1; h <= raw_hashes; h++) {
            if (substr(line, i + h, 1) != "#") {
              ok = 0
              break
            }
          }
          if (ok) {
            in_raw = 0
            i += 1 + raw_hashes
            str_all = str_all "\n"
            if (!in_test_mod) non_test_str = non_test_str "\n"
            code_line = code_line " \"\" "
            if (!in_test_mod) non_test_line = non_test_line " \"\" "
            if (brace_depth == 0 && paren_depth == 0 && bracket_depth == 0) root_line = root_line " \"\" "
            continue
          }
        }
        str_all = str_all ch
        if (!in_test_mod) non_test_str = non_test_str ch
        i++
        continue
      }

      if (in_str) {
        if (str_esc) {
          str_esc = 0
          str_all = str_all ch
          if (!in_test_mod) non_test_str = non_test_str ch
        } else if (ch == "\\") {
          str_esc = 1
          str_all = str_all ch
          if (!in_test_mod) non_test_str = non_test_str ch
        } else if (ch == "\"") {
          in_str = 0
          str_all = str_all "\n"
          if (!in_test_mod) non_test_str = non_test_str "\n"
          code_line = code_line " \"\" "
          if (!in_test_mod) non_test_line = non_test_line " \"\" "
          if (brace_depth == 0 && paren_depth == 0 && bracket_depth == 0) root_line = root_line " \"\" "
        } else {
          str_all = str_all ch
          if (!in_test_mod) non_test_str = non_test_str ch
        }
        i++
        continue
      }

      # Outside comments and strings
      if (ch == "/" && nxt == "/") {
        break
      }
      if (ch == "/" && nxt == "*") {
        block_depth = 1
        i += 2
        continue
      }

      # Raw string literal: r"...", r#"..."#, br"...", br#"..."#, cr"...", cr#"..."#
      if ((ch == "r" || ((ch == "b" || ch == "c") && nxt == "r")) && (i == 1 || substr(line, i - 1, 1) !~ /[A-Za-z0-9_]/)) {
        rpos = (ch == "b" || ch == "c") ? i + 2 : i + 1
        hcnt = 0
        while (rpos <= n && substr(line, rpos, 1) == "#") {
          hcnt++
          rpos++
        }
        if (rpos <= n && substr(line, rpos, 1) == "\"") {
          in_raw = 1
          raw_hashes = hcnt
          i = rpos + 1
          if (!in_preamble_attr) preamble_done = 1
          continue
        }
      }

      # Byte/char literal: b\x27...\x27 or \x27...\x27 (including 1..4-byte UTF-8 chars, distinguished from lifetimes)
      if ((ch == "b" && nxt == "\x27" && (i == 1 || substr(line, i - 1, 1) !~ /[A-Za-z0-9_]/)) || ch == "\x27") {
        is_byte_lit = (ch == "b") ? 1 : 0
        qpos = is_byte_lit ? i + 1 : i
        if (qpos + 1 <= n && substr(line, qpos + 1, 1) == "\\") {
          epos = qpos + 3
          while (epos <= n && substr(line, epos, 1) != "\x27") {
            epos++
          }
          if (epos > n) fail("unterminated escaped character/byte literal")
          i = epos + 1
          code_line = code_line " \x27 \x27 "
          if (brace_depth == 0 && paren_depth == 0 && bracket_depth == 0) root_line = root_line " \x27 \x27 "
          if (!in_preamble_attr) preamble_done = 1
          continue
        }
        matched_char = 0
        if (qpos + 2 <= n && substr(line, qpos + 1, 1) != "\x27" && substr(line, qpos + 2, 1) == "\x27") {
          i = qpos + 3
          matched_char = 1
        } else if (!is_byte_lit) {
          c1 = substr(line, qpos + 1, 1)
          if (qpos + 3 <= n && c1 ~ /[\302-\337]/ && substr(line, qpos + 2, 1) ~ /[\200-\277]/ && substr(line, qpos + 3, 1) == "\x27") {
            i = qpos + 4
            matched_char = 1
          } else if (qpos + 4 <= n && c1 ~ /[\340-\357]/ && substr(line, qpos + 2, 2) ~ /^[\200-\277][\200-\277]$/ && substr(line, qpos + 4, 1) == "\x27") {
            i = qpos + 5
            matched_char = 1
          } else if (qpos + 5 <= n && c1 ~ /[\360-\364]/ && substr(line, qpos + 2, 3) ~ /^[\200-\277][\200-\277][\200-\277]$/ && substr(line, qpos + 5, 1) == "\x27") {
            i = qpos + 6
            matched_char = 1
          }
        }
        if (matched_char) {
          code_line = code_line " \x27 \x27 "
          if (brace_depth == 0 && paren_depth == 0 && bracket_depth == 0) root_line = root_line " \x27 \x27 "
          if (!in_preamble_attr) preamble_done = 1
          continue
        }
      }

      if (ch == "\"") {
        in_str = 1
        str_esc = 0
        i++
        if (!in_preamble_attr) preamble_done = 1
        continue
      }

      # Track crate-preamble inner attributes (#![...]) individually before any item
      if (!preamble_done && !in_preamble_attr && ch !~ /[[:space:]]/) {
        if (ch == "#" && nxt == "!" && substr(line, i + 2, 1) == "[") {
          in_preamble_attr = 1
          cur_preamble_attr = ""
        } else {
          preamble_done = 1
        }
      }

      if (in_preamble_attr && ch !~ /[[:space:]]/) {
        cur_preamble_attr = cur_preamble_attr ch
      }

      if (ch == "{") {
        if (brace_depth == 0 && paren_depth == 0 && bracket_depth == 0) {
          root_line = root_line ch
          tail_check = non_test_code non_test_line
          gsub(/[[:space:]]+/, "", tail_check)
          if (tail_check ~ /#\[cfg\(test\)\]modtests$/) {
            in_test_mod = 1
            non_test_code = non_test_code non_test_line
            non_test_line = ""
            sub(/#[[:space:]]*\[[[:space:]]*cfg[[:space:]]*\([[:space:]]*test[[:space:]]*\)[[:space:]]*\][[:space:]]*mod[[:space:]]+tests[[:space:]]*$/, "", non_test_code)
          }
        }
        brace_depth++
        code_line = code_line ch
        if (!in_test_mod) non_test_line = non_test_line ch
        else test_mod_line = test_mod_line ch
        i++
        continue
      }
      if (ch == "}") {
        if (brace_depth > 0) brace_depth--
        if (in_test_mod && brace_depth == 0) {
          in_test_mod = 0
          code_line = code_line ch
          test_mod_line = test_mod_line ch
          i++
          continue
        }
        code_line = code_line ch
        if (!in_test_mod) non_test_line = non_test_line ch
        else test_mod_line = test_mod_line ch
        i++
        continue
      }
      if (ch == "(") {
        if (brace_depth == 0 && paren_depth == 0 && bracket_depth == 0) root_line = root_line ch
        paren_depth++
        code_line = code_line ch
        if (!in_test_mod) non_test_line = non_test_line ch
        else test_mod_line = test_mod_line ch
        i++
        continue
      }
      if (ch == ")") {
        if (paren_depth > 0) paren_depth--
        code_line = code_line ch
        if (!in_test_mod) non_test_line = non_test_line ch
        else test_mod_line = test_mod_line ch
        i++
        continue
      }
      if (ch == "[") {
        bracket_depth++
        code_line = code_line ch
        if (!in_test_mod) non_test_line = non_test_line ch
        else test_mod_line = test_mod_line ch
        i++
        continue
      }
      if (ch == "]") {
        if (bracket_depth > 0) bracket_depth--
        if (in_preamble_attr && bracket_depth == 0) {
          if (cur_preamble_attr == "#![forbid(unsafe_code)]") has_forbid_unsafe = 1
          if (cur_preamble_attr == "#![deny(missing_docs)]") has_deny_missing_docs = 1
          in_preamble_attr = 0
          cur_preamble_attr = ""
        }
        code_line = code_line ch
        if (!in_test_mod) non_test_line = non_test_line ch
        else test_mod_line = test_mod_line ch
        i++
        continue
      }

      code_line = code_line ch
      if (!in_test_mod) non_test_line = non_test_line ch
      else test_mod_line = test_mod_line ch
      if (brace_depth == 0 && paren_depth == 0 && bracket_depth == 0) root_line = root_line ch
      i++
    }
    # In Rust, trailing backslash in a string literal is a line continuation,
    # not an escape of the first character on the next line.
    if (in_str) str_esc = 0
    code_all = code_all code_line "\n"
    non_test_code = non_test_code non_test_line "\n"
    test_mod_code = test_mod_code test_mod_line "\n"
    root_code = root_code root_line "\n"
  }
  END {
    if (aborted) exit 1
    if (block_depth != 0 || in_str || in_raw) {
      printf("verify-lang-next-compiler-demo: %s: unterminated comment or string literal\n", fname) > "/dev/stderr"
      exit 1
    }

    # Collapse whitespace for attribute/bypass checks on stripped code.
    compact = code_all
    gsub(/[[:space:]]+/, "", compact)

    if (!has_forbid_unsafe) {
      printf("verify-lang-next-compiler-demo: %s: missing exact crate-root preamble #![forbid(unsafe_code)]\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_deny_missing_docs) {
      printf("verify-lang-next-compiler-demo: %s: missing exact crate-root preamble #![deny(missing_docs)]\n", fname) > "/dev/stderr"
      exit 1
    }
    if (compact ~ /(allow|expect|warn)\([^)]*(unsafe_code|missing_docs|warnings)/) {
      printf("verify-lang-next-compiler-demo: %s: allow/expect/warn of unsafe_code, missing_docs, or warnings forbidden\n", fname) > "/dev/stderr"
      exit 1
    }
    if (compact ~ /(^|[^A-Za-z0-9_])doc\(/) {
      printf("verify-lang-next-compiler-demo: %s: #[doc(...)] attribute forbidden (use /// or //! doc comments)\n", fname) > "/dev/stderr"
      exit 1
    }
    if (code_all ~ /(^|[^A-Za-z0-9_])(include|include_str|include_bytes|macro_rules|cfg_attr|no_mangle|export_name|link_section|link_name|link_ordinal|extern|global_asm|naked_asm|asm)([^A-Za-z0-9_]|$)/ || compact ~ /#!?\[([^]]*[^A-Za-z0-9_])?(path=|link\()/) {
      printf("verify-lang-next-compiler-demo: %s: forbidden include/macro_rules/cfg_attr/FFI/asm/linker/#[path] directive\n", fname) > "/dev/stderr"
      exit 1
    }

    # Validate cfg and test strictly:
    # - Outside top-level `#[cfg(test)] mod tests { ... }`, NO standalone `cfg` or `test` token is allowed
    #   (blocking #[cfg(...)], cfg!(...), use core::cfg, #[test], and use core::prelude::*::test aliasing).
    # - Inside top-level `#[cfg(test)] mod tests { ... }`, only `#[cfg(unix)] #[test]` in src/main.rs is allowed.
    if (non_test_code ~ /(^|[^A-Za-z0-9_])cfg([^A-Za-z0-9_]|$)/) {
      printf("verify-lang-next-compiler-demo: %s: disallowed cfg token outside top-level #[cfg(test)] mod tests\n", fname) > "/dev/stderr"
      exit 1
    }
    if (non_test_code ~ /(^|[^A-Za-z0-9_])test([^A-Za-z0-9_]|$)/) {
      printf("verify-lang-next-compiler-demo: %s: disallowed test token outside top-level #[cfg(test)] mod tests\n", fname) > "/dev/stderr"
      exit 1
    }
    compact_test = test_mod_code
    gsub(/[[:space:]]+/, "", compact_test)
    if (fname == "src/main.rs") {
      gsub(/#\[cfg\(unix\)\]#\[test\]/, "#[test]", compact_test)
    }
    if (compact_test ~ /(^|[^A-Za-z0-9_])cfg\(/) {
      printf("verify-lang-next-compiler-demo: %s: disallowed cfg(...) attribute inside mod tests\n", fname) > "/dev/stderr"
      exit 1
    }

    # Reject any standalone `unsafe` keyword token in active code outside comments/strings.
    if (code_all ~ /(^|[^A-Za-z0-9_])unsafe([^A-Za-z0-9_]|$)/) {
      printf("verify-lang-next-compiler-demo: %s: unsafe keyword forbidden in active code\n", fname) > "/dev/stderr"
      exit 1
    }

    if (fname == "src/lib.rs") {
      if (root_code !~ /(^|\n)[[:space:]]*pub[[:space:]]+enum[[:space:]]+SurfaceForm[[:space:]]*\{/ ||
          root_code !~ /(^|\n)[[:space:]]*pub[[:space:]]+struct[[:space:]]+IntentIr[[:space:]]*\{/ ||
          root_code !~ /(^|\n)[[:space:]]*pub[[:space:]]+struct[[:space:]]+CompiledUnit[[:space:]]*\{/ ||
          root_code !~ /(^|\n)[[:space:]]*pub[[:space:]]+struct[[:space:]]+CompileError[[:space:]]*\{/ ||
          root_code !~ /(^|\n)[[:space:]]*pub[[:space:]]+enum[[:space:]]+RefusalCode[[:space:]]*\{/ ||
          root_code !~ /(^|\n)[[:space:]]*pub[[:space:]]+fn[[:space:]]+compile_intent[[:space:]]*\(/ ||
          root_code !~ /(^|\n)[[:space:]]*pub[[:space:]]+fn[[:space:]]+verify_all[[:space:]]*\(/ ||
          root_code !~ /(^|\n)[[:space:]]*pub[[:space:]]+const[[:space:]]+MAX_INPUT_BYTES[[:space:]]*:/ ||
          root_code !~ /(^|\n)[[:space:]]*pub[[:space:]]+const[[:space:]]+MAX_OUTPUT_BYTES[[:space:]]*:/) {
        printf("verify-lang-next-compiler-demo: %s: missing required crate-root public API symbols\n", fname) > "/dev/stderr"
        exit 1
      }
    } else if (fname == "src/main.rs") {
      if (root_code !~ /(^|\n)[[:space:]]*fn[[:space:]]+main[[:space:]]*\(/ ||
          non_test_code !~ /args_os[[:space:]]*\([[:space:]]*\)/ ||
          non_test_str !~ /(^|\n)--verify-all(\n|$)/ ||
          non_test_str !~ /(^|\n)--emit-rust(\n|$)/ ||
          non_test_str !~ /(^|\n)--help(\n|$)/) {
        printf("verify-lang-next-compiler-demo: %s: missing required non-test CLI handling\n", fname) > "/dev/stderr"
        exit 1
      }
    }
  }
  ' "$awk_file"
}

check_readme() {
  local file="$1"
  local awk_file=""
  awk_safe_path "$file" awk_file

  FNAME="README.md" awk '
  function fail(msg) {
    printf("verify-lang-next-compiler-demo: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    aborted = 0
    has_name = 0
    has_verify = 0
    has_emit = 0
    has_ambig = 0
    has_missing = 0
    has_side = 0
    has_unbounded = 0
    has_schema = 0
  }
  {
    line = $0
    sub(/\r$/, "", line)
    if (line ~ /[\000-\010\013-\037\177]/) fail("control character not allowed")
    if (line ~ /\302[\200-\237]|\330\234|\342\200[\213-\217\250-\256]|\342\201[\246-\251]|\357\273\277/) fail("C1/format/Bidi control character not allowed")
    if (index(line, "lang-next-compiler-demo") > 0) has_name = 1
    if (index(line, "--verify-all") > 0) has_verify = 1
    if (index(line, "--emit-rust") > 0) has_emit = 1
    if (index(line, "AMBIGUOUS_INTENT") > 0) has_ambig = 1
    if (index(line, "MISSING_CONTRACT") > 0) has_missing = 1
    if (index(line, "UNTRUSTED_SIDE_EFFECT") > 0) has_side = 1
    if (index(line, "UNBOUNDED_RESOURCE") > 0) has_unbounded = 1
    if (index(line, "SCHEMA_VIOLATION") > 0) has_schema = 1
  }
  END {
    if (aborted) exit 1
    if (!has_name || !has_verify || !has_emit || !has_ambig || !has_missing || !has_side || !has_unbounded || !has_schema) {
      printf("verify-lang-next-compiler-demo: %s: missing required documentation sections\n", fname) > "/dev/stderr"
      exit 1
    }
  }
  ' "$awk_file"
}

check_crate() {
  local raw_dir="$1"
  local dir=""
  local pkg_version=""
  reject_symlink_path "$raw_dir" "crate-dir" || return 1
  strip_trailing_slashes "$raw_dir" dir
  if [ ! -d "$dir" ] || [ -L "$dir" ]; then
    printf 'verify-lang-next-compiler-demo: crate directory missing or symlink: %q\n' "$dir" >&2
    return 1
  fi
  check_crate_layout "$dir" || return 1
  require_regular_nonempty_file "$dir" "Cargo.toml" || return 1
  require_regular_nonempty_file "$dir" "Cargo.lock" || return 1
  require_regular_nonempty_file "$dir" "README.md" || return 1
  require_regular_nonempty_file "$dir" "src/lib.rs" || return 1
  require_regular_nonempty_file "$dir" "src/main.rs" || return 1
  check_cargo_toml "${dir}/Cargo.toml" pkg_version || return 1
  check_cargo_lock "${dir}/Cargo.lock" "$pkg_version" || return 1
  check_rust_source "${dir}/src/lib.rs" "src/lib.rs" || return 1
  check_rust_source "${dir}/src/main.rs" "src/main.rs" || return 1
  check_readme "${dir}/README.md" || return 1
}

write_valid_fixture() {
  local dst="$1"
  mkdir -p -- "${dst}/src"
  cat > "${dst}/Cargo.toml" <<'EOF'
[package]
name = "lang-next-compiler-demo"
version = "0.1.0"
edition = "2021"
publish = false
description = "Fixture crate."

[workspace]

[dependencies]
EOF
  cat > "${dst}/Cargo.lock" <<'EOF'
version = 4

[[package]]
name = "lang-next-compiler-demo"
version = "0.1.0"
EOF
  cat > "${dst}/README.md" <<'EOF'
# lang-next-compiler-demo
CLI: --verify-all --emit-rust
Refusals: AMBIGUOUS_INTENT MISSING_CONTRACT UNTRUSTED_SIDE_EFFECT UNBOUNDED_RESOURCE SCHEMA_VIOLATION
EOF
  cat > "${dst}/src/lib.rs" <<'EOF'
#![forbid(unsafe_code)]
#![deny(missing_docs)]
pub const MAX_INPUT_BYTES: usize = 4096;
pub const MAX_OUTPUT_BYTES: usize = 8192;
pub enum SurfaceForm {}
pub enum RefusalCode {}
pub struct CompileError {}
pub struct IntentIr {}
pub struct CompiledUnit {}
pub fn compile_intent() {}
pub fn verify_all() {}
EOF
  cat > "${dst}/src/main.rs" <<'EOF'
#![forbid(unsafe_code)]
#![deny(missing_docs)]
fn main() {
    let _ = std::env::args_os();
    let _ = ("--verify-all", "--emit-rust", "--help");
}
EOF
}

check_crate_in_dir() {
  local workdir="$1"
  local rel_target="$2"
  (
    cd -L -- "$workdir" || exit 1
    check_crate "$rel_target"
  )
}

expect_fail() {
  local label="$1"
  local target="$2"
  if check_crate "$target" >/dev/null 2>&1; then
    printf 'verify-lang-next-compiler-demo: self-test FAIL (unexpectedly accepted): %s\n' "$label" >&2
    return 1
  fi
}

run_self_test() {
  make_work_dir TMPDIR_WORK || return 1
  local base="${TMPDIR_WORK}/valid"
  local case_dir=""

  write_valid_fixture "$base"
  check_crate "$base" || {
    printf 'verify-lang-next-compiler-demo: self-test FAIL: valid fixture rejected\n' >&2
    return 1
  }

  # Positive fixture: relative directory name starting with '-' and containing '='
  case_dir="${TMPDIR_WORK}/-dash=eq"
  cp -R -- "$base" "$case_dir"
  (
    cd -- "$TMPDIR_WORK" || exit 1
    check_crate "-dash=eq"
  ) || {
    printf 'verify-lang-next-compiler-demo: self-test FAIL: relative -dash=eq fixture rejected\n' >&2
    return 1
  }

  # Positive fixture: char/byte quote literals without any "//..." string
  case_dir="${TMPDIR_WORK}/char-quote-valid"
  cp -R -- "$base" "$case_dir"
  printf 'const _Q1: char = \x27"\x27;\nconst _Q2: u8 = b\x27"\x27;\n' >> "${case_dir}/src/lib.rs"
  check_crate "$case_dir" || {
    printf 'verify-lang-next-compiler-demo: self-test FAIL: valid char/byte quote literal rejected\n' >&2
    return 1
  }

  # 1. Anti-vacuity: empty directory and empty path
  case_dir="${TMPDIR_WORK}/empty-dir"
  mkdir -p -- "$case_dir"
  expect_fail "empty directory" "$case_dir"
  expect_fail "empty target path" ""

  # 2. Extra file in crate root and extra file in src/
  case_dir="${TMPDIR_WORK}/extra-root-file"
  cp -R -- "$base" "$case_dir"
  printf 'fn main() {}\n' > "${case_dir}/build.rs"
  expect_fail "unexpected build.rs in crate root" "$case_dir"

  case_dir="${TMPDIR_WORK}/extra-src-file"
  cp -R -- "$base" "$case_dir"
  printf 'pub fn extra() {}\n' > "${case_dir}/src/extra.rs"
  expect_fail "unexpected file in src/" "$case_dir"

  # 3. 0-byte file anti-vacuity
  case_dir="${TMPDIR_WORK}/empty-readme"
  cp -R -- "$base" "$case_dir"
  : > "${case_dir}/README.md"
  expect_fail "0-byte README.md" "$case_dir"

  # 4. Cargo.toml violations: dep, dev-deps, non-empty workspace, publish=true, unterminated string
  case_dir="${TMPDIR_WORK}/third-party-dep"
  cp -R -- "$base" "$case_dir"
  printf 'serde = "1"\n' >> "${case_dir}/Cargo.toml"
  expect_fail "third-party dependency in Cargo.toml" "$case_dir"

  case_dir="${TMPDIR_WORK}/dev-deps"
  cp -R -- "$base" "$case_dir"
  printf '\n[dev-dependencies]\n' >> "${case_dir}/Cargo.toml"
  expect_fail "disallowed [dev-dependencies] section" "$case_dir"

  case_dir="${TMPDIR_WORK}/unterminated-desc"
  cp -R -- "$base" "$case_dir"
  sed 's/description = "Fixture crate\."/description = "ok\\"/' "${case_dir}/Cargo.toml" > "${case_dir}/Cargo.toml.tmp"
  mv -- "${case_dir}/Cargo.toml.tmp" "${case_dir}/Cargo.toml"
  expect_fail "unterminated description string in Cargo.toml" "$case_dir"

  case_dir="${TMPDIR_WORK}/non-empty-workspace"
  cp -R -- "$base" "$case_dir"
  awk '{ print; if ($0 == "[workspace]") print "members = [\".\"]" }' "${case_dir}/Cargo.toml" > "${case_dir}/Cargo.toml.tmp"
  mv -- "${case_dir}/Cargo.toml.tmp" "${case_dir}/Cargo.toml"
  expect_fail "non-empty [workspace] in Cargo.toml" "$case_dir"

  case_dir="${TMPDIR_WORK}/publish-true"
  cp -R -- "$base" "$case_dir"
  sed 's/publish = false/publish = true/' "${case_dir}/Cargo.toml" > "${case_dir}/Cargo.toml.tmp"
  mv -- "${case_dir}/Cargo.toml.tmp" "${case_dir}/Cargo.toml"
  expect_fail "publish = true in Cargo.toml" "$case_dir"

  # 5. Cargo.lock violations: extra package and version mismatch
  case_dir="${TMPDIR_WORK}/extra-lock-pkg"
  cp -R -- "$base" "$case_dir"
  printf '\n[[package]]\nname = "evil"\nversion = "0.1.0"\n' >> "${case_dir}/Cargo.lock"
  expect_fail "extra package in Cargo.lock" "$case_dir"

  case_dir="${TMPDIR_WORK}/version-mismatch"
  cp -R -- "$base" "$case_dir"
  sed 's/0\.1\.0/0.2.0/' "${case_dir}/Cargo.lock" > "${case_dir}/Cargo.lock.tmp"
  mv -- "${case_dir}/Cargo.lock.tmp" "${case_dir}/Cargo.lock"
  expect_fail "Cargo.lock version mismatch" "$case_dir"

  # 6. Commented-out #![forbid(unsafe_code)], inline unsafe, spaced allow/expect
  case_dir="${TMPDIR_WORK}/commented-forbid"
  cp -R -- "$base" "$case_dir"
  sed 's/#!\[forbid(unsafe_code)\]/\/* #![forbid(unsafe_code)] *\//' "${case_dir}/src/lib.rs" > "${case_dir}/src/lib.rs.tmp"
  mv -- "${case_dir}/src/lib.rs.tmp" "${case_dir}/src/lib.rs"
  expect_fail "commented-out #![forbid(unsafe_code)]" "$case_dir"

  case_dir="${TMPDIR_WORK}/inline-unsafe"
  cp -R -- "$base" "$case_dir"
  printf 'fn bad() { let _ = unsafe { 1 }; }\n' >> "${case_dir}/src/lib.rs"
  expect_fail "inline unsafe block" "$case_dir"

  case_dir="${TMPDIR_WORK}/spaced-allow"
  cp -R -- "$base" "$case_dir"
  printf '#[ allow(unsafe_code) ]\nfn bad() {}\n' >> "${case_dir}/src/lib.rs"
  expect_fail "spaced #[ allow(unsafe_code) ]" "$case_dir"

  case_dir="${TMPDIR_WORK}/expect-docs"
  cp -R -- "$base" "$case_dir"
  printf '#[expect(missing_docs)]\nfn bad() {}\n' >> "${case_dir}/src/lib.rs"
  expect_fail "#[expect(missing_docs)]" "$case_dir"

  case_dir="${TMPDIR_WORK}/warn-docs"
  cp -R -- "$base" "$case_dir"
  printf '#![warn(missing_docs)]\n' >> "${case_dir}/src/lib.rs"
  expect_fail "#![warn(missing_docs)] downgrade" "$case_dir"

  case_dir="${TMPDIR_WORK}/submod-attrs"
  cp -R -- "$base" "$case_dir"
  cat > "${case_dir}/src/lib.rs" <<'EOF'
mod dummy {
    #![forbid(unsafe_code)]
    #![deny(missing_docs)]
}
pub const MAX_INPUT_BYTES: usize = 4096;
pub const MAX_OUTPUT_BYTES: usize = 8192;
pub enum SurfaceForm {}
pub enum RefusalCode {}
pub struct CompileError {}
pub struct IntentIr {}
pub struct CompiledUnit {}
pub fn compile_intent() {}
pub fn verify_all() {}
EOF
  expect_fail "submodule-scoped inner attributes" "$case_dir"

  case_dir="${TMPDIR_WORK}/include-macro"
  cp -R -- "$base" "$case_dir"
  printf 'include!("../outside.rs");\n' >> "${case_dir}/src/lib.rs"
  expect_fail "include!() external file inclusion" "$case_dir"

  case_dir="${TMPDIR_WORK}/path-attr"
  cp -R -- "$base" "$case_dir"
  printf '#[path = "../outside.rs"] mod outside;\n' >> "${case_dir}/src/lib.rs"
  expect_fail "#[path = ...] external module" "$case_dir"

  case_dir="${TMPDIR_WORK}/char-quote-unsafe"
  cp -R -- "$base" "$case_dir"
  printf 'fn bad() { let _ = \x27"\x27; let _ = unsafe { 1 }; let _ = "///"; }\n' >> "${case_dir}/src/lib.rs"
  expect_fail "char literal quote desync hiding unsafe" "$case_dir"

  case_dir="${TMPDIR_WORK}/backslash-eol-unsafe"
  cp -R -- "$base" "$case_dir"
  printf 'const _S: &str = "hello \\\n"; fn bad() { let _ = unsafe { 1 }; } const _C: &str = "\\"";\n' >> "${case_dir}/src/lib.rs"
  expect_fail "backslash-newline continuation desync hiding unsafe" "$case_dir"

  case_dir="${TMPDIR_WORK}/raw-cstring-unsafe"
  cp -R -- "$base" "$case_dir"
  printf 'const _A: &core::ffi::CStr = cr#"\\"#; fn bad() { let _ = unsafe { 1 }; }\n' >> "${case_dir}/src/lib.rs"
  expect_fail "raw C-string literal desync hiding unsafe" "$case_dir"

  case_dir="${TMPDIR_WORK}/utf8-char-unsafe"
  cp -R -- "$base" "$case_dir"
  printf 'fn bad() { let _ = (\x27\303\251\x27,\x27"\x27); let _ = unsafe { 42 }; let _ = (\x27\303\251\x27,\x27"\x27); }\n' >> "${case_dir}/src/lib.rs"
  expect_fail "multibyte UTF-8 char literal desync hiding unsafe" "$case_dir"

  case_dir="${TMPDIR_WORK}/stringify-attrs"
  cp -R -- "$base" "$case_dir"
  cat > "${case_dir}/src/lib.rs" <<'EOF'
const _: &str = stringify!(#![forbid(unsafe_code)] #![deny(missing_docs)]);
pub const MAX_INPUT_BYTES: usize = 4096;
pub const MAX_OUTPUT_BYTES: usize = 8192;
pub enum SurfaceForm {}
pub enum RefusalCode {}
pub struct CompileError {}
pub struct IntentIr {}
pub struct CompiledUnit {}
pub fn compile_intent() {}
pub fn verify_all() {}
EOF
  expect_fail "stringify!() spoofing crate-root attributes" "$case_dir"

  case_dir="${TMPDIR_WORK}/include-bracket"
  cp -R -- "$base" "$case_dir"
  printf 'include!["../outside.rs"];\n' >> "${case_dir}/src/lib.rs"
  expect_fail "include![] bracket delimiter" "$case_dir"

  case_dir="${TMPDIR_WORK}/include-brace"
  cp -R -- "$base" "$case_dir"
  printf 'include!{"../outside.rs"}\n' >> "${case_dir}/src/lib.rs"
  expect_fail "include!{} brace delimiter" "$case_dir"

  case_dir="${TMPDIR_WORK}/cfg-attr-path"
  cp -R -- "$base" "$case_dir"
  printf '#[cfg_attr(all(), path = "../outside.rs")] mod evil;\n' >> "${case_dir}/src/lib.rs"
  expect_fail "#[cfg_attr(..., path = ...)] external module" "$case_dir"

  case_dir="${TMPDIR_WORK}/inert-cfg-attr-preamble"
  cp -R -- "$base" "$case_dir"
  cat > "${case_dir}/src/lib.rs" <<'EOF'
#![cfg_attr(any(), dummy(#![forbid(unsafe_code)] #![deny(missing_docs)]))]
pub const MAX_INPUT_BYTES: usize = 4096;
pub const MAX_OUTPUT_BYTES: usize = 8192;
pub enum SurfaceForm {}
pub enum RefusalCode {}
pub struct CompileError {}
pub struct IntentIr {}
pub struct CompiledUnit {}
pub fn compile_intent() {}
pub fn verify_all() {}
EOF
  expect_fail "inert #![cfg_attr(any(), ...)] spoofing preamble attrs" "$case_dir"

  case_dir="${TMPDIR_WORK}/include-alias"
  cp -R -- "$base" "$case_dir"
  printf 'use core::include as inc;\ninc!("../outside.rs");\n' >> "${case_dir}/src/lib.rs"
  expect_fail "use core::include alias bypass" "$case_dir"

  case_dir="${TMPDIR_WORK}/macro-rules-bypass"
  cp -R -- "$base" "$case_dir"
  cat >> "${case_dir}/src/lib.rs" <<'EOF'
macro_rules! hush { ($a:ident) => { #[$a(missing_docs)] pub fn undoc() {} } }
hush!(allow);
EOF
  expect_fail "macro_rules! token substitution bypass" "$case_dir"

  case_dir="${TMPDIR_WORK}/cfg-any-api"
  cp -R -- "$base" "$case_dir"
  sed 's/pub fn verify_all() {}/#[cfg(any())]\npub fn verify_all() {}/' "${case_dir}/src/lib.rs" > "${case_dir}/src/lib.rs.tmp"
  mv -- "${case_dir}/src/lib.rs.tmp" "${case_dir}/src/lib.rs"
  expect_fail "#[cfg(any())] disabling public API symbol" "$case_dir"

  case_dir="${TMPDIR_WORK}/spaced-cfg-any"
  cp -R -- "$base" "$case_dir"
  sed 's/pub fn verify_all() {}/# [cfg(any())]\npub fn verify_all() {}/' "${case_dir}/src/lib.rs" > "${case_dir}/src/lib.rs.tmp"
  mv -- "${case_dir}/src/lib.rs.tmp" "${case_dir}/src/lib.rs"
  expect_fail "whitespace-separated # [cfg(any())]" "$case_dir"

  case_dir="${TMPDIR_WORK}/inner-spaced-cfg-any"
  cp -R -- "$base" "$case_dir"
  sed 's/#!\[deny(missing_docs)\]/#![deny(missing_docs)]\n# ! [cfg(any())]/' "${case_dir}/src/lib.rs" > "${case_dir}/src/lib.rs.tmp"
  mv -- "${case_dir}/src/lib.rs.tmp" "${case_dir}/src/lib.rs"
  expect_fail "inner # ! [cfg(any())] disabling crate" "$case_dir"

  case_dir="${TMPDIR_WORK}/cfg-test-on-api"
  cp -R -- "$base" "$case_dir"
  sed 's/pub fn verify_all() {}/#[cfg(test)]\npub fn verify_all() {}/' "${case_dir}/src/lib.rs" > "${case_dir}/src/lib.rs.tmp"
  mv -- "${case_dir}/src/lib.rs.tmp" "${case_dir}/src/lib.rs"
  expect_fail "#[cfg(test)] on public API symbol" "$case_dir"

  case_dir="${TMPDIR_WORK}/bracket-cfg-any"
  cp -R -- "$base" "$case_dir"
  printf 'const _A: [u8; 0] = [ #[cfg(any())] 1 ];\n' >> "${case_dir}/src/lib.rs"
  expect_fail "bracket-nested #[cfg(any())]" "$case_dir"

  case_dir="${TMPDIR_WORK}/export-name-attr"
  cp -R -- "$base" "$case_dir"
  printf '#[export_name = "malloc"] pub extern "C" fn bad() {}\n' >> "${case_dir}/src/lib.rs"
  expect_fail "#[export_name = ...] unsafe-equivalent attribute" "$case_dir"

  case_dir="${TMPDIR_WORK}/doc-hidden-attr"
  cp -R -- "$base" "$case_dir"
  printf '#[doc(hidden)] pub fn hidden() {}\n' >> "${case_dir}/src/lib.rs"
  expect_fail "#[doc(hidden)] bypassing missing_docs" "$case_dir"

  case_dir="${TMPDIR_WORK}/doc-hidden-comma"
  cp -R -- "$base" "$case_dir"
  printf '#[doc(alias = "x", hidden,)] pub fn hidden() {}\n' >> "${case_dir}/src/lib.rs"
  expect_fail "#[doc(alias = ..., hidden,)] bypassing missing_docs" "$case_dir"

  case_dir="${TMPDIR_WORK}/doc-r-hidden"
  cp -R -- "$base" "$case_dir"
  printf '#[doc(r#hidden)] pub fn hidden() {}\n' >> "${case_dir}/src/lib.rs"
  expect_fail "#[doc(r#hidden)] bypassing missing_docs" "$case_dir"

  case_dir="${TMPDIR_WORK}/doc-nested-hidden"
  cp -R -- "$base" "$case_dir"
  printf '#![doc(test(no_crate_inject), hidden)]\n' >> "${case_dir}/src/lib.rs"
  expect_fail "#![doc(test(...), hidden)] nested paren bypass" "$case_dir"

  case_dir="${TMPDIR_WORK}/doc-bracket-hidden"
  cp -R -- "$base" "$case_dir"
  printf '#[doc(alias = "x", custom = [1], hidden)] pub fn undoc() {}\n' >> "${case_dir}/src/lib.rs"
  expect_fail "#[doc(..., custom = [1], hidden)] bracket bypass" "$case_dir"

  case_dir="${TMPDIR_WORK}/test-attr-alias-main"
  cp -R -- "$base" "$case_dir"
  cat > "${case_dir}/src/main.rs" <<'EOF'
#![forbid(unsafe_code)]
#![deny(missing_docs)]
use core::prelude::v1::test as my_t;
fn main() {}
#[my_t]
fn spoof() {
    let _ = std::env::args_os();
    let _ = ("--verify-all", "--emit-rust", "--help");
}
EOF
  expect_fail "use core::prelude::v1::test alias bypassing top-level #[test]" "$case_dir"

  case_dir="${TMPDIR_WORK}/cfg-macro-main"
  cp -R -- "$base" "$case_dir"
  cat > "${case_dir}/src/main.rs" <<'EOF'
#![forbid(unsafe_code)]
#![deny(missing_docs)]
fn main() {
    if cfg!(any()) {
        let _ = std::env::args_os();
        let _ = ("--verify-all", "--emit-rust", "--help");
    }
}
EOF
  expect_fail "cfg!(any()) dead CLI block in src/main.rs" "$case_dir"

  case_dir="${TMPDIR_WORK}/extern-link-ffi"
  cp -R -- "$base" "$case_dir"
  printf '#[link(name = "c")] extern "C" {}\n' >> "${case_dir}/src/lib.rs"
  expect_fail "extern/link FFI block" "$case_dir"

  case_dir="${TMPDIR_WORK}/global-asm"
  cp -R -- "$base" "$case_dir"
  printf 'core::arch::global_asm!("nop");\n' >> "${case_dir}/src/lib.rs"
  expect_fail "global_asm! inline assembly" "$case_dir"

  case_dir="${TMPDIR_WORK}/cli-in-tests-only"
  cp -R -- "$base" "$case_dir"
  cat > "${case_dir}/src/main.rs" <<'EOF'
#![forbid(unsafe_code)]
#![deny(missing_docs)]
fn main() {}
#[cfg(test)]
mod tests {
    #[test]
    fn fake() {
        let _ = std::env::args_os();
        let _ = ("--verify-all", "--emit-rust", "--help");
    }
}
EOF
  expect_fail "src/main.rs CLI checks satisfied only inside #[cfg(test)] mod tests" "$case_dir"

  case_dir="${TMPDIR_WORK}/nested-cfg-test-in-main"
  cp -R -- "$base" "$case_dir"
  cat > "${case_dir}/src/main.rs" <<'EOF'
#![forbid(unsafe_code)]
#![deny(missing_docs)]
fn main() {
    #[cfg(test)]
    mod tests {
        fn fake() {
            let _ = std::env::args_os();
            let _ = ("--verify-all", "--emit-rust", "--help");
        }
    }
}
EOF
  expect_fail "nested #[cfg(test)] mod tests inside fn main()" "$case_dir"

  case_dir="${TMPDIR_WORK}/top-level-test-main"
  cp -R -- "$base" "$case_dir"
  cat > "${case_dir}/src/main.rs" <<'EOF'
#![forbid(unsafe_code)]
#![deny(missing_docs)]
fn main() {}
#[test]
fn fake_cli() {
    let _ = std::env::args_os();
    let _ = ("--verify-all", "--emit-rust", "--help");
}
EOF
  expect_fail "top-level #[test] spoofing src/main.rs CLI" "$case_dir"

  case_dir="${TMPDIR_WORK}/top-level-test-lib"
  cp -R -- "$base" "$case_dir"
  sed 's/pub fn verify_all() {}/#[test]\npub fn verify_all() {}/' "${case_dir}/src/lib.rs" > "${case_dir}/src/lib.rs.tmp"
  mv -- "${case_dir}/src/lib.rs.tmp" "${case_dir}/src/lib.rs"
  expect_fail "top-level #[test] on public API item in src/lib.rs" "$case_dir"

  # Symlinked CWD with ./ and relative child path must fail closed
  case_dir="${TMPDIR_WORK}/sym-cwd-crate"
  ln -sfn -- "$base" "$case_dir"
  if check_crate_in_dir "$case_dir" "./" >/dev/null 2>&1; then
    printf 'verify-lang-next-compiler-demo: self-test FAIL (unexpectedly accepted): symlinked CWD ./\n' >&2
    return 1
  fi
  case_dir="${TMPDIR_WORK}/sym-cwd-parent"
  ln -sfn -- "$TMPDIR_WORK" "$case_dir"
  if check_crate_in_dir "$case_dir" "valid" >/dev/null 2>&1; then
    printf 'verify-lang-next-compiler-demo: self-test FAIL (unexpectedly accepted): symlinked CWD relative child\n' >&2
    return 1
  fi

  # 7. Missing #![deny(missing_docs)] and commented-out CLI flags in main.rs
  case_dir="${TMPDIR_WORK}/no-deny-docs"
  cp -R -- "$base" "$case_dir"
  grep -v 'deny(missing_docs)' "${case_dir}/src/main.rs" > "${case_dir}/src/main.rs.tmp"
  mv -- "${case_dir}/src/main.rs.tmp" "${case_dir}/src/main.rs"
  expect_fail "missing #![deny(missing_docs)]" "$case_dir"

  case_dir="${TMPDIR_WORK}/commented-cli"
  cp -R -- "$base" "$case_dir"
  cat > "${case_dir}/src/main.rs" <<'EOF'
#![forbid(unsafe_code)]
#![deny(missing_docs)]
// args_os() "--verify-all" "--emit-rust" "--help"
fn main() {}
EOF
  expect_fail "commented-out CLI handling in src/main.rs" "$case_dir"

  # 8. Bidi control character injection in src/lib.rs
  case_dir="${TMPDIR_WORK}/bidi-char"
  cp -R -- "$base" "$case_dir"
  printf '// \342\200\256evil\n' >> "${case_dir}/src/lib.rs"
  expect_fail "Bidi control character in src/lib.rs" "$case_dir"

  # 9. Symlinked README.md, symlinked crate root, and .. path traversal
  case_dir="${TMPDIR_WORK}/symlink-readme"
  cp -R -- "$base" "$case_dir"
  rm -f -- "${case_dir}/README.md"
  ln -sfn -- "${base}/README.md" "${case_dir}/README.md"
  expect_fail "symlinked README.md" "$case_dir"

  case_dir="${TMPDIR_WORK}/symlink-root"
  ln -sfn -- "$base" "$case_dir"
  expect_fail "symlinked crate root" "$case_dir"

  expect_fail "parent traversal (..)" "${base}/../valid"

  # 10. Missing required public API symbol and incomplete README
  case_dir="${TMPDIR_WORK}/missing-symbol"
  cp -R -- "$base" "$case_dir"
  grep -v 'pub fn verify_all' "${case_dir}/src/lib.rs" > "${case_dir}/src/lib.rs.tmp"
  mv -- "${case_dir}/src/lib.rs.tmp" "${case_dir}/src/lib.rs"
  expect_fail "missing verify_all symbol" "$case_dir"

  case_dir="${TMPDIR_WORK}/incomplete-readme"
  cp -R -- "$base" "$case_dir"
  printf '# lang-next-compiler-demo\n--verify-all --emit-rust\n' > "${case_dir}/README.md"
  expect_fail "README missing refusal taxonomy" "$case_dir"

  printf 'verify-lang-next-compiler-demo: self-test PASS (60 negative + 3 positive fixtures)\n'
}

main() {
  if [ "$#" -lt 1 ]; then
    usage
  fi
  case "$1" in
    --self-test)
      if [ "$#" -ne 1 ]; then
        usage
      fi
      run_self_test
      ;;
    --check)
      shift
      if [ "${1:-}" = "--" ]; then
        shift
      fi
      if [ "$#" -gt 1 ]; then
        usage
      fi
      local target=""
      if [ "$#" -eq 0 ]; then
        target="examples/lang-next-compiler-demo"
      else
        target="$1"
      fi
      check_crate "$target"
      printf 'verify-lang-next-compiler-demo: check PASS (%q)\n' "$target"
      ;;
    *)
      usage
      ;;
  esac
}

main "$@"
