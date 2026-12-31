#!/usr/bin/env bash
# Zero-Python static verifier for the standalone compiler error oracle demo
# crate (examples/error-oracle-demo).
#
# Usage:
#   scripts/verify-error-oracle-demo.sh --check [--] [DIR]
#   scripts/verify-error-oracle-demo.sh --self-test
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

# Strip trailing "/" and "/." segments (preserving bare "/" and ".") so POSIX
# lstat(-L) never dereferences a symlink directory due to trailing "/" or "/.".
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
  created="$(mktemp -d -- "${tmp_base}/verify-error-oracle.XXXXXX")" || return 1
  created="$(cd -- "$created" && pwd -P)" || return 1
  printf -v "$outvar" '%s' "$created"
}

# Reject any `..` traversal component and walk every prefix component of a
# target directory path (absolute or relative) to fail if any component is a symlink.
reject_symlink_path() {
  local raw="$1"
  local label="$2"
  local cur=""
  local part=""
  local -a parts=()
  if [[ "$raw" == *$'\n'* ]] || [[ "$raw" == *$'\r'* ]]; then
    printf 'verify-error-oracle-demo: %s: newline/CR not allowed in path: %q\n' "$label" "$raw" >&2
    return 1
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
      printf 'verify-error-oracle-demo: %s: parent traversal (..) not allowed in path: %q\n' "$label" "$raw" >&2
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
      printf 'verify-error-oracle-demo: %s: symlink not allowed in path: %q\n' "$label" "$raw" >&2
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
    printf 'verify-error-oracle-demo: %s: root directory must not be a symlink: %q\n' "$label" "$root" >&2
    return 1
  fi
  if [ -z "$relpath" ]; then
    return 0
  fi
  IFS='/' read -r -d '' -a parts < <(printf '%s\0' "$relpath") || true
  for part in "${parts[@]}"; do
    cur="${cur}/${part}"
    if [ -L "$cur" ]; then
      printf 'verify-error-oracle-demo: %s: symlink not allowed in path: %q\n' "$label" "$relpath" >&2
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
    printf 'verify-error-oracle-demo: missing or unreadable file: %q\n' "$path" >&2
    return 1
  fi
  if [ ! -s "$path" ]; then
    printf 'verify-error-oracle-demo: empty file (anti-vacuity): %q\n' "$path" >&2
    return 1
  fi
}

# Fail-closed directory layout check: allowlist crate-root entries
# (Cargo.toml, Cargo.lock, README.md, src/) and allowlist src/ entries
# (lib.rs, main.rs) to prevent Cargo auto-discovered targets, build.rs,
# .cargo/config.toml, or side-loaded source files.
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
      printf 'verify-error-oracle-demo: symlink forbidden in crate root: %q\n' "$base" >&2
      return 1
    fi
    case "$base" in
      Cargo.toml|Cargo.lock|README.md)
        if [ ! -f "$entry" ]; then
          shopt -u dotglob nullglob
          printf 'verify-error-oracle-demo: expected regular file in crate root: %q\n' "$base" >&2
          return 1
        fi
        ;;
      src)
        if [ ! -d "$entry" ]; then
          shopt -u dotglob nullglob
          printf 'verify-error-oracle-demo: expected directory for src/\n' >&2
          return 1
        fi
        ;;
      *)
        shopt -u dotglob nullglob
        printf 'verify-error-oracle-demo: unexpected entry in crate root: %q\n' "$base" >&2
        return 1
        ;;
    esac
  done
  for entry in "${dir}/src/"*; do
    src_found=$((src_found + 1))
    base="${entry##*/}"
    if [ -L "$entry" ] || [ ! -f "$entry" ]; then
      shopt -u dotglob nullglob
      printf 'verify-error-oracle-demo: unexpected non-regular entry in src/: %q\n' "$base" >&2
      return 1
    fi
    case "$base" in
      lib.rs|main.rs) ;;
      *)
        shopt -u dotglob nullglob
        printf 'verify-error-oracle-demo: unexpected source file in src/: %q\n' "$base" >&2
        return 1
        ;;
    esac
  done
  shopt -u dotglob nullglob
  if [ "$root_found" -ne 4 ]; then
    printf 'verify-error-oracle-demo: expected exactly 4 entries in crate root (found %d)\n' "$root_found" >&2
    return 1
  fi
  if [ "$src_found" -ne 2 ]; then
    printf 'verify-error-oracle-demo: expected exactly 2 files in src/ (found %d)\n' "$src_found" >&2
    return 1
  fi
}

# Fail-closed allowlist parser for Cargo.toml.
# Only [package], [workspace], and empty [dependencies] sections are allowed,
# and only unquoted simple [package] metadata keys are permitted.
check_cargo_toml() {
  local file="$1"
  local awk_file=""
  awk_safe_path "$file" awk_file

  FNAME="Cargo.toml" awk '
  function fail(msg) {
    printf("verify-error-oracle-demo: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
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
      if (line ~ /^name[[:space:]]*=[[:space:]]*"error-oracle-demo"$/) {
        if (has_name) fail("duplicate package name in Cargo.toml")
        has_name = 1
      } else if (line ~ /^version[[:space:]]*=[[:space:]]*"[0-9]+\.[0-9]+\.[0-9]+"$/) {
        if (has_version) fail("duplicate package version in Cargo.toml")
        has_version = 1
        v = line
        sub(/^version[[:space:]]*=[[:space:]]*"/, "", v)
        sub(/"$/, "", v)
        pkg_version = v
      } else if (line ~ /^edition[[:space:]]*=[[:space:]]*"2021"$/) {
        if (has_edition) fail("duplicate edition in Cargo.toml")
        has_edition = 1
      } else if (line ~ /^publish[[:space:]]*=[[:space:]]*false$/) {
        if (has_publish) fail("duplicate publish key in Cargo.toml")
        has_publish = 1
      } else if (line ~ /^description[[:space:]]*=[[:space:]]*"[^"]*"$/) {
        if (has_description) fail("duplicate description key in Cargo.toml")
        has_description = 1
      } else {
        fail("disallowed [package] entry: " line)
      }
      next
    }

    if (section == "workspace") {
      fail("standalone [workspace] must remain empty: " line)
    }

    if (section == "dependencies") {
      fail("zero-dep crate forbids [dependencies] entries: " line)
    }

    fail("disallowed top-level TOML entry outside [package]: " line)
  }
  END {
    if (aborted) exit 1
    if (!has_package) {
      printf("verify-error-oracle-demo: %s: missing [package] section\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_name) {
      printf("verify-error-oracle-demo: %s: missing name = \"error-oracle-demo\"\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_version) {
      printf("verify-error-oracle-demo: %s: missing semver version in [package]\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_edition) {
      printf("verify-error-oracle-demo: %s: missing edition = \"2021\"\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_publish) {
      printf("verify-error-oracle-demo: %s: missing publish = false in [package]\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_workspace) {
      printf("verify-error-oracle-demo: %s: missing standalone [workspace] marker\n", fname) > "/dev/stderr"
      exit 1
    }
    printf("%s\n", pkg_version)
  }
  ' "$awk_file"
}

# Fail-closed allowlist parser for Cargo.lock.
# Only lockfile version header + a single [[package]] for error-oracle-demo
# with name and semver version matching Cargo.toml are permitted.
check_cargo_lock() {
  local file="$1"
  local expected_ver="$2"
  local awk_file=""
  awk_safe_path "$file" awk_file

  FNAME="Cargo.lock" EXPECTED_VER="$expected_ver" awk '
  function fail(msg) {
    printf("verify-error-oracle-demo: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    expected_ver = ENVIRON["EXPECTED_VER"]
    aborted = 0
    saw_lock_ver = 0
    pkg_count = 0
    seen_self = 0
    seen_pkg_ver = 0
    lock_ver = ""
    in_pkg = 0
  }
  {
    line = $0
    sub(/\r$/, "", line)
    if (line ~ /[\000-\010\013-\037\177]/) fail("control character not allowed")
    if (line ~ /\302[\200-\237]|\330\234|\342\200[\213-\217\250-\256]|\342\201[\246-\251]|\357\273\277/) fail("C1/format/Bidi control character not allowed")
    sub(/#.*$/, "", line)
    gsub(/^[[:space:]]+|[[:space:]]+$/, "", line)
    if (line == "") next

    if (!in_pkg) {
      if (line ~ /^version[[:space:]]*=[[:space:]]*[0-9]+$/) {
        if (saw_lock_ver) fail("duplicate lockfile version header")
        saw_lock_ver = 1
        next
      }
      if (line == "[[package]]") {
        pkg_count++
        in_pkg = 1
        next
      }
      fail("disallowed Cargo.lock line before [[package]]: " line)
    }

    if (line == "[[package]]") {
      fail("Cargo.lock must contain only error-oracle-demo")
    }
    if (line == "name = \"error-oracle-demo\"") {
      if (seen_self) fail("duplicate package name in Cargo.lock")
      seen_self = 1
      next
    }
    if (line ~ /^version[[:space:]]*=[[:space:]]*"[0-9]+\.[0-9]+\.[0-9]+"$/) {
      if (seen_pkg_ver) fail("duplicate package version in Cargo.lock")
      seen_pkg_ver = 1
      lv = line
      sub(/^version[[:space:]]*=[[:space:]]*"/, "", lv)
      sub(/"$/, "", lv)
      lock_ver = lv
      next
    }
    fail("disallowed entry in Cargo.lock [[package]]: " line)
  }
  END {
    if (aborted) exit 1
    if (pkg_count != 1 || !seen_self || !seen_pkg_ver) {
      printf("verify-error-oracle-demo: %s: expected exactly one error-oracle-demo package entry (found %d)\n", fname, pkg_count) > "/dev/stderr"
      exit 1
    }
    if (expected_ver != "" && lock_ver != expected_ver) {
      printf("verify-error-oracle-demo: %s: version %s does not match Cargo.toml version %s\n", fname, lock_ver, expected_ver) > "/dev/stderr"
      exit 1
    }
  }
  ' "$awk_file"
}

# Comment- and string-aware Rust source verifier.
# Strips nested /* ... */ block comments, // line comments, normal strings,
# and raw strings r#"..."# before checking crate-root attributes, zero unsafe
# tokens, and required public API/schema declarations.
check_rust_source() {
  local file="$1"
  local label="$2"
  local require_schema="$3"
  local awk_file=""
  awk_safe_path "$file" awk_file

  FNAME="$label" REQ_SCHEMA="$require_schema" awk '
  function fail(msg) {
    printf("verify-error-oracle-demo: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  function reject_literal_suffix(s, pos, slen) {
    if (pos <= slen && substr(s, pos, 1) ~ /[A-Za-z_\200-\377]/) {
      fail("string/char literal suffix forbidden in source")
    }
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    req_schema = ENVIRON["REQ_SCHEMA"]
    aborted = 0
    block_depth = 0
    in_str = 0
    in_raw_str = 0
    raw_hashes = 0
    brace_depth = 0
    paren_depth = 0
    bracket_depth = 0
    pending_attr_hash = 0
    pending_attr_inner = 0
    attr_depth = 0
    attr_is_inner = 0
    attr_buf = ""
    pending_cfg_test = 0
    in_cfg_test_mod = 0
    mod_state = 0
    in_diag_enum = 0
    saw_item = 0
    has_forbid_unsafe = 0
    has_deny_docs = 0
    has_cls_parse = 0
    has_cls_type = 0
    has_cls_effect = 0
    has_cls_verify = 0
    has_cls_borrow = 0
    has_cls_undef = 0
    has_cls_arity = 0
    has_cls_exhaust = 0
    has_extract_fn = 0
    has_kfold_fn = 0
    has_render_fn = 0
    has_max_nodes = 0
    has_max_report = 0
  }
  {
    raw = $0
    sub(/\r$/, "", raw)
    if (raw ~ /[\000-\010\013-\037\177]/) {
      fail("C0/DEL control character forbidden in source")
    }
    if (raw ~ /\302[\200-\237]|\330\234|\342\200[\213-\217\250-\256]|\342\201[\246-\251]|\357\273\277/) {
      fail("C1/format/Unicode Bidi control character forbidden in source")
    }
    n = length(raw)
    code = ""
    i = 1
    while (i <= n) {
      ch = substr(raw, i, 1)
      nxt = (i < n) ? substr(raw, i + 1, 1) : ""

      if (block_depth > 0) {
        if (ch == "/" && nxt == "*") {
          block_depth++
          i += 2
          continue
        }
        if (ch == "*" && nxt == "/") {
          block_depth--
          if (block_depth == 0) code = code " "
          i += 2
          continue
        }
        i++
        continue
      }

      if (in_raw_str) {
        if (ch == "\"") {
          matched = 1
          for (h = 1; h <= raw_hashes; h++) {
            if (substr(raw, i + h, 1) != "#") {
              matched = 0
              break
            }
          }
          if (matched) {
            in_raw_str = 0
            reject_literal_suffix(raw, i + 1 + raw_hashes, n)
            code = code " "
            i += 1 + raw_hashes
            continue
          }
        }
        i++
        continue
      }

      if (in_str) {
        if (ch == "\\") {
          i += 2
          continue
        }
        if (ch == "\"") {
          in_str = 0
          reject_literal_suffix(raw, i + 1, n)
          code = code " "
        }
        i++
        continue
      }

      # Outside comments and strings:
      if (ch == "/" && nxt == "/") {
        break
      }
      if (ch == "/" && nxt == "*") {
        block_depth = 1
        code = code " "
        i += 2
        continue
      }
      # Raw identifier: r#ident (ASCII-only; non-ASCII falls through to fail-closed check)
      if (ch == "r" && nxt == "#" && (i == 1 || substr(raw, i - 1, 1) !~ /[A-Za-z0-9_\200-\377]/)) {
        if (i + 2 <= n && substr(raw, i + 2, 1) ~ /[A-Za-z_]/) {
          j = i + 2
          while (j <= n && substr(raw, j, 1) ~ /[A-Za-z0-9_]/) j++
          code = code substr(raw, i, j - i)
          i = j
          continue
        }
      }
      # Raw string literal: r"..." or r#"..."# (not preceded by ASCII or UTF-8 identifier byte)
      if (ch == "r" && (i == 1 || substr(raw, i - 1, 1) !~ /[A-Za-z0-9_\200-\377]/)) {
        j = i + 1
        hc = 0
        while (j <= n && substr(raw, j, 1) == "#") {
          hc++
          j++
        }
        if (j <= n && substr(raw, j, 1) == "\"") {
          in_raw_str = 1
          raw_hashes = hc
          code = code " "
          i = j + 1
          continue
        }
      }
      # Byte or C raw string literal: br"...", br#"..."#, cr"...", cr#"..."#
      if ((ch == "b" || ch == "c") && nxt == "r" && (i == 1 || substr(raw, i - 1, 1) !~ /[A-Za-z0-9_\200-\377]/)) {
        j = i + 2
        hc = 0
        while (j <= n && substr(raw, j, 1) == "#") {
          hc++
          j++
        }
        if (j <= n && substr(raw, j, 1) == "\"") {
          in_raw_str = 1
          raw_hashes = hc
          code = code " "
          i = j + 1
          continue
        }
      }
      # Byte char literal (b + single-quoted char)
      if (ch == "b" && nxt == "\x27" && (i == 1 || substr(raw, i - 1, 1) !~ /[A-Za-z0-9_\200-\377]/)) {
        q = i + 1
        q2 = (q < n) ? substr(raw, q + 1, 1) : ""
        if (q2 == "\\") {
          k = q + 2
          if (k <= n) k++
          while (k <= n && substr(raw, k, 1) != "\x27") k++
          if (k <= n) {
            reject_literal_suffix(raw, k + 1, n)
            code = code " "
            i = k + 1
            continue
          }
        } else if (q + 2 <= n && q2 != "\x27" && substr(raw, q + 2, 1) == "\x27") {
          reject_literal_suffix(raw, q + 3, n)
          code = code " "
          i = q + 3
          continue
        }
      }
      # Rust char literal (1-byte ASCII, 2-4 byte UTF-8, or escape, preserving lifetimes)
      if (ch == "\x27") {
        if (nxt == "\\") {
          k = i + 2
          if (k <= n) k++
          while (k <= n && substr(raw, k, 1) != "\x27") k++
          if (k <= n) {
            reject_literal_suffix(raw, k + 1, n)
            code = code " "
            i = k + 1
            continue
          }
        } else if (i + 2 <= n && nxt != "\x27" && substr(raw, i + 2, 1) == "\x27") {
          reject_literal_suffix(raw, i + 3, n)
          code = code " "
          i += 3
          continue
        } else if (i + 3 <= n && substr(raw, i + 1, 2) ~ /^[\302-\337][\200-\277]$/ && substr(raw, i + 3, 1) == "\x27") {
          reject_literal_suffix(raw, i + 4, n)
          code = code " "
          i += 4
          continue
        } else if (i + 4 <= n && substr(raw, i + 1, 3) ~ /^[\340-\357][\200-\277][\200-\277]$/ && substr(raw, i + 4, 1) == "\x27") {
          reject_literal_suffix(raw, i + 5, n)
          code = code " "
          i += 5
          continue
        } else if (i + 5 <= n && substr(raw, i + 1, 4) ~ /^[\360-\364][\200-\277][\200-\277][\200-\277]$/ && substr(raw, i + 5, 1) == "\x27") {
          reject_literal_suffix(raw, i + 6, n)
          code = code " "
          i += 6
          continue
        } else if (i + 3 <= n && substr(raw, i + 1, 2) == "r#" && substr(raw, i + 3, 1) ~ /[A-Za-z_]/) {
          j = i + 3
          while (j <= n && substr(raw, j, 1) ~ /[A-Za-z0-9_]/) j++
          code = code substr(raw, i, j - i)
          i = j
          continue
        } else if (i + 1 <= n && nxt ~ /[A-Za-z_]/) {
          j = i + 1
          while (j <= n && substr(raw, j, 1) ~ /[A-Za-z0-9_]/) j++
          code = code substr(raw, i, j - i)
          i = j
          continue
        }
      }
      if (ch == "\"") {
        in_str = 1
        code = code " "
        i++
        continue
      }
      if (ch ~ /[\200-\377]/) {
        fail("non-ASCII byte forbidden outside comments and string/char literals")
      }

      code = code ch
      i++
    }

    trimmed = code
    gsub(/^[[:space:]]+|[[:space:]]+$/, "", trimmed)
    if (trimmed == "") next

    # Crate-root attributes must appear at top level (all nesting depths == 0)
    # before any non-inner-attribute item or macro.
    # Forbid #![cfg(...)] / #![cfg_attr(...)] and #![allow/warn(missing_docs)].
    if (brace_depth == 0 && paren_depth == 0 && bracket_depth == 0 && !saw_item) {
      if (trimmed == "#![forbid(unsafe_code)]") {
        has_forbid_unsafe = 1
        next
      }
      if (trimmed == "#![deny(missing_docs)]" || trimmed == "#![forbid(missing_docs)]") {
        has_deny_docs = 1
        next
      }
      if (trimmed ~ /^#!\[/) {
        if (trimmed ~ /(^|[^A-Za-z0-9_])(cfg|cfg_attr)([^A-Za-z0-9_]|$)/) {
          fail("crate-root #![cfg]/#![cfg_attr] attribute forbidden in source")
        }
        if (trimmed ~ /(^|[^A-Za-z0-9_])(missing_docs|text_direction_codepoint_in_comment|text_direction_codepoint_in_literals)([^A-Za-z0-9_]|$)/) {
          fail("overriding missing_docs or Bidi lint forbidden in source")
        }
        if (trimmed ~ /(^|[^A-Za-z0-9_])doc([^A-Za-z0-9_]|$)/ && trimmed ~ /(^|[^A-Za-z0-9_])hidden([^A-Za-z0-9_]|$)/) {
          fail("doc(hidden) attribute forbidden in source")
        }
      } else {
        saw_item = 1
      }
    }

    if (trimmed ~ /(^|[^A-Za-z0-9_])unsafe([^A-Za-z0-9_]|$)/) {
      fail("unsafe keyword forbidden in source")
    }
    if (trimmed ~ /(^|[^A-Za-z0-9_])extern([^A-Za-z0-9_]|$)/) {
      fail("extern FFI/crate declarations forbidden in standalone demo source")
    }
    if (trimmed ~ /(^|[^A-Za-z0-9_])macro_rules([^A-Za-z0-9_]|$)/) {
      fail("macro_rules! definitions forbidden in standalone demo source")
    }
    if (trimmed ~ /(^|[^A-Za-z0-9_])include(_str|_bytes)?([^A-Za-z0-9_]|$)/) {
      fail("include/include_str/include_bytes forbidden in source")
    }

    # Scan stripped code to update nesting depths, track cross-line attribute
    # spans (rejecting `path`, `$`, `missing_docs` overrides, unsound linker
    # attributes, any inner `#![cfg]`/`#![cfg_attr]`, and non-allowlisted outer
    # `#[cfg]`/`#[cfg_attr]`), and track cross-line `mod` declarations.
    line_brace_depth = brace_depth
    line_paren_depth = paren_depth
    line_bracket_depth = bracket_depth
    m = length(code)
    k = 1
    while (k <= m) {
      c = substr(code, k, 1)
      just_closed_attr = 0
      if (attr_depth > 0) {
        attr_buf = attr_buf c
        if (c == "[") attr_depth++
        else if (c == "]") {
          attr_depth--
          if (attr_depth == 0) {
            just_closed_attr = 1
            if (attr_buf ~ /(^|[^A-Za-z0-9_])path([^A-Za-z0-9_]|$)/ || attr_buf ~ /\$/) {
              fail("path/metavariable attribute side-loading forbidden in source")
            }
            if (attr_buf ~ /(^|[^A-Za-z0-9_])(missing_docs|text_direction_codepoint_in_comment|text_direction_codepoint_in_literals)([^A-Za-z0-9_]|$)/) {
              fail("overriding missing_docs or Bidi lint forbidden in source")
            }
            if (attr_buf ~ /(^|[^A-Za-z0-9_])doc([^A-Za-z0-9_]|$)/ && attr_buf ~ /(^|[^A-Za-z0-9_])hidden([^A-Za-z0-9_]|$)/) {
              fail("doc(hidden) attribute forbidden in source")
            }
            if (attr_buf ~ /(^|[^A-Za-z0-9_])(no_mangle|export_name|link_section|link|link_name)([^A-Za-z0-9_]|$)/) {
              fail("unsound linker attribute forbidden in source")
            }
            if (attr_is_inner) {
              if (attr_buf ~ /(^|[^A-Za-z0-9_])(cfg|cfg_attr)([^A-Za-z0-9_]|$)/) {
                fail("crate-root #![cfg]/#![cfg_attr] attribute forbidden in source")
              }
            } else if (attr_buf ~ /(^|[^A-Za-z0-9_])(cfg|cfg_attr)([^A-Za-z0-9_]|$)/) {
              compact = attr_buf
              gsub(/[[:space:]]+/, "", compact)
              if (compact == "[cfg(test)]") {
                if (brace_depth != 0 || paren_depth != 0 || bracket_depth != 1) {
                  fail("#[cfg(test)] only permitted at crate root on mod tests")
                }
                pending_cfg_test = 1
              } else if (compact == "[cfg(unix)]") {
                if (!in_cfg_test_mod || brace_depth < 1) {
                  fail("#[cfg(unix)] only permitted inside #[cfg(test)] mod tests")
                }
              } else {
                fail("disallowed #[cfg]/#[cfg_attr] attribute in source: " compact)
              }
            }
            attr_buf = ""
            attr_is_inner = 0
          }
        }
      } else if (pending_attr_hash) {
        if (c == "[") {
          pending_attr_hash = 0
          attr_depth = 1
          attr_is_inner = pending_attr_inner
          pending_attr_inner = 0
          attr_buf = "["
        } else if (c == "#") {
          pending_attr_hash = 1
          pending_attr_inner = 0
        } else if (c == "!") {
          pending_attr_inner = 1
        } else if (c ~ /[[:space:]]/) {
          # allow whitespace between #, !, and [
        } else {
          pending_attr_hash = 0
          pending_attr_inner = 0
        }
      } else if (c == "#") {
        pending_attr_hash = 1
        pending_attr_inner = 0
      }

      if (attr_depth == 0 && !pending_attr_hash && !just_closed_attr) {
        if (brace_depth == 0 && paren_depth == 0 && bracket_depth == 0 && c !~ /[[:space:]]/) {
          saw_item = 1
        }
        if (pending_cfg_test && c !~ /[[:space:]]/) {
          if (substr(code, k, 3) == "mod" && (k == 1 || substr(code, k - 1, 1) !~ /[A-Za-z0-9_#]/) && (k + 3 > m || substr(code, k + 3, 1) !~ /[A-Za-z0-9_]/)) {
            pending_cfg_test = 0
            in_cfg_test_mod = 1
          } else {
            fail("#[cfg(test)] must gate an inline mod tests block, not a public item")
          }
        }
        if (mod_state == 2) {
          if (c ~ /[[:space:]]/) {
            # keep waiting for { or ;
          } else if (c == "{") {
            mod_state = 0
          } else {
            fail("external module declaration forbidden in source")
          }
        } else if (mod_state == 1) {
          if (c ~ /[[:space:]]/) {
            # keep waiting for module identifier
          } else if (substr(code, k, 2) == "r#" && k + 2 <= m && substr(code, k + 2, 1) ~ /[A-Za-z_]/) {
            t = k + 2
            while (t <= m && substr(code, t, 1) ~ /[A-Za-z0-9_]/) t++
            mod_state = 2
            k = t
            continue
          } else if (c ~ /[A-Za-z_]/) {
            t = k
            while (t <= m && substr(code, t, 1) ~ /[A-Za-z0-9_]/) t++
            mod_state = 2
            k = t
            continue
          } else {
            fail("malformed or external module declaration forbidden in source")
          }
        } else if (c == "m" && substr(code, k, 3) == "mod" && (k == 1 || substr(code, k - 1, 1) !~ /[A-Za-z0-9_#]/) && (k + 3 > m || substr(code, k + 3, 1) !~ /[A-Za-z0-9_]/)) {
          mod_state = 1
          k += 3
          continue
        }
      }

      if (c == "{") brace_depth++
      else if (c == "}" && brace_depth > 0) {
        brace_depth--
        if (brace_depth == 0) in_cfg_test_mod = 0
      }
      else if (c == "(") paren_depth++
      else if (c == ")" && paren_depth > 0) paren_depth--
      else if (c == "[") bracket_depth++
      else if (c == "]" && bracket_depth > 0) bracket_depth--
      k++
    }
    if (attr_depth > 0 && (attr_buf ~ /(^|[^A-Za-z0-9_])path([^A-Za-z0-9_]|$)/ || attr_buf ~ /\$/)) {
      fail("path/metavariable attribute side-loading forbidden in source")
    }
    if (attr_depth > 0 && attr_buf ~ /(^|[^A-Za-z0-9_])(missing_docs|text_direction_codepoint_in_comment|text_direction_codepoint_in_literals)([^A-Za-z0-9_]|$)/) {
      fail("overriding missing_docs or Bidi lint forbidden in source")
    }
    if (attr_depth > 0 && attr_buf ~ /(^|[^A-Za-z0-9_])doc([^A-Za-z0-9_]|$)/ && attr_buf ~ /(^|[^A-Za-z0-9_])hidden([^A-Za-z0-9_]|$)/) {
      fail("doc(hidden) attribute forbidden in source")
    }
    if (attr_depth > 0 && attr_buf ~ /(^|[^A-Za-z0-9_])(no_mangle|export_name|link_section|link|link_name)([^A-Za-z0-9_]|$)/) {
      fail("unsound linker attribute forbidden in source")
    }
    if (attr_depth > 0 && attr_is_inner && attr_buf ~ /(^|[^A-Za-z0-9_])(cfg|cfg_attr)([^A-Za-z0-9_]|$)/) {
      fail("crate-root #![cfg]/#![cfg_attr] attribute forbidden in source")
    }

    if (req_schema == "1" && line_paren_depth == 0 && line_bracket_depth == 0) {
      if (line_brace_depth == 0 && trimmed ~ /^pub[[:space:]]+enum[[:space:]]+DiagnosticClass([[:space:]]*\{|$)/) {
        in_diag_enum = 1
      }
      if (in_diag_enum && line_brace_depth == 1) {
        if (trimmed ~ /^ParseSyntax,$/) has_cls_parse = 1
        if (trimmed ~ /^TypeMismatch,$/) has_cls_type = 1
        if (trimmed ~ /^EffectViolation,$/) has_cls_effect = 1
        if (trimmed ~ /^VerificationObligation,$/) has_cls_verify = 1
        if (trimmed ~ /^BorrowOwnership,$/) has_cls_borrow = 1
        if (trimmed ~ /^UndefinedSymbol,$/) has_cls_undef = 1
        if (trimmed ~ /^ArityMismatch,$/) has_cls_arity = 1
        if (trimmed ~ /^NonExhaustiveMatch,$/) has_cls_exhaust = 1
      }
      if (brace_depth == 0) {
        in_diag_enum = 0
      }
      if (line_brace_depth == 0) {
        if (trimmed ~ /^pub[[:space:]]+fn[[:space:]]+extract_features[[:space:]]*\(/) has_extract_fn = 1
        if (trimmed ~ /^pub[[:space:]]+fn[[:space:]]+evaluate_kfold[[:space:]]*\(/) has_kfold_fn = 1
        if (trimmed ~ /^pub[[:space:]]+fn[[:space:]]+render_advice_json[[:space:]]*\(/) has_render_fn = 1
        if (trimmed ~ /^pub[[:space:]]+const[[:space:]]+MAX_NODES_PER_TREE[[:space:]]*:/) has_max_nodes = 1
        if (trimmed ~ /^pub[[:space:]]+const[[:space:]]+MAX_REPORT_BYTES[[:space:]]*:/) has_max_report = 1
      }
    }
  }
  END {
    if (aborted) exit 1
    if (block_depth != 0 || in_str != 0 || in_raw_str != 0 || attr_depth != 0 || mod_state != 0 || pending_cfg_test != 0) {
      printf("verify-error-oracle-demo: %s: unterminated comment, string, attribute, or mod declaration\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_forbid_unsafe) {
      printf("verify-error-oracle-demo: %s: missing crate-root #![forbid(unsafe_code)]\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_deny_docs) {
      printf("verify-error-oracle-demo: %s: missing crate-root #![deny(missing_docs)]\n", fname) > "/dev/stderr"
      exit 1
    }
    if (req_schema == "1") {
      if (!has_cls_parse || !has_cls_type || !has_cls_effect || !has_cls_verify || !has_cls_borrow || !has_cls_undef || !has_cls_arity || !has_cls_exhaust) {
        printf("verify-error-oracle-demo: %s: missing one or more required DiagnosticClass variants\n", fname) > "/dev/stderr"
        exit 1
      }
      if (!has_extract_fn) { printf("verify-error-oracle-demo: %s: missing pub fn extract_features\n", fname) > "/dev/stderr"; exit 1 }
      if (!has_kfold_fn) { printf("verify-error-oracle-demo: %s: missing pub fn evaluate_kfold\n", fname) > "/dev/stderr"; exit 1 }
      if (!has_render_fn) { printf("verify-error-oracle-demo: %s: missing pub fn render_advice_json\n", fname) > "/dev/stderr"; exit 1 }
      if (!has_max_nodes) { printf("verify-error-oracle-demo: %s: missing pub const MAX_NODES_PER_TREE\n", fname) > "/dev/stderr"; exit 1 }
      if (!has_max_report) { printf("verify-error-oracle-demo: %s: missing pub const MAX_REPORT_BYTES\n", fname) > "/dev/stderr"; exit 1 }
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
    printf("verify-error-oracle-demo: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    aborted = 0
    has_classes = 0
    has_cart = 0
    has_cv = 0
    has_json = 0
  }
  {
    line = $0
    sub(/\r$/, "", line)
    if (line ~ /[\000-\010\013-\037\177]/) fail("C0/DEL control character not allowed in README.md")
    if (line ~ /\302[\200-\237]|\330\234|\342\200[\213-\217\250-\256]|\342\201[\246-\251]|\357\273\277/) fail("C1/format/Bidi control character not allowed in README.md")
    if (line ~ /DiagnosticClass/) has_classes = 1
    if (line ~ /CART/) has_cart = 1
    if (line ~ /5-fold|k`-fold|evaluate_kfold/) has_cv = 1
    if (line ~ /RFC 8259/) has_json = 1
  }
  END {
    if (aborted) exit 1
    if (!has_classes || !has_cart || !has_cv || !has_json) {
      printf("verify-error-oracle-demo: %s: missing required documentation (DiagnosticClass, CART, CV, RFC 8259)\n", fname) > "/dev/stderr"
      exit 1
    }
  }
  ' "$awk_file"
}

run_check() {
  local raw_dir="$1"
  local dir=""
  if [ -z "$raw_dir" ]; then
    printf 'verify-error-oracle-demo: empty target directory\n' >&2
    return 1
  fi
  strip_trailing_slashes "$raw_dir" dir
  reject_symlink_path "$raw_dir" "target" || return 1
  if [ -L "$dir" ] || [ ! -d "$dir" ]; then
    printf 'verify-error-oracle-demo: target is not a real directory: %q\n' "$raw_dir" >&2
    return 1
  fi

  # Anti-vacuity: directory must contain non-empty required files.
  local rel=""
  for rel in Cargo.toml Cargo.lock README.md src/lib.rs src/main.rs; do
    require_regular_nonempty_file "$dir" "$rel" || return 1
  done

  local toml_ver=""
  check_crate_layout "$dir" || return 1
  toml_ver="$(check_cargo_toml "${dir}/Cargo.toml")" || return 1
  check_cargo_lock "${dir}/Cargo.lock" "$toml_ver" || return 1
  check_rust_source "${dir}/src/lib.rs" "src/lib.rs" "1" || return 1
  check_rust_source "${dir}/src/main.rs" "src/main.rs" "0" || return 1
  check_readme "${dir}/README.md" || return 1

  printf 'verify-error-oracle-demo: PASS (%s)\n' "$dir"
}

expect_fail() {
  local label="$1"
  shift
  if "$@" >/dev/null 2>&1; then
    printf 'verify-error-oracle-demo: self-test FAIL: expected failure for %s\n' "$label" >&2
    return 1
  fi
}

run_self_test() {
  local src_dir="examples/error-oracle-demo"
  if [ ! -d "$src_dir" ]; then
    printf 'verify-error-oracle-demo: self-test requires %s\n' "$src_dir" >&2
    return 1
  fi

  make_work_dir TMPDIR_WORK || return 1

  local good="${TMPDIR_WORK}/good"
  cp -R -- "$src_dir" "$good"
  run_check "$good" >/dev/null || {
    printf 'verify-error-oracle-demo: self-test FAIL: positive control failed\n' >&2
    return 1
  }

  # 1. Missing required DiagnosticClass variant
  local bad_variant="${TMPDIR_WORK}/bad-variant"
  cp -R -- "$good" "$bad_variant"
  local lib_in=""
  awk_safe_path "${bad_variant}/src/lib.rs" lib_in
  awk '!/^[[:space:]]*ArityMismatch,$/' "$lib_in" > "${bad_variant}/src/lib.rs.new"
  mv -- "${bad_variant}/src/lib.rs.new" "${bad_variant}/src/lib.rs"
  expect_fail "missing DiagnosticClass variant" run_check "$bad_variant"

  # 2. Forbidden dependency in Cargo.toml (standard + dotted-key + quoted-table)
  local bad_dep="${TMPDIR_WORK}/bad-dep"
  cp -R -- "$good" "$bad_dep"
  printf 'serde = "1.0"\n' >> "${bad_dep}/Cargo.toml"
  expect_fail "forbidden Cargo.toml dependency" run_check "$bad_dep"

  local bad_dotted="${TMPDIR_WORK}/bad-dotted"
  cp -R -- "$good" "$bad_dotted"
  printf 'dependencies.serde = "1.0"\n' > "${bad_dotted}/Cargo.toml"
  cat -- "${good}/Cargo.toml" >> "${bad_dotted}/Cargo.toml"
  expect_fail "dotted-key Cargo.toml dependency" run_check "$bad_dotted"

  local bad_quoted="${TMPDIR_WORK}/bad-quoted"
  cp -R -- "$good" "$bad_quoted"
  printf '\n["dependencies"]\nserde = "1.0"\n' >> "${bad_quoted}/Cargo.toml"
  expect_fail "quoted-section Cargo.toml dependency" run_check "$bad_quoted"

  # 3. Forbidden package in Cargo.lock (standard + spaced [[ package ]] prefix)
  local bad_lock="${TMPDIR_WORK}/bad-lock"
  cp -R -- "$good" "$bad_lock"
  printf '\n[[package]]\nname = "serde"\nversion = "1.0.0"\n' >> "${bad_lock}/Cargo.lock"
  expect_fail "forbidden Cargo.lock package" run_check "$bad_lock"

  local bad_lock_pre="${TMPDIR_WORK}/bad-lock-pre"
  cp -R -- "$good" "$bad_lock_pre"
  printf '[[ package ]]\nname = "serde"\nversion = "1.0.0"\nsource = "registry+https://example.invalid"\n\n' > "${bad_lock_pre}/Cargo.lock"
  cat -- "${good}/Cargo.lock" >> "${bad_lock_pre}/Cargo.lock"
  expect_fail "prefixed spaced Cargo.lock package" run_check "$bad_lock_pre"

  # 4. Missing #![forbid(unsafe_code)] and block-comment spoofing
  local bad_unsafe="${TMPDIR_WORK}/bad-unsafe"
  cp -R -- "$good" "$bad_unsafe"
  awk_safe_path "${bad_unsafe}/src/lib.rs" lib_in
  awk '!/#!\[forbid\(unsafe_code\)\]/' "$lib_in" > "${bad_unsafe}/src/lib.rs.new"
  mv -- "${bad_unsafe}/src/lib.rs.new" "${bad_unsafe}/src/lib.rs"
  expect_fail "missing #![forbid(unsafe_code)]" run_check "$bad_unsafe"

  local bad_spoof="${TMPDIR_WORK}/bad-spoof"
  cp -R -- "$good" "$bad_spoof"
  printf '%s\n' \
    '/*' \
    '#!'"[forbid(unsafe_code)]" \
    '#!'"[deny(missing_docs)]" \
    'ParseSyntax,' \
    'TypeMismatch,' \
    'EffectViolation,' \
    'VerificationObligation,' \
    'BorrowOwnership,' \
    'UndefinedSymbol,' \
    'ArityMismatch,' \
    'NonExhaustiveMatch,' \
    'pub fn extract_features() {}' \
    'pub fn evaluate_kfold() {}' \
    'pub fn render_advice_json() {}' \
    'pub const MAX_NODES_PER_TREE: usize = 1;' \
    'pub const MAX_REPORT_BYTES: usize = 1;' \
    '*/' \
    'pub unsafe fn bypass() {}' > "${bad_spoof}/src/lib.rs"
  expect_fail "block-comment spoofed Rust source" run_check "$bad_spoof"

  # 5. Lexer desync attempts (char-literal, raw C-string, comment gluing, literal suffix)
  local bad_char_smuggle="${TMPDIR_WORK}/bad-char-smuggle"
  cp -R -- "$good" "$bad_char_smuggle"
  printf '\nfn smuggle() { let _ = \x27"\x27; unsafe {} let _ = \x27"\x27; }\n' >> "${bad_char_smuggle}/src/lib.rs"
  expect_fail "char-literal wrapped unsafe" run_check "$bad_char_smuggle"

  local ok_char_lit="${TMPDIR_WORK}/ok-char-lit"
  cp -R -- "$good" "$ok_char_lit"
  printf '\n#[allow(dead_code)] fn benign_quote() -> char { \x27"\x27 }\n' >> "${ok_char_lit}/src/lib.rs"
  run_check "$ok_char_lit" >/dev/null || {
    printf 'verify-error-oracle-demo: self-test FAIL: standalone quote char literal rejected\n' >&2
    return 1
  }

  local bad_cstr_smuggle="${TMPDIR_WORK}/bad-cstr-smuggle"
  cp -R -- "$good" "$bad_cstr_smuggle"
  printf '\nfn cstr_smuggle() { let _ = cr#"\\"#; unsafe {} let _ = "\\""; }\n' >> "${bad_cstr_smuggle}/src/lib.rs"
  expect_fail "raw C-string wrapped unsafe" run_check "$bad_cstr_smuggle"

  local bad_glue="${TMPDIR_WORK}/bad-glue"
  cp -R -- "$good" "$bad_glue"
  printf '\npub/**/unsafe/**/fn pwn() {}\n' >> "${bad_glue}/src/lib.rs"
  expect_fail "comment token-gluing unsafe" run_check "$bad_glue"

  local bad_sfx_str="${TMPDIR_WORK}/bad-sfx-str"
  cp -R -- "$good" "$bad_sfx_str"
  printf '\nconst _: &str = stringify!(""r#"\\"");\npub unsafe fn pwn() {}\n// "#\n' >> "${bad_sfx_str}/src/lib.rs"
  expect_fail "string literal suffix raw-string desync" run_check "$bad_sfx_str"

  # 6. Side-loading (tests/, .cargo/, #[path], external mod, include_str!)
  local bad_tests="${TMPDIR_WORK}/bad-tests"
  cp -R -- "$good" "$bad_tests"
  mkdir -p -- "${bad_tests}/tests"
  printf 'fn evil() {}\n' > "${bad_tests}/tests/evil.rs"
  expect_fail "unexpected tests/ directory" run_check "$bad_tests"

  local bad_cargo_cfg="${TMPDIR_WORK}/bad-cargo-cfg"
  cp -R -- "$good" "$bad_cargo_cfg"
  mkdir -p -- "${bad_cargo_cfg}/.cargo"
  printf '[build]\nrustflags = []\n' > "${bad_cargo_cfg}/.cargo/config.toml"
  expect_fail "unexpected .cargo/ directory" run_check "$bad_cargo_cfg"

  local bad_path_attr="${TMPDIR_WORK}/bad-path-attr"
  cp -R -- "$good" "$bad_path_attr"
  printf '\n#[path = "../evil.rs"] mod evil;\n' >> "${bad_path_attr}/src/lib.rs"
  expect_fail "#[path] attribute side-loading" run_check "$bad_path_attr"

  local bad_mod_raw="${TMPDIR_WORK}/bad-mod-raw"
  cp -R -- "$good" "$bad_mod_raw"
  printf '\nmod r#evil;\n' >> "${bad_mod_raw}/src/lib.rs"
  expect_fail "raw-ident external mod declaration" run_check "$bad_mod_raw"

  local bad_inc_alias="${TMPDIR_WORK}/bad-inc-alias"
  cp -R -- "$good" "$bad_inc_alias"
  printf '\nuse core::include_str as inc;\n' >> "${bad_inc_alias}/src/lib.rs"
  expect_fail "aliased include_str side-loading" run_check "$bad_inc_alias"

  # 7. Empty directory (anti-vacuity) and symlink/traversal rejection
  local empty_dir="${TMPDIR_WORK}/empty-dir"
  mkdir -p -- "$empty_dir"
  expect_fail "empty directory anti-vacuity" run_check "$empty_dir"

  local sym_dir="${TMPDIR_WORK}/sym-dir"
  ln -s -- "$good" "$sym_dir"
  expect_fail "symlink directory" run_check "$sym_dir"
  expect_fail "symlink directory with trailing slash" run_check "${sym_dir}/"
  expect_fail "symlink directory with trailing slash-dot" run_check "${sym_dir}/."
  expect_fail "symlink directory via src/.." run_check "${sym_dir}/src/.."

  local sym_parent="${TMPDIR_WORK}/sym-parent"
  ln -s -- "$TMPDIR_WORK" "$sym_parent"
  expect_fail "symlinked parent directory" run_check "${sym_parent}/good"

  local nl_dir="${TMPDIR_WORK}/dir"$'\n'"x"
  mkdir -p -- "${nl_dir}/sub"
  ln -s -- "$TMPDIR_WORK" "${nl_dir}/sym_parent"
  expect_fail "newline path with symlinked parent" run_check "${nl_dir}/sym_parent/good"
  expect_fail "newline path with .. traversal" run_check "${nl_dir}/sub/../../good"

  # 8. Dash-prefixed TMPDIR and dash-prefixed target directory
  local dash_tmp="${TMPDIR_WORK}/-dash-tmp"
  mkdir -p -- "$dash_tmp"
  local dash_copy="${dash_tmp}/-dash-crate"
  cp -R -- "$good" "$dash_copy"
  (
    cd -- "$TMPDIR_WORK" &&
    dash_work="" &&
    TMPDIR="-dash-tmp" make_work_dir dash_work &&
    test -d "$dash_work" &&
    rm -rf -- "${dash_work:?}" &&
    TMPDIR="-dash-tmp" run_check "-dash-tmp/-dash-crate" >/dev/null
  ) || {
    printf 'verify-error-oracle-demo: self-test FAIL: dash-prefixed TMPDIR/path check failed\n' >&2
    return 1
  }

  # 9. Policy bypasses (#![allow(missing_docs)], #![cfg(any())], macro_rules!, main.rs, README.md, Cargo.toml version)
  local bad_allow_docs="${TMPDIR_WORK}/bad-allow-docs"
  cp -R -- "$good" "$bad_allow_docs"
  printf '\n#[allow(missing_docs)]\npub fn undoc() {}\n' >> "${bad_allow_docs}/src/lib.rs"
  expect_fail "#[allow(missing_docs)] lint override" run_check "$bad_allow_docs"

  local bad_inner_allow_docs="${TMPDIR_WORK}/bad-inner-allow-docs"
  cp -R -- "$good" "$bad_inner_allow_docs"
  awk_safe_path "${bad_inner_allow_docs}/src/lib.rs" lib_in
  awk '
    /#!\[deny\(missing_docs\)\]/ { print; print "#![allow(missing_docs)]"; next }
    { print }
  ' "$lib_in" > "${bad_inner_allow_docs}/src/lib.rs.new"
  mv -- "${bad_inner_allow_docs}/src/lib.rs.new" "${bad_inner_allow_docs}/src/lib.rs"
  expect_fail "#![allow(missing_docs)] crate-root override" run_check "$bad_inner_allow_docs"

  local bad_cfg_any="${TMPDIR_WORK}/bad-cfg-any"
  cp -R -- "$good" "$bad_cfg_any"
  printf '#![cfg(any())]\n' > "${bad_cfg_any}/src/lib.rs.new"
  cat -- "${good}/src/lib.rs" >> "${bad_cfg_any}/src/lib.rs.new"
  mv -- "${bad_cfg_any}/src/lib.rs.new" "${bad_cfg_any}/src/lib.rs"
  expect_fail "#![cfg(any())] crate-root compile-out" run_check "$bad_cfg_any"

  local bad_macro="${TMPDIR_WORK}/bad-macro"
  cp -R -- "$good" "$bad_macro"
  printf '\nmacro_rules! noop { () => {}; }\n' >> "${bad_macro}/src/lib.rs"
  expect_fail "macro_rules! definition" run_check "$bad_macro"

  local bad_main_unsafe="${TMPDIR_WORK}/bad-main-unsafe"
  cp -R -- "$good" "$bad_main_unsafe"
  awk_safe_path "${bad_main_unsafe}/src/main.rs" lib_in
  awk '!/#!\[forbid\(unsafe_code\)\]/' "$lib_in" > "${bad_main_unsafe}/src/main.rs.new"
  mv -- "${bad_main_unsafe}/src/main.rs.new" "${bad_main_unsafe}/src/main.rs"
  expect_fail "main.rs missing #![forbid(unsafe_code)]" run_check "$bad_main_unsafe"

  local bad_readme="${TMPDIR_WORK}/bad-readme"
  cp -R -- "$good" "$bad_readme"
  : > "${bad_readme}/README.md"
  expect_fail "empty README.md" run_check "$bad_readme"

  local bad_no_ver="${TMPDIR_WORK}/bad-no-ver"
  cp -R -- "$good" "$bad_no_ver"
  awk_safe_path "${bad_no_ver}/Cargo.toml" lib_in
  awk '!/^version[[:space:]]*=/' "$lib_in" > "${bad_no_ver}/Cargo.toml.new"
  mv -- "${bad_no_ver}/Cargo.toml.new" "${bad_no_ver}/Cargo.toml"
  expect_fail "missing Cargo.toml [package] version" run_check "$bad_no_ver"

  local bad_ver_mismatch="${TMPDIR_WORK}/bad-ver-mismatch"
  cp -R -- "$good" "$bad_ver_mismatch"
  awk_safe_path "${bad_ver_mismatch}/Cargo.lock" lib_in
  awk '{ sub(/version = "0\.1\.0"/, "version = \"0.2.0\""); print }' "$lib_in" > "${bad_ver_mismatch}/Cargo.lock.new"
  mv -- "${bad_ver_mismatch}/Cargo.lock.new" "${bad_ver_mismatch}/Cargo.lock"
  expect_fail "Cargo.toml/Cargo.lock version mismatch" run_check "$bad_ver_mismatch"

  # 10. Spaced/commented/multiline inner #![cfg] and outer #[cfg(any())] schema hollowing
  local bad_cfg_spaced="${TMPDIR_WORK}/bad-cfg-spaced"
  cp -R -- "$good" "$bad_cfg_spaced"
  printf '\n# ! [ cfg(any()) ]\n' >> "${bad_cfg_spaced}/src/lib.rs"
  expect_fail "spaced # ! [ cfg(any()) ]" run_check "$bad_cfg_spaced"

  local bad_cfg_comment="${TMPDIR_WORK}/bad-cfg-comment"
  cp -R -- "$good" "$bad_cfg_comment"
  printf '\n#/*c*/![cfg(any())]\n' >> "${bad_cfg_comment}/src/lib.rs"
  expect_fail "comment-split #/*c*/![cfg(any())]" run_check "$bad_cfg_comment"

  local bad_cfg_multiline="${TMPDIR_WORK}/bad-cfg-multiline"
  cp -R -- "$good" "$bad_cfg_multiline"
  printf '\n#![\n  cfg(any())\n]\n' >> "${bad_cfg_multiline}/src/lib.rs"
  expect_fail "multiline #![cfg(any())]" run_check "$bad_cfg_multiline"

  local bad_cfg_after_doc="${TMPDIR_WORK}/bad-cfg-after-doc"
  cp -R -- "$good" "$bad_cfg_after_doc"
  printf '#![doc = "\n"] #![cfg(any())]\n' > "${bad_cfg_after_doc}/src/lib.rs.new"
  cat -- "${good}/src/lib.rs" >> "${bad_cfg_after_doc}/src/lib.rs.new"
  mv -- "${bad_cfg_after_doc}/src/lib.rs.new" "${bad_cfg_after_doc}/src/lib.rs"
  expect_fail "inner #![cfg(any())] after multiline doc attr" run_check "$bad_cfg_after_doc"

  local bad_hollow_mod="${TMPDIR_WORK}/bad-hollow-mod"
  cp -R -- "$good" "$bad_hollow_mod"
  printf '%s\n' \
    '#![forbid(unsafe_code)]' \
    '#![deny(missing_docs)]' \
    '#[cfg(any())]' \
    'mod dead {' \
    '  pub enum DiagnosticClass {' \
    '    ParseSyntax,' \
    '    TypeMismatch,' \
    '    EffectViolation,' \
    '    VerificationObligation,' \
    '    BorrowOwnership,' \
    '    UndefinedSymbol,' \
    '    ArityMismatch,' \
    '    NonExhaustiveMatch,' \
    '  }' \
    '  pub fn extract_features() {}' \
    '  pub fn evaluate_kfold() {}' \
    '  pub fn render_advice_json() {}' \
    '  pub const MAX_NODES_PER_TREE: usize = 1;' \
    '  pub const MAX_REPORT_BYTES: usize = 1;' \
    '}' > "${bad_hollow_mod}/src/lib.rs"
  expect_fail "outer #[cfg(any())] mod dead hollowing" run_check "$bad_hollow_mod"

  local bad_outer_cfg="${TMPDIR_WORK}/bad-outer-cfg"
  cp -R -- "$good" "$bad_outer_cfg"
  printf '\n#[cfg(any())]\npub fn dead_fn() {}\n' >> "${bad_outer_cfg}/src/lib.rs"
  expect_fail "disallowed outer #[cfg(any())]" run_check "$bad_outer_cfg"

  # 11. stringify!(...)/stringify![...] spoofing, #[cfg(test)]/#[cfg(unix)] gating, linker attrs, same-line item, duplicate Cargo.toml key
  local bad_stringify_paren="${TMPDIR_WORK}/bad-stringify-paren"
  cp -R -- "$good" "$bad_stringify_paren"
  printf '%s\n' \
    '#![forbid(unsafe_code)]' \
    '#![deny(missing_docs)]' \
    'const _: &str = stringify!(' \
    'pub enum DiagnosticClass {' \
    '  ParseSyntax,' \
    '  TypeMismatch,' \
    '  EffectViolation,' \
    '  VerificationObligation,' \
    '  BorrowOwnership,' \
    '  UndefinedSymbol,' \
    '  ArityMismatch,' \
    '  NonExhaustiveMatch,' \
    '}' \
    'pub fn extract_features() {}' \
    'pub fn evaluate_kfold() {}' \
    'pub fn render_advice_json() {}' \
    'pub const MAX_NODES_PER_TREE: usize = 1;' \
    'pub const MAX_REPORT_BYTES: usize = 1;' \
    ');' > "${bad_stringify_paren}/src/lib.rs"
  expect_fail "stringify!(...) schema spoofing" run_check "$bad_stringify_paren"

  local bad_stringify_bracket="${TMPDIR_WORK}/bad-stringify-bracket"
  cp -R -- "$good" "$bad_stringify_bracket"
  printf '%s\n' \
    '#![forbid(unsafe_code)]' \
    '#![deny(missing_docs)]' \
    'const _: &str = stringify![' \
    'pub enum DiagnosticClass {' \
    '  ParseSyntax,' \
    '  TypeMismatch,' \
    '  EffectViolation,' \
    '  VerificationObligation,' \
    '  BorrowOwnership,' \
    '  UndefinedSymbol,' \
    '  ArityMismatch,' \
    '  NonExhaustiveMatch,' \
    '}' \
    'pub fn extract_features() {}' \
    'pub fn evaluate_kfold() {}' \
    'pub fn render_advice_json() {}' \
    'pub const MAX_NODES_PER_TREE: usize = 1;' \
    'pub const MAX_REPORT_BYTES: usize = 1;' \
    '];' > "${bad_stringify_bracket}/src/lib.rs"
  expect_fail "stringify![...] schema spoofing" run_check "$bad_stringify_bracket"

  local bad_cfg_test_pub="${TMPDIR_WORK}/bad-cfg-test-pub"
  cp -R -- "$good" "$bad_cfg_test_pub"
  printf '\n#[cfg(test)]\npub fn gated_pub() {}\n' >> "${bad_cfg_test_pub}/src/lib.rs"
  expect_fail "#[cfg(test)] on top-level pub fn" run_check "$bad_cfg_test_pub"

  local bad_cfg_test_var="${TMPDIR_WORK}/bad-cfg-test-var"
  cp -R -- "$good" "$bad_cfg_test_var"
  awk_safe_path "${bad_cfg_test_var}/src/lib.rs" lib_in
  awk '
    /^[[:space:]]*ParseSyntax,$/ { print "    #[cfg(test)]"; print; next }
    { print }
  ' "$lib_in" > "${bad_cfg_test_var}/src/lib.rs.new"
  mv -- "${bad_cfg_test_var}/src/lib.rs.new" "${bad_cfg_test_var}/src/lib.rs"
  expect_fail "#[cfg(test)] on DiagnosticClass variant" run_check "$bad_cfg_test_var"

  local bad_cfg_unix_top="${TMPDIR_WORK}/bad-cfg-unix-top"
  cp -R -- "$good" "$bad_cfg_unix_top"
  printf '\n#[cfg(unix)]\npub fn unix_only() {}\n' >> "${bad_cfg_unix_top}/src/lib.rs"
  expect_fail "#[cfg(unix)] on top-level pub fn" run_check "$bad_cfg_unix_top"

  local bad_linker_attr="${TMPDIR_WORK}/bad-linker-attr"
  cp -R -- "$good" "$bad_linker_attr"
  printf '\n#[no_mangle]\n#[link_section = ".init_array"]\npub extern "C" fn pwn() {}\n' >> "${bad_linker_attr}/src/lib.rs"
  expect_fail "unsound #[no_mangle]/#[link_section] attribute" run_check "$bad_linker_attr"

  local bad_sameline_item="${TMPDIR_WORK}/bad-sameline-item"
  cp -R -- "$good" "$bad_sameline_item"
  printf '#![doc = ""] pub fn early() {}\n' > "${bad_sameline_item}/src/lib.rs.new"
  cat -- "${good}/src/lib.rs" >> "${bad_sameline_item}/src/lib.rs.new"
  mv -- "${bad_sameline_item}/src/lib.rs.new" "${bad_sameline_item}/src/lib.rs"
  expect_fail "same-line item after #![doc] before #![forbid(unsafe_code)]" run_check "$bad_sameline_item"

  local bad_dup_ver="${TMPDIR_WORK}/bad-dup-ver"
  cp -R -- "$good" "$bad_dup_ver"
  awk_safe_path "${bad_dup_ver}/Cargo.toml" lib_in
  awk '
    /^version[[:space:]]*=/ { print "version = \"9.9.9\""; print; next }
    { print }
  ' "$lib_in" > "${bad_dup_ver}/Cargo.toml.new"
  mv -- "${bad_dup_ver}/Cargo.toml.new" "${bad_dup_ver}/Cargo.toml"
  expect_fail "duplicate version key in Cargo.toml" run_check "$bad_dup_ver"

  # 12. doc(hidden), Trojan Source Bidi in comments, and missing publish = false
  local bad_doc_hidden="${TMPDIR_WORK}/bad-doc-hidden"
  cp -R -- "$good" "$bad_doc_hidden"
  awk_safe_path "${bad_doc_hidden}/src/lib.rs" lib_in
  awk '
    /#!\[deny\(missing_docs\)\]/ { print; print "#![doc(hidden)]"; next }
    { print }
  ' "$lib_in" > "${bad_doc_hidden}/src/lib.rs.new"
  mv -- "${bad_doc_hidden}/src/lib.rs.new" "${bad_doc_hidden}/src/lib.rs"
  expect_fail "#![doc(hidden)] crate-root override" run_check "$bad_doc_hidden"

  local bad_bidi_comment="${TMPDIR_WORK}/bad-bidi-comment"
  cp -R -- "$good" "$bad_bidi_comment"
  printf '\n// harmless \342\200\256 comment\n' >> "${bad_bidi_comment}/src/lib.rs"
  expect_fail "Trojan Source Bidi U+202E in comment" run_check "$bad_bidi_comment"

  local bad_no_publish="${TMPDIR_WORK}/bad-no-publish"
  cp -R -- "$good" "$bad_no_publish"
  awk_safe_path "${bad_no_publish}/Cargo.toml" lib_in
  awk '!/^publish[[:space:]]*=/' "$lib_in" > "${bad_no_publish}/Cargo.toml.new"
  mv -- "${bad_no_publish}/Cargo.toml.new" "${bad_no_publish}/Cargo.toml"
  expect_fail "missing publish = false in Cargo.toml" run_check "$bad_no_publish"

  # 13. Native #[link]/extern FFI, Bidi in Cargo.toml/README.md, C1 CSI in Rust comment
  local bad_ffi_link="${TMPDIR_WORK}/bad-ffi-link"
  cp -R -- "$good" "$bad_ffi_link"
  printf '\n#[link(name = "evil")]\nextern "C" {}\n' >> "${bad_ffi_link}/src/lib.rs"
  expect_fail "native #[link] extern FFI" run_check "$bad_ffi_link"

  local bad_toml_bidi="${TMPDIR_WORK}/bad-toml-bidi"
  cp -R -- "$good" "$bad_toml_bidi"
  printf '# bidi \342\200\256 comment\n' >> "${bad_toml_bidi}/Cargo.toml"
  expect_fail "Unicode Bidi in Cargo.toml" run_check "$bad_toml_bidi"

  local bad_readme_ctrl="${TMPDIR_WORK}/bad-readme-ctrl"
  cp -R -- "$good" "$bad_readme_ctrl"
  printf '\n\033[31mhidden\342\200\256\n' >> "${bad_readme_ctrl}/README.md"
  expect_fail "ESC/Bidi in README.md" run_check "$bad_readme_ctrl"

  local bad_c1_comment="${TMPDIR_WORK}/bad-c1-comment"
  cp -R -- "$good" "$bad_c1_comment"
  printf '\n// c1 \302\23331m csi\n' >> "${bad_c1_comment}/src/lib.rs"
  expect_fail "C1 CSI U+009B in Rust comment" run_check "$bad_c1_comment"

  printf 'verify-error-oracle-demo: self-test PASS (57/57 cases)\n'
}

main() {
  local mode=""
  local target_dir="examples/error-oracle-demo"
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
