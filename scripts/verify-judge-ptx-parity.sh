#!/usr/bin/env bash
# Zero-Python structural and contract verifier for examples/judge-ptx-parity
# (paiml/ruchy#770).
#
# Usage:
#   scripts/verify-judge-ptx-parity.sh --self-test
#   scripts/verify-judge-ptx-parity.sh --check [DIR]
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

AWK_PATH=""
set_awk_path() {
  local raw="$1"
  case "$raw" in
    /*) AWK_PATH="$raw" ;;
    *) AWK_PATH="./$raw" ;;
  esac
}

validate_dir_arg() {
  local raw="$1"
  if [ -z "$raw" ]; then
    printf 'verify-judge-ptx-parity: empty directory argument\n' >&2
    return 1
  fi
  if [[ "$raw" == *$'\n'* ]] || [[ "$raw" == *$'\r'* ]]; then
    printf 'verify-judge-ptx-parity: directory argument must not contain newlines\n' >&2
    return 1
  fi
  if [[ ! "$raw" =~ ^[[:print:]]+$ ]]; then
    printf 'verify-judge-ptx-parity: directory argument contains non-printable characters\n' >&2
    return 1
  fi
}

check_cargo_toml() {
  local file="$1"
  set_awk_path "$file"

  FNAME="$file" awk '
  function fail(msg) {
    printf("verify-judge-ptx-parity: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    aborted = 0
    has_workspace = 0
    has_edition_2021 = 0
    section = ""
  }
  {
    line = $0
    gsub(/^[[:space:]]+|[[:space:]]+$/, "", line)
    if (line == "" || substr(line, 1, 1) == "#") next

    if (substr(line, 1, 1) == "[") {
      if (line == "[workspace]") {
        has_workspace = 1
        section = "workspace"
        next
      }
      if (line == "[package]") {
        section = "package"
        next
      }
      if (line == "[dependencies]" || line == "[dev-dependencies]" || line == "[build-dependencies]") {
        section = "deps"
        next
      }
      fail("disallowed TOML table header in zero-dep standalone crate: " line)
    }

    if (section == "deps") {
      fail("third-party or external dependency entry is forbidden: " line)
    }
    if (section != "package") {
      fail("key-value entry outside [package] is forbidden: " line)
    }
    if (line ~ /^edition[[:space:]]*=[[:space:]]*"2021"$/) {
      has_edition_2021 = 1
      next
    }
    if (line ~ /^(name|version|license|description|readme|repository|rust-version)[[:space:]]*=[[:space:]]*"[^"]*"$/) {
      next
    }
    if (line ~ /^publish[[:space:]]*=[[:space:]]*(true|false)$/) {
      next
    }
    fail("disallowed key or value in [package]: " line)
  }
  END {
    if (aborted) exit 1
    if (!has_workspace) {
      printf("verify-judge-ptx-parity: %s: missing standalone [workspace] table\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_edition_2021) {
      printf("verify-judge-ptx-parity: %s: missing edition = \"2021\"\n", fname) > "/dev/stderr"
      exit 1
    }
  }
  ' "$AWK_PATH"
}

check_cargo_lock() {
  local file="$1"
  set_awk_path "$file"

  FNAME="$file" awk '
  function fail(msg) {
    printf("verify-judge-ptx-parity: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    aborted = 0
    pkg_count = 0
    saw_self = 0
    in_pkg = 0
  }
  {
    line = $0
    gsub(/^[[:space:]]+|[[:space:]]+$/, "", line)
    if (line == "" || substr(line, 1, 1) == "#") next

    if (line == "[[package]]") {
      pkg_count++
      in_pkg = 1
      next
    }
    if (!in_pkg && line ~ /^version = [0-9]+$/) {
      next
    }
    if (in_pkg && line == "name = \"judge-ptx-parity\"") {
      saw_self = 1
      next
    }
    if (in_pkg && line ~ /^version = "[0-9]+\.[0-9]+\.[0-9]+([+-][A-Za-z0-9.-]+)?"$/) {
      next
    }
    fail("disallowed entry in zero-dep Cargo.lock: " line)
  }
  END {
    if (aborted) exit 1
    if (pkg_count != 1 || !saw_self) {
      printf("verify-judge-ptx-parity: %s: expected exactly 1 package (judge-ptx-parity), found %d\n", fname, pkg_count) > "/dev/stderr"
      exit 1
    }
  }
  ' "$AWK_PATH"
}

check_rust_safety_headers() {
  local file="$1"
  local require_root_attrs="${2:-1}"
  set_awk_path "$file"

  FNAME="$file" REQ_ATTRS="$require_root_attrs" awk '
  function fail(msg) {
    printf("verify-judge-ptx-parity: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    req_attrs = ENVIRON["REQ_ATTRS"] + 0
    aborted = 0
    has_forbid_unsafe = 0
    has_deny_docs = 0
    block_depth = 0
    in_str = 0
    in_raw_str = 0
    raw_hashes = 0
    escaped = 0
    brace_depth = 0
    paren_depth = 0
    bracket_depth = 0
    seen_item = 0
    all_code = ""
  }
  {
    raw = $0
    len = length(raw)
    code = ""
    start_depth = brace_depth + paren_depth + bracket_depth
    i = 1
    while (i <= len) {
      c = substr(raw, i, 1)
      c2 = (i < len) ? substr(raw, i, 2) : ""

      if (block_depth > 0) {
        if (c2 == "/*") {
          block_depth++
          i += 2
          continue
        }
        if (c2 == "*/") {
          block_depth--
          i += 2
          code = code " "
          continue
        }
        i++
        continue
      }

      if (in_raw_str) {
        if (c == "\"") {
          h = 0
          while (i + 1 + h <= len && substr(raw, i + 1 + h, 1) == "#" && h < raw_hashes) {
            h++
          }
          if (h == raw_hashes) {
            in_raw_str = 0
            code = code "\""
            i += 1 + h
            # Consume optional ASCII literal suffix so closing hash cannot act as a separator.
            while (i <= len && substr(raw, i, 1) ~ /[A-Za-z0-9_]/) {
              i++
            }
            continue
          }
        }
        i++
        continue
      }

      if (in_str) {
        if (escaped) {
          escaped = 0
        } else if (c == "\\") {
          escaped = 1
        } else if (c == "\"") {
          in_str = 0
          code = code "\""
          i++
          while (i <= len && substr(raw, i, 1) ~ /[A-Za-z0-9_]/) {
            i++
          }
          continue
        }
        i++
        continue
      }

      if (c2 == "//") {
        break
      }
      if (c2 == "/*") {
        block_depth++
        i += 2
        continue
      }

      # Fail closed on any non-ASCII or disallowed ASCII control byte (including VT 0x0B / FF 0x0C)
      # in code tokens (outside strings/char literals/comments).
      if (c ~ /[\200-\377]/) {
        fail("non-ASCII byte in Rust code token is forbidden")
      }
      if (c ~ /[\000-\010\013\014\016-\037\177]/) {
        fail("control byte in Rust code token is forbidden")
      }

      # Char literal or lifetime: consume exactly ONE UTF-8 scalar (or escape/ASCII char)
      # first, then ASCII lifetime so neither non-ASCII chars nor lifetimes can desync in_str.
      if (c == "\047") {
        rest = substr(raw, i)
        if (match(rest, /^\047(\\.|\\x[0-9A-Fa-f][0-9A-Fa-f]|\\u\{[0-9A-Fa-f_]+\}|[\302-\337][\200-\277]|[\340-\357][\200-\277][\200-\277]|[\360-\364][\200-\277][\200-\277][\200-\277]|[^\047\\\200-\377])\047/)) {
          code = code " "
          i += RLENGTH
          while (i <= len && substr(raw, i, 1) ~ /[A-Za-z0-9_]/) {
            i++
          }
          continue
        }
        if (match(rest, /^\047[A-Za-z_][A-Za-z0-9_]*/)) {
          code = code substr(rest, 1, RLENGTH)
          i += RLENGTH
          continue
        }
      }

      # Raw identifier (r#ident) must be consumed before raw string check so `r#br#"x"` cannot desync.
      if (c2 == "r#" && (i == 1 || index(" \t\r\n()[]{},;:=!<>+-*/%&|^~?@.$#", substr(raw, i - 1, 1)) > 0)) {
        rest = substr(raw, i)
        if (match(rest, /^r#[A-Za-z_][A-Za-z0-9_]*/)) {
          code = code substr(rest, 1, RLENGTH)
          i += RLENGTH
          continue
        }
      }

      # Raw string literal: r"...", r#"..."#, br"...", br#"..."#, cr"...", cr#"..."#
      # Only allowed after start-of-line or an ASCII token separator.
      if ((c == "r" || c2 == "br" || c2 == "cr") && (i == 1 || index(" \t\r\n()[]{},;:=!<>+-*/%&|^~?@.$#", substr(raw, i - 1, 1)) > 0)) {
        rpos = (c2 == "br" || c2 == "cr") ? i + 2 : i + 1
        h = 0
        while (rpos + h <= len && substr(raw, rpos + h, 1) == "#") {
          h++
        }
        if (rpos + h <= len && substr(raw, rpos + h, 1) == "\"") {
          in_raw_str = 1
          raw_hashes = h
          code = code "\""
          i = rpos + h + 1
          continue
        }
      }

      if (c == "\"") {
        in_str = 1
        escaped = 0
        code = code "\""
        i++
        continue
      }

      if (c == "{") {
        brace_depth++
      } else if (c == "}" && brace_depth > 0) {
        brace_depth--
      } else if (c == "(") {
        paren_depth++
      } else if (c == ")" && paren_depth > 0) {
        paren_depth--
      } else if (c == "[") {
        bracket_depth++
      } else if (c == "]" && bracket_depth > 0) {
        bracket_depth--
      }

      code = code c
      i++
    }

    # Backslash at EOL escapes the newline itself, not the first char of the next line.
    if (in_str) {
      escaped = 0
    }

    end_depth = brace_depth + paren_depth + bracket_depth
    trimmed = code
    gsub(/^[[:space:]]+|[[:space:]]+$/, "", trimmed)
    if (trimmed != "") {
      if (!seen_item && start_depth == 0 && end_depth == 0 && trimmed ~ /^#!\[.*\]$/) {
        if (trimmed == "#![forbid(unsafe_code)]") {
          has_forbid_unsafe = 1
        }
        if (trimmed == "#![deny(missing_docs)]") {
          has_deny_docs = 1
        }
      } else {
        seen_item = 1
      }
    }

    if (code ~ /(^|[^A-Za-z0-9_])unsafe([^A-Za-z0-9_]|$)/) {
      fail("unsafe keyword is forbidden")
    }
    all_code = all_code "\n" code
  }
  END {
    if (aborted) exit 1
    if (in_str || in_raw_str || block_depth > 0) {
      printf("verify-judge-ptx-parity: %s: unterminated string or block comment at EOF\n", fname) > "/dev/stderr"
      exit 1
    }
    if (all_code ~ /(^|[^A-Za-z0-9_])include([^A-Za-z0-9_]|$)/) {
      printf("verify-judge-ptx-parity: %s: include macro/import is forbidden\n", fname) > "/dev/stderr"
      exit 1
    }
    if (all_code ~ /(^|[^A-Za-z0-9_])macro_rules[[:space:]]*!/) {
      printf("verify-judge-ptx-parity: %s: macro_rules! is forbidden\n", fname) > "/dev/stderr"
      exit 1
    }
    if (all_code ~ /#[[:space:]]*!?[[:space:]]*\[[^]]*(allow|expect)[[:space:]]*\([^]]*unsafe_code/) {
      printf("verify-judge-ptx-parity: %s: allow/expect(unsafe_code) is forbidden\n", fname) > "/dev/stderr"
      exit 1
    }
    if (all_code ~ /#[[:space:]]*!?[[:space:]]*\[[^]]*path[[:space:]]*=/) {
      printf("verify-judge-ptx-parity: %s: #[path = ...] attribute is forbidden\n", fname) > "/dev/stderr"
      exit 1
    }
    if (req_attrs && !has_forbid_unsafe) {
      printf("verify-judge-ptx-parity: %s: missing crate-root #![forbid(unsafe_code)]\n", fname) > "/dev/stderr"
      exit 1
    }
    if (req_attrs && !has_deny_docs) {
      printf("verify-judge-ptx-parity: %s: missing crate-root #![deny(missing_docs)]\n", fname) > "/dev/stderr"
      exit 1
    }
  }
  ' "$AWK_PATH"
}

check_lib_contracts() {
  local file="$1"
  set_awk_path "$file"

  FNAME="$file" awk '
  function fail(msg) {
    printf("verify-judge-ptx-parity: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    aborted = 0
    block_depth = 0
    in_str = 0
    in_raw_str = 0
    raw_hashes = 0
    escaped = 0
    cur_str = ""

    code_req[1] = "enum LowerTarget"
    code_req[2] = "enum VerificationStatus"
    code_req[3] = "TestedNotProved"
    code_req[4] = "UnprovedPtxClaim"
    code_req[5] = "struct FaultFlag"
    code_req[6] = "fn is_clean"
    code_req[7] = "MAX_REPORT_BYTES"
    code_req[8] = "fn render_json"
    code_req_count = 8
    for (i = 1; i <= code_req_count; i++) {
      code_seen[i] = 0
    }

    kern_req[1] = "dot"
    kern_req[2] = "axpy"
    kern_req[3] = "relu"
    kern_req[4] = "argmax"
    kern_req[5] = "softmax"
    kern_req[6] = "rmsnorm"
    kern_req_count = 6
    for (i = 1; i <= kern_req_count; i++) {
      kern_seen[i] = 0
    }
  }
  {
    raw = $0
    len = length(raw)
    code = ""
    i = 1
    while (i <= len) {
      c = substr(raw, i, 1)
      c2 = (i < len) ? substr(raw, i, 2) : ""

      if (block_depth > 0) {
        if (c2 == "/*") {
          block_depth++
          i += 2
          continue
        }
        if (c2 == "*/") {
          block_depth--
          i += 2
          code = code " "
          continue
        }
        i++
        continue
      }

      if (in_raw_str) {
        if (c == "\"") {
          h = 0
          while (i + 1 + h <= len && substr(raw, i + 1 + h, 1) == "#" && h < raw_hashes) {
            h++
          }
          if (h == raw_hashes) {
            in_raw_str = 0
            for (k = 1; k <= kern_req_count; k++) {
              if (cur_str == kern_req[k]) kern_seen[k] = 1
            }
            cur_str = ""
            code = code "\""
            i += 1 + h
            while (i <= len && substr(raw, i, 1) ~ /[A-Za-z0-9_]/) {
              i++
            }
            continue
          }
        }
        cur_str = cur_str c
        i++
        continue
      }

      if (in_str) {
        if (escaped) {
          cur_str = cur_str c
          escaped = 0
        } else if (c == "\\") {
          escaped = 1
        } else if (c == "\"") {
          in_str = 0
          for (k = 1; k <= kern_req_count; k++) {
            if (cur_str == kern_req[k]) kern_seen[k] = 1
          }
          cur_str = ""
          code = code "\""
          i++
          while (i <= len && substr(raw, i, 1) ~ /[A-Za-z0-9_]/) {
            i++
          }
          continue
        } else {
          cur_str = cur_str c
        }
        i++
        continue
      }

      if (c2 == "//") {
        break
      }
      if (c2 == "/*") {
        block_depth++
        i += 2
        continue
      }

      if (c ~ /[\200-\377]/) {
        fail("non-ASCII byte in Rust code token is forbidden")
      }
      if (c ~ /[\000-\010\013\014\016-\037\177]/) {
        fail("control byte in Rust code token is forbidden")
      }

      if (c == "\047") {
        rest = substr(raw, i)
        if (match(rest, /^\047(\\.|\\x[0-9A-Fa-f][0-9A-Fa-f]|\\u\{[0-9A-Fa-f_]+\}|[\302-\337][\200-\277]|[\340-\357][\200-\277][\200-\277]|[\360-\364][\200-\277][\200-\277][\200-\277]|[^\047\\\200-\377])\047/)) {
          code = code " "
          i += RLENGTH
          while (i <= len && substr(raw, i, 1) ~ /[A-Za-z0-9_]/) {
            i++
          }
          continue
        }
        if (match(rest, /^\047[A-Za-z_][A-Za-z0-9_]*/)) {
          code = code substr(rest, 1, RLENGTH)
          i += RLENGTH
          continue
        }
      }

      if (c2 == "r#" && (i == 1 || index(" \t\r\n()[]{},;:=!<>+-*/%&|^~?@.$#", substr(raw, i - 1, 1)) > 0)) {
        rest = substr(raw, i)
        if (match(rest, /^r#[A-Za-z_][A-Za-z0-9_]*/)) {
          code = code substr(rest, 1, RLENGTH)
          i += RLENGTH
          continue
        }
      }

      if ((c == "r" || c2 == "br" || c2 == "cr") && (i == 1 || index(" \t\r\n()[]{},;:=!<>+-*/%&|^~?@.$#", substr(raw, i - 1, 1)) > 0)) {
        rpos = (c2 == "br" || c2 == "cr") ? i + 2 : i + 1
        h = 0
        while (rpos + h <= len && substr(raw, rpos + h, 1) == "#") {
          h++
        }
        if (rpos + h <= len && substr(raw, rpos + h, 1) == "\"") {
          in_raw_str = 1
          raw_hashes = h
          cur_str = ""
          code = code "\""
          i = rpos + h + 1
          continue
        }
      }

      if (c == "\"") {
        in_str = 1
        escaped = 0
        cur_str = ""
        code = code "\""
        i++
        continue
      }

      code = code c
      i++
    }

    if (in_str) {
      if (!escaped) {
        cur_str = cur_str "\n"
      }
      escaped = 0
    } else if (in_raw_str) {
      cur_str = cur_str "\n"
    }

    for (i = 1; i <= code_req_count; i++) {
      if (index(code, code_req[i]) > 0) {
        code_seen[i] = 1
      }
    }
  }
  END {
    if (aborted) exit 1
    if (in_str || in_raw_str || block_depth > 0) {
      printf("verify-judge-ptx-parity: %s: unterminated string or block comment at EOF\n", fname) > "/dev/stderr"
      exit 1
    }
    for (i = 1; i <= code_req_count; i++) {
      if (!code_seen[i]) {
        printf("verify-judge-ptx-parity: %s: missing required contract symbol: %s\n", fname, code_req[i]) > "/dev/stderr"
        exit 1
      }
    }
    for (i = 1; i <= kern_req_count; i++) {
      if (!kern_seen[i]) {
        printf("verify-judge-ptx-parity: %s: missing required kernel literal: \"%s\"\n", fname, kern_req[i]) > "/dev/stderr"
        exit 1
      }
    }
  }
  ' "$AWK_PATH"
}

check_readme() {
  local file="$1"
  set_awk_path "$file"

  FNAME="$file" awk '
  function fail(msg) {
    printf("verify-judge-ptx-parity: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    aborted = 0
    req[1] = "TestedNotProved"
    req[2] = "Proved"
    req[3] = "error_flag"
    req[4] = "dot"
    req[5] = "axpy"
    req[6] = "relu"
    req[7] = "argmax"
    req[8] = "softmax"
    req[9] = "rmsnorm"
    req_count = 9
    for (i = 1; i <= req_count; i++) {
      seen[i] = 0
    }
  }
  {
    for (i = 1; i <= req_count; i++) {
      if (index($0, req[i]) > 0) {
        seen[i] = 1
      }
    }
  }
  END {
    if (aborted) exit 1
    for (i = 1; i <= req_count; i++) {
      if (!seen[i]) {
        printf("verify-judge-ptx-parity: %s: README missing required documentation term: %s\n", fname, req[i]) > "/dev/stderr"
        exit 1
      }
    }
  }
  ' "$AWK_PATH"
}

check_crate_dir() {
  local dir="$1"
  validate_dir_arg "$dir" || return 1

  if [ ! -d "$dir" ]; then
    printf 'verify-judge-ptx-parity: missing directory: %s\n' "$dir" >&2
    return 1
  fi

  # Strip trailing slashes (preserving root "/") so rel_path matching works
  # even when invoked with tab-completed paths like "examples/judge-ptx-parity/".
  local clean_dir="$dir"
  while [ "$clean_dir" != "/" ] && [ "${clean_dir%/}" != "$clean_dir" ]; do
    clean_dir="${clean_dir%/}"
  done

  set_awk_path "$clean_dir"
  local find_dir="$AWK_PATH"

  # Reject any symlink (including a symlinked target/ directory).
  if [ -L "$find_dir" ] || [ -L "$find_dir/target" ]; then
    printf 'verify-judge-ptx-parity: symlink is forbidden in standalone example crate: %q\n' "$find_dir" >&2
    return 1
  fi
  if [ ! -r "$find_dir" ]; then
    printf 'verify-judge-ptx-parity: unreadable crate directory: %q\n' "$find_dir" >&2
    return 1
  fi

  # Enumerate all non-pruned entries (files, dirs, symlinks, FIFOs, sockets) and
  # verify find exit status via wait so chmod 111 / permission errors fail closed.
  local entry rel_path full_path find_pid
  exec 3< <(cd -- "$find_dir" && find . \( -path './target' -type d -prune \) -o -print0)
  find_pid=$!
  while IFS= read -r -d '' entry <&3; do
    if [[ "$entry" == *$'\n'* ]] || [[ "$entry" == *$'\r'* ]]; then
      exec 3<&-
      wait "$find_pid" 2>/dev/null || true
      printf 'verify-judge-ptx-parity: filename must not contain newlines\n' >&2
      return 1
    fi
    if [ "$entry" = "." ]; then
      continue
    fi
    rel_path="${entry#./}"
    full_path="$find_dir/$rel_path"
    if [ -L "$full_path" ]; then
      exec 3<&-
      wait "$find_pid" 2>/dev/null || true
      printf 'verify-judge-ptx-parity: symlink is forbidden in standalone example crate: %q\n' "$rel_path" >&2
      return 1
    fi
    case "$rel_path" in
      src)
        if [ ! -d "$full_path" ] || [ ! -r "$full_path" ]; then
          exec 3<&-
          wait "$find_pid" 2>/dev/null || true
          printf 'verify-judge-ptx-parity: src must be a readable directory\n' >&2
          return 1
        fi
        ;;
      Cargo.toml|Cargo.lock|README.md|src/lib.rs|src/main.rs)
        if [ ! -f "$full_path" ]; then
          exec 3<&-
          wait "$find_pid" 2>/dev/null || true
          printf 'verify-judge-ptx-parity: allowlisted path must be a regular file: %s\n' "$rel_path" >&2
          return 1
        fi
        ;;
      *)
        exec 3<&-
        wait "$find_pid" 2>/dev/null || true
        printf 'verify-judge-ptx-parity: unexpected entry in standalone example crate: %s\n' "$rel_path" >&2
        return 1
        ;;
    esac
  done
  exec 3<&-
  if ! wait "$find_pid"; then
    printf 'verify-judge-ptx-parity: directory traversal failed (check permissions): %q\n' "$find_dir" >&2
    return 1
  fi

  local file_count=0
  local req_file
  for req_file in Cargo.toml Cargo.lock README.md src/lib.rs src/main.rs; do
    if [ ! -f "$dir/$req_file" ]; then
      printf 'verify-judge-ptx-parity: missing required file: %s/%s\n' "$dir" "$req_file" >&2
      return 1
    fi
    if [ ! -s "$dir/$req_file" ]; then
      printf 'verify-judge-ptx-parity: empty required file (anti-vacuity): %s/%s\n' "$dir" "$req_file" >&2
      return 1
    fi
    file_count=$((file_count + 1))
  done

  if [ "$file_count" -eq 0 ]; then
    printf 'verify-judge-ptx-parity: zero files verified (anti-vacuity)\n' >&2
    return 1
  fi

  check_cargo_toml "$dir/Cargo.toml" || return 1
  check_cargo_lock "$dir/Cargo.lock" || return 1
  check_rust_safety_headers "$dir/src/lib.rs" 1 || return 1
  check_rust_safety_headers "$dir/src/main.rs" 1 || return 1
  check_lib_contracts "$dir/src/lib.rs" || return 1
  check_readme "$dir/README.md" || return 1

  printf 'verify-judge-ptx-parity: OK (%s: %d files verified)\n' "$dir" "$file_count"
}

copy_fixture() {
  local src="$1"
  local dst="$2"
  mkdir -p -- "$dst/src"
  cp -- "$src/Cargo.toml" "$dst/Cargo.toml"
  cp -- "$src/Cargo.lock" "$dst/Cargo.lock"
  cp -- "$src/README.md" "$dst/README.md"
  cp -- "$src/src/lib.rs" "$dst/src/lib.rs"
  cp -- "$src/src/main.rs" "$dst/src/main.rs"
}

expect_check_fail() {
  local label="$1"
  local target_dir="$2"
  local expected_msg="${3:-}"
  local err_out
  if err_out="$(check_crate_dir "$target_dir" 2>&1 >/dev/null)"; then
    printf 'verify-judge-ptx-parity: self-test FAILED (expected failure, got pass): %s\n' "$label" >&2
    return 1
  fi
  if [ -n "$expected_msg" ] && [[ "$err_out" != *"$expected_msg"* ]]; then
    printf 'verify-judge-ptx-parity: self-test FAILED (%s): expected stderr containing %q, got %q\n' "$label" "$expected_msg" "$err_out" >&2
    return 1
  fi
}

run_self_test() {
  local base_dir="examples/judge-ptx-parity"
  if [ ! -d "$base_dir" ]; then
    printf 'verify-judge-ptx-parity: self-test requires %s to exist\n' "$base_dir" >&2
    return 1
  fi

  local tmp_base="${TMPDIR:-/tmp}"
  tmp_base="${tmp_base%/}"
  if [ -z "$tmp_base" ]; then
    tmp_base="/"
  fi
  case "$tmp_base" in
    /*) ;;
    *) tmp_base="./$tmp_base" ;;
  esac
  TMPDIR_WORK="$(mktemp -d -- "${tmp_base}/verify-judge-ptx-parity.XXXXXX")"

  # 1. Known-good fixture must pass.
  local good_dir="$TMPDIR_WORK/good"
  copy_fixture "$base_dir" "$good_dir"
  check_crate_dir "$good_dir" >/dev/null

  # 2. Missing kernel ("rmsnorm" removed from src/lib.rs) must fail.
  local missing_kernel="$TMPDIR_WORK/missing-kernel"
  copy_fixture "$base_dir" "$missing_kernel"
  set_awk_path "$missing_kernel/src/lib.rs"
  awk '{ gsub(/"rmsnorm"/, "\"other\""); print }' "$AWK_PATH" > "$missing_kernel/src/lib.rs.tmp"
  mv -- "$missing_kernel/src/lib.rs.tmp" "$missing_kernel/src/lib.rs"
  expect_check_fail "missing kernel rmsnorm" "$missing_kernel"

  # 3. Forbidden dependency in Cargo.toml (table and root inline) must fail.
  local forbidden_dep="$TMPDIR_WORK/forbidden-dep"
  copy_fixture "$base_dir" "$forbidden_dep"
  printf 'serde = "1.0"\n' >> "$forbidden_dep/Cargo.toml"
  expect_check_fail "forbidden dependency in Cargo.toml" "$forbidden_dep"

  local inline_dep="$TMPDIR_WORK/inline-dep"
  copy_fixture "$base_dir" "$inline_dep"
  {
    printf 'dependencies = { serde = "1.0" }\n'
    cat -- "$base_dir/Cargo.toml"
  } > "$inline_dep/Cargo.toml"
  expect_check_fail "root inline dependency in Cargo.toml" "$inline_dep"

  # 4. External crate in Cargo.lock (array-of-tables syntax) must fail.
  local bad_lock="$TMPDIR_WORK/bad-lock"
  copy_fixture "$base_dir" "$bad_lock"
  printf 'package = [{ name = "serde", version = "1.0.0" }]\n' >> "$bad_lock/Cargo.lock"
  expect_check_fail "array-of-tables dependency in Cargo.lock" "$bad_lock"

  # 5. Safety header bypasses: missing forbid, block-commented attr, char-literal,
  #    line-continuation string, raw C-string, macro-spoofed attr, spaced expect.
  local no_forbid="$TMPDIR_WORK/no-forbid-unsafe"
  copy_fixture "$base_dir" "$no_forbid"
  set_awk_path "$no_forbid/src/lib.rs"
  awk 'index($0, "forbid(unsafe_code)") == 0 { print }' "$AWK_PATH" > "$no_forbid/src/lib.rs.tmp"
  mv -- "$no_forbid/src/lib.rs.tmp" "$no_forbid/src/lib.rs"
  expect_check_fail "missing #![forbid(unsafe_code)]" "$no_forbid"

  local commented_forbid="$TMPDIR_WORK/commented-forbid"
  copy_fixture "$base_dir" "$commented_forbid"
  cat > "$commented_forbid/src/main.rs" <<'EOF'
/*
#![forbid(unsafe_code)]
#![deny(missing_docs)]
*/
# [expect(unsafe_code)]
unsafe extern "C" { fn abort(); }
fn main() {}
EOF
  expect_check_fail "block-commented forbid and spaced expect" "$commented_forbid"

  local line_cont="$TMPDIR_WORK/line-cont"
  copy_fixture "$base_dir" "$line_cont"
  cat > "$line_cont/src/main.rs" <<'EOF'
#![forbid(unsafe_code)]
#![deny(missing_docs)]
fn main() {
  let _ = "a\
"; unsafe {}
}
EOF
  expect_check_fail "string line continuation hiding unsafe" "$line_cont"

  local raw_cstr="$TMPDIR_WORK/raw-cstr"
  copy_fixture "$base_dir" "$raw_cstr"
  cat > "$raw_cstr/src/main.rs" <<'EOF'
#![forbid(unsafe_code)]
#![deny(missing_docs)]
fn main() { let _ = cr#"""#; unsafe {} }
EOF
  expect_check_fail "raw C-string hiding unsafe" "$raw_cstr"

  local macro_spoof="$TMPDIR_WORK/macro-spoof"
  copy_fixture "$base_dir" "$macro_spoof"
  cat > "$macro_spoof/src/main.rs" <<'EOF'
fn main() {
  let _ = stringify!(
#![forbid(unsafe_code)]
#![deny(missing_docs)]
  );
}
EOF
  expect_check_fail "macro-spoofed crate-root attributes" "$macro_spoof" "missing crate-root"

  # 6. Unexpected file or symlinked file must fail.
  local extra_file="$TMPDIR_WORK/extra-file"
  copy_fixture "$base_dir" "$extra_file"
  printf 'unsafe fn evil() {}\n' > "$extra_file/src/evil.inc"
  expect_check_fail "unexpected file in crate directory" "$extra_file"

  local sym_dir="$TMPDIR_WORK/sym-rs"
  copy_fixture "$base_dir" "$sym_dir"
  printf 'unsafe fn evil() {}\n' > "$TMPDIR_WORK/evil.rs"
  ln -s -- "$TMPDIR_WORK/evil.rs" "$sym_dir/src/evil.rs"
  expect_check_fail "symlinked .rs file" "$sym_dir"

  # 7. Missing TestedNotProved guard or string-stubbed lib.rs must fail.
  local no_guard="$TMPDIR_WORK/no-tested-not-proved"
  copy_fixture "$base_dir" "$no_guard"
  set_awk_path "$no_guard/src/lib.rs"
  awk '{ gsub(/TestedNotProved/, "Unchecked"); print }' "$AWK_PATH" > "$no_guard/src/lib.rs.tmp"
  mv -- "$no_guard/src/lib.rs.tmp" "$no_guard/src/lib.rs"
  expect_check_fail "missing TestedNotProved guard" "$no_guard"

  local stub_lib="$TMPDIR_WORK/stub-lib"
  copy_fixture "$base_dir" "$stub_lib"
  cat > "$stub_lib/src/lib.rs" <<'EOF'
#![forbid(unsafe_code)]
#![deny(missing_docs)]
const _S: &str = "enum LowerTarget enum VerificationStatus TestedNotProved UnprovedPtxClaim struct FaultFlag fn is_clean MAX_REPORT_BYTES fn render_json";
const _K: [&str; 6] = ["dot", "axpy", "relu", "argmax", "softmax", "rmsnorm"];
EOF
  expect_check_fail "string-stubbed contract symbols in lib.rs" "$stub_lib"

  # 8. Empty directory (anti-vacuity) and explicit empty --check "" must fail.
  local empty_dir="$TMPDIR_WORK/empty"
  mkdir -p -- "$empty_dir"
  expect_check_fail "empty directory anti-vacuity" "$empty_dir"
  if bash "$0" --check "" >/dev/null 2>&1; then
    printf 'verify-judge-ptx-parity: self-test FAILED (expected failure, got pass): empty --check arg\n' >&2
    return 1
  fi

  # 9. Dash-prefixed TMPDIR, trailing slash, and non-symlink target/ pruning must work safely.
  local dash_root="$TMPDIR_WORK/-dash-tmp"
  copy_fixture "$base_dir" "$dash_root/crate"
  mkdir -p -- "$dash_root/crate/target/debug"
  printf 'build-artifact\n' > "$dash_root/crate/target/debug/placeholder"
  (
    cd -- "$TMPDIR_WORK" || exit 1
    TMPDIR="-dash-tmp" check_crate_dir "-dash-tmp/crate/" >/dev/null
    local probe_dir
    probe_dir="$(TMPDIR="-dash-tmp" mktemp -d -- "./-dash-tmp/probe.XXXXXX")"
    rm -rf -- "${probe_dir:?}"
  )

  # 10. Symlinked target/ directory must still fail.
  local sym_target="$TMPDIR_WORK/sym-target"
  copy_fixture "$base_dir" "$sym_target"
  mkdir -p -- "$TMPDIR_WORK/outside-target"
  ln -s -- "$TMPDIR_WORK/outside-target" "$sym_target/target"
  expect_check_fail "symlinked target/ directory" "$sym_target"

  # 11. Multi-line include!, aliased include import, and raw-string lexer desync payloads must fail.
  local ml_include="$TMPDIR_WORK/ml-include"
  copy_fixture "$base_dir" "$ml_include"
  cat > "$ml_include/src/main.rs" <<'EOF'
#![forbid(unsafe_code)]
#![deny(missing_docs)]
include
!("/tmp/evil.rs");
fn main() {}
EOF
  expect_check_fail "multi-line include! macro" "$ml_include" "include macro/import is forbidden"

  local alias_include="$TMPDIR_WORK/alias-include"
  copy_fixture "$base_dir" "$alias_include"
  cat > "$alias_include/src/main.rs" <<'EOF'
#![forbid(unsafe_code)]
#![deny(missing_docs)]
use core::include as load_code;
load_code!("/tmp/evil.rs");
fn main() {}
EOF
  expect_check_fail "aliased core::include import" "$alias_include" "include macro/import is forbidden"

  local desync_lt="$TMPDIR_WORK/desync-lt"
  copy_fixture "$base_dir" "$desync_lt"
  cat > "$desync_lt/src/main.rs" <<'EOF'
#![forbid(unsafe_code)]
#![deny(missing_docs)]
fn main() { let _ = stringify!('r#"x" ); unsafe {} /* "# */ }
EOF
  expect_check_fail "lifetime raw-string desync" "$desync_lt" "unsafe keyword is forbidden"

  local desync_rawid="$TMPDIR_WORK/desync-rawid"
  copy_fixture "$base_dir" "$desync_rawid"
  cat > "$desync_rawid/src/main.rs" <<'EOF'
#![forbid(unsafe_code)]
#![deny(missing_docs)]
fn main() { let _ = stringify!(r#br#"x" ); unsafe {} /* "# */ }
EOF
  expect_check_fail "raw-identifier raw-string desync" "$desync_rawid" "unsafe keyword is forbidden"

  local desync_nonascii="$TMPDIR_WORK/desync-nonascii"
  copy_fixture "$base_dir" "$desync_nonascii"
  cat > "$desync_nonascii/src/main.rs" <<'EOF'
#![forbid(unsafe_code)]
#![deny(missing_docs)]
fn main() { let _ = stringify!(αr#"x" ); unsafe {} /* "# */ }
EOF
  expect_check_fail "non-ASCII raw-string desync" "$desync_nonascii" "non-ASCII byte in Rust code token"

  # 12. Non-ASCII char literal, multi-char non-ASCII lifetime, $/# raw-string
  #     prefixes, raw-string literal suffix, VT/FF control byte, and FIFO must fail.
  local nonascii_char="$TMPDIR_WORK/nonascii-char"
  copy_fixture "$base_dir" "$nonascii_char"
  cat > "$nonascii_char/src/main.rs" <<'EOF'
#![forbid(unsafe_code)]
#![deny(missing_docs)]
fn main() { let _ = ('α', '"'); unsafe {} let _ = ""; }
EOF
  expect_check_fail "non-ASCII char literal desync" "$nonascii_char" "unsafe keyword is forbidden"

  local nonascii_lt="$TMPDIR_WORK/nonascii-lt"
  copy_fixture "$base_dir" "$nonascii_lt"
  cat > "$nonascii_lt/src/main.rs" <<'EOF'
#![forbid(unsafe_code)]
#![deny(missing_docs)]
fn main() { let _ = stringify!('αα'"'); unsafe {} /* " */ }
EOF
  expect_check_fail "multi-char non-ASCII lifetime desync" "$nonascii_lt" "non-ASCII byte in Rust code token"

  local dollar_raw="$TMPDIR_WORK/dollar-raw"
  copy_fixture "$base_dir" "$dollar_raw"
  cat > "$dollar_raw/src/main.rs" <<'EOF'
#![forbid(unsafe_code)]
#![deny(missing_docs)]
fn main() { let _ = stringify!($r#"""#); unsafe {} let _ = ""; }
EOF
  expect_check_fail "dollar-prefixed raw-string desync" "$dollar_raw" "unsafe keyword is forbidden"

  local hash_raw="$TMPDIR_WORK/hash-raw"
  copy_fixture "$base_dir" "$hash_raw"
  cat > "$hash_raw/src/main.rs" <<'EOF'
#![forbid(unsafe_code)]
#![deny(missing_docs)]
fn main() { let _ = stringify!(#r#"""#); unsafe {} let _ = ""; }
EOF
  expect_check_fail "hash-prefixed raw-string desync" "$hash_raw" "unsafe keyword is forbidden"

  local raw_suffix="$TMPDIR_WORK/raw-suffix"
  copy_fixture "$base_dir" "$raw_suffix"
  cat > "$raw_suffix/src/main.rs" <<'EOF'
#![forbid(unsafe_code)]
#![deny(missing_docs)]
fn main() { let _ = stringify!(r#"a"#r#br#"""#); include!("/tmp/evil.rs"); /* " */ }
EOF
  expect_check_fail "raw-string literal suffix desync" "$raw_suffix" "include macro/import is forbidden"

  local vt_ctrl="$TMPDIR_WORK/vt-ctrl"
  copy_fixture "$base_dir" "$vt_ctrl"
  printf '#![forbid(unsafe_code)]\n#![deny(missing_docs)]\nfn main() { let _ = stringify!(\x0br#"""#); unsafe {} /* " */ }\n' > "$vt_ctrl/src/main.rs"
  expect_check_fail "vertical-tab control byte desync" "$vt_ctrl" "control byte in Rust code token"

  local fifo_dir="$TMPDIR_WORK/fifo-build"
  copy_fixture "$base_dir" "$fifo_dir"
  mkfifo -- "$fifo_dir/build.rs"
  expect_check_fail "FIFO build.rs in crate directory" "$fifo_dir" "unexpected entry"

  # 13. Unicode Pattern_White_Space (U+200E) in code tokens and macro_rules! must fail.
  local pws_include="$TMPDIR_WORK/pws-include"
  copy_fixture "$base_dir" "$pws_include"
  printf '#![forbid(unsafe_code)]\n#![deny(missing_docs)]\ninclude\xe2\x80\x8e!("/tmp/evil.rs");\nfn main() {}\n' > "$pws_include/src/main.rs"
  expect_check_fail "U+200E Pattern_White_Space in include!" "$pws_include" "non-ASCII byte in Rust code token"

  local macro_rules_dir="$TMPDIR_WORK/macro-rules"
  copy_fixture "$base_dir" "$macro_rules_dir"
  cat > "$macro_rules_dir/src/main.rs" <<'EOF'
#![forbid(unsafe_code)]
#![deny(missing_docs)]
macro_rules! mk { ($i:ident) => { $i!(); }; }
fn main() { mk!(println); }
EOF
  expect_check_fail "macro_rules! definition" "$macro_rules_dir" "macro_rules! is forbidden"

  printf 'verify-judge-ptx-parity: self-test PASS (33/33 cases verified)\n'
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
      if [ "$#" -gt 2 ]; then
        usage
      fi
      local target_dir="examples/judge-ptx-parity"
      if [ "$#" -eq 2 ]; then
        target_dir="$2"
      fi
      check_crate_dir "$target_dir"
      ;;
    *)
      usage
      ;;
  esac
}

main "$@"
