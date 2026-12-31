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
  created="$(mktemp -d -- "${tmp_base}/verify-cot-selfplay.XXXXXX")" || return 1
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
    printf 'verify-cot-selfplay-pipeline: %s: newline/CR not allowed in path: %q\n' "$label" "$raw" >&2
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
      printf 'verify-cot-selfplay-pipeline: %s: parent traversal (..) not allowed in path: %q\n' "$label" "$raw" >&2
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
      printf 'verify-cot-selfplay-pipeline: %s: symlink not allowed in path: %q\n' "$label" "$raw" >&2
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
    printf 'verify-cot-selfplay-pipeline: %s: root directory must not be a symlink: %q\n' "$label" "$root" >&2
    return 1
  fi
  if [ -z "$relpath" ]; then
    return 0
  fi
  IFS='/' read -r -d '' -a parts < <(printf '%s\0' "$relpath") || true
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
      printf 'verify-cot-selfplay-pipeline: symlink forbidden in crate root: %q\n' "$base" >&2
      return 1
    fi
    case "$base" in
      Cargo.toml|Cargo.lock|README.md)
        if [ ! -f "$entry" ]; then
          shopt -u dotglob nullglob
          printf 'verify-cot-selfplay-pipeline: expected regular file in crate root: %q\n' "$base" >&2
          return 1
        fi
        ;;
      src)
        if [ ! -d "$entry" ]; then
          shopt -u dotglob nullglob
          printf 'verify-cot-selfplay-pipeline: expected directory for src/\n' >&2
          return 1
        fi
        ;;
      *)
        shopt -u dotglob nullglob
        printf 'verify-cot-selfplay-pipeline: unexpected entry in crate root: %q\n' "$base" >&2
        return 1
        ;;
    esac
  done
  for entry in "${dir}/src/"*; do
    src_found=$((src_found + 1))
    base="${entry##*/}"
    if [ -L "$entry" ] || [ ! -f "$entry" ]; then
      shopt -u dotglob nullglob
      printf 'verify-cot-selfplay-pipeline: unexpected non-regular entry in src/: %q\n' "$base" >&2
      return 1
    fi
    case "$base" in
      lib.rs|main.rs) ;;
      *)
        shopt -u dotglob nullglob
        printf 'verify-cot-selfplay-pipeline: unexpected source file in src/: %q\n' "$base" >&2
        return 1
        ;;
    esac
  done
  shopt -u dotglob nullglob
  if [ "$root_found" -ne 4 ]; then
    printf 'verify-cot-selfplay-pipeline: expected exactly 4 entries in crate root (found %d)\n' "$root_found" >&2
    return 1
  fi
  if [ "$src_found" -ne 2 ]; then
    printf 'verify-cot-selfplay-pipeline: expected exactly 2 files in src/ (found %d)\n' "$src_found" >&2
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
    printf("verify-cot-selfplay-pipeline: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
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

    if (line ~ /^\[/) {
      if (line == "[package]") {
        section = "package"
        has_package = 1
      } else if (line == "[workspace]") {
        section = "workspace"
        has_workspace = 1
      } else if (line == "[dependencies]") {
        section = "dependencies"
      } else {
        fail("disallowed TOML section header: " line)
      }
      next
    }

    if (section == "package") {
      if (line ~ /^name[[:space:]]*=[[:space:]]*"cot-selfplay-pipeline"$/) {
        has_name = 1
      } else if (line ~ /^version[[:space:]]*=[[:space:]]*"[0-9]+\.[0-9]+\.[0-9]+"$/) {
        # allowed
      } else if (line ~ /^edition[[:space:]]*=[[:space:]]*"2021"$/) {
        has_edition = 1
      } else if (line ~ /^publish[[:space:]]*=[[:space:]]*false$/) {
        # allowed
      } else if (line ~ /^description[[:space:]]*=[[:space:]]*"[^"]*"$/) {
        # allowed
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

# Fail-closed allowlist parser for Cargo.lock.
# Only lockfile version header + a single [[package]] for cot-selfplay-pipeline
# with name and semver version are permitted.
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
  function reject_literal_suffix(s, pos, slen) {
    if (pos <= slen && substr(s, pos, 1) ~ /[A-Za-z_\200-\377]/) {
      fail("string/char literal suffix forbidden in source")
    }
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    aborted = 0
    saw_lock_ver = 0
    pkg_count = 0
    seen_self = 0
    seen_pkg_ver = 0
    in_pkg = 0
  }
  {
    line = $0
    sub(/\r$/, "", line)
    if (line ~ /[\000-\010\013-\037\177]/) fail("control character not allowed")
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
      fail("Cargo.lock must contain only cot-selfplay-pipeline")
    }
    if (line == "name = \"cot-selfplay-pipeline\"") {
      if (seen_self) fail("duplicate package name in Cargo.lock")
      seen_self = 1
      next
    }
    if (line ~ /^version[[:space:]]*=[[:space:]]*"[0-9]+\.[0-9]+\.[0-9]+"$/) {
      if (seen_pkg_ver) fail("duplicate package version in Cargo.lock")
      seen_pkg_ver = 1
      next
    }
    fail("disallowed entry in Cargo.lock [[package]]: " line)
  }
  END {
    if (aborted) exit 1
    if (pkg_count != 1 || !seen_self || !seen_pkg_ver) {
      printf("verify-cot-selfplay-pipeline: %s: expected exactly one cot-selfplay-pipeline package entry (found %d)\n", fname, pkg_count) > "/dev/stderr"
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
    printf("verify-cot-selfplay-pipeline: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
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
    attr_depth = 0
    mod_state = 0
    saw_item = 0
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
    raw = $0
    sub(/\r$/, "", raw)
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
          # Raw lifetime token: tick + r#ident (ASCII-only; non-ASCII falls through)
          j = i + 3
          while (j <= n && substr(raw, j, 1) ~ /[A-Za-z0-9_]/) j++
          code = code substr(raw, i, j - i)
          i = j
          continue
        } else if (i + 1 <= n && nxt ~ /[A-Za-z_]/) {
          # Lifetime token: tick + ident (ASCII-only; non-ASCII falls through)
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
    if (brace_depth == 0 && paren_depth == 0 && bracket_depth == 0 && !saw_item) {
      if (trimmed == "#![forbid(unsafe_code)]") {
        has_forbid_unsafe = 1
        next
      }
      if (trimmed == "#![deny(missing_docs)]") {
        has_deny_docs = 1
        next
      }
      if (trimmed !~ /^#!\[[^]]*\]$/) {
        saw_item = 1
      }
    }

    if (trimmed ~ /(^|[^A-Za-z0-9_])unsafe([^A-Za-z0-9_]|$)/) {
      fail("unsafe keyword forbidden in source")
    }
    if (trimmed ~ /(^|[^A-Za-z0-9_])macro_rules([^A-Za-z0-9_]|$)/) {
      fail("macro_rules! definitions forbidden in standalone pipeline source")
    }
    if (trimmed ~ /(^|[^A-Za-z0-9_])include(_str|_bytes)?([^A-Za-z0-9_]|$)/) {
      fail("include/include_str/include_bytes forbidden in source")
    }

    # Scan stripped code to update nesting depths, track cross-line attribute
    # spans (rejecting `path` or `$`), and track cross-line `mod` declarations
    # (forbidding external `mod <name>;` / `mod r#<name>;` across lines).
    attr_buf = ""
    m = length(code)
    k = 1
    while (k <= m) {
      c = substr(code, k, 1)
      if (attr_depth > 0) {
        attr_buf = attr_buf c
        if (c == "[") attr_depth++
        else if (c == "]") {
          attr_depth--
          if (attr_depth == 0) {
            if (attr_buf ~ /(^|[^A-Za-z0-9_])path([^A-Za-z0-9_]|$)/ || attr_buf ~ /\$/) {
              fail("path/metavariable attribute side-loading forbidden in source")
            }
            attr_buf = ""
          }
        }
      } else if (pending_attr_hash) {
        if (c == "[") {
          pending_attr_hash = 0
          attr_depth = 1
          attr_buf = "["
        } else if (c == "#") {
          pending_attr_hash = 1
        } else if (c == "!" || c ~ /[[:space:]]/) {
          # allow optional ! and whitespace between # and [
        } else {
          pending_attr_hash = 0
        }
      } else if (c == "#") {
        pending_attr_hash = 1
      }

      # Cross-line `mod` state machine (outside attributes):
      if (attr_depth == 0) {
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
      else if (c == "}" && brace_depth > 0) brace_depth--
      else if (c == "(") paren_depth++
      else if (c == ")" && paren_depth > 0) paren_depth--
      else if (c == "[") bracket_depth++
      else if (c == "]" && bracket_depth > 0) bracket_depth--
      k++
    }
    if (attr_depth > 0 && (attr_buf ~ /(^|[^A-Za-z0-9_])path([^A-Za-z0-9_]|$)/ || attr_buf ~ /\$/)) {
      fail("path/metavariable attribute side-loading forbidden in source")
    }

    if (req_schema == "1") {
      if (trimmed ~ /^pub[[:space:]]+bottleneck[[:space:]]*:[[:space:]]*String/) has_bottleneck = 1
      if (trimmed ~ /^pub[[:space:]]+stride_or_reuse[[:space:]]*:[[:space:]]*String/) has_stride = 1
      if (trimmed ~ /^pub[[:space:]]+why_step[[:space:]]*:[[:space:]]*String/) has_why_step = 1
      if (trimmed ~ /^pub[[:space:]]+step[[:space:]]*:[[:space:]]*String/) has_step = 1
      if (trimmed ~ /^Rust,/) has_target_rust = 1
      if (trimmed ~ /^Ptx,/) has_target_ptx = 1
      if (trimmed ~ /^Asm,/) has_target_asm = 1
      if (trimmed ~ /^Rattle,/) has_target_rattle = 1
      if (trimmed ~ /^Lean,/) has_target_lean = 1
      if (trimmed ~ /^pub[[:space:]]+fn[[:space:]]+check_sealed_split[[:space:]]*\(/) has_sealed_fn = 1
      if (trimmed ~ /^pub[[:space:]]+fn[[:space:]]+build_sft_mixture[[:space:]]*\(/) has_mixture_fn = 1
      if (trimmed ~ /^pub[[:space:]]+fn[[:space:]]+render_jsonl[[:space:]]*\(/) has_jsonl_fn = 1
    }
  }
  END {
    if (aborted) exit 1
    if (block_depth != 0 || in_str != 0 || in_raw_str != 0) {
      printf("verify-cot-selfplay-pipeline: %s: unterminated comment or string literal\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_forbid_unsafe) {
      printf("verify-cot-selfplay-pipeline: %s: missing crate-root #![forbid(unsafe_code)]\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_deny_docs) {
      printf("verify-cot-selfplay-pipeline: %s: missing crate-root #![deny(missing_docs)]\n", fname) > "/dev/stderr"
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
  local raw_dir="$1"
  local dir=""
  if [ -z "$raw_dir" ]; then
    printf 'verify-cot-selfplay-pipeline: empty target directory\n' >&2
    return 1
  fi
  strip_trailing_slashes "$raw_dir" dir
  reject_symlink_path "$raw_dir" "target" || return 1
  if [ -L "$dir" ] || [ ! -d "$dir" ]; then
    printf 'verify-cot-selfplay-pipeline: target is not a real directory: %q\n' "$raw_dir" >&2
    return 1
  fi

  # Anti-vacuity: directory must contain non-empty required files.
  local rel=""
  for rel in Cargo.toml Cargo.lock README.md src/lib.rs src/main.rs; do
    require_regular_nonempty_file "$dir" "$rel" || return 1
  done

  check_crate_layout "$dir" || return 1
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
    'pub bottleneck: String,' \
    'pub stride_or_reuse: String,' \
    'pub why_step: String,' \
    'pub step: String,' \
    'Rust, Ptx, Asm, Rattle, Lean,' \
    'pub fn check_sealed_split() {}' \
    'pub fn build_sft_mixture() {}' \
    'pub fn render_jsonl() {}' \
    '*/' \
    'pub unsafe fn bypass() {}' > "${bad_spoof}/src/lib.rs"
  expect_fail "block-comment spoofed Rust source" run_check "$bad_spoof"

  # 4b. Char-literal ('"') and raw C-string (cr#"..."#) unsafe smuggling + benign standalone '"'
  local bad_char_smuggle="${TMPDIR_WORK}/bad-char-smuggle"
  cp -R -- "$good" "$bad_char_smuggle"
  printf '\nfn smuggle() { let _ = \x27"\x27; unsafe {} let _ = \x27"\x27; }\n' >> "${bad_char_smuggle}/src/lib.rs"
  expect_fail "char-literal wrapped unsafe" run_check "$bad_char_smuggle"

  local ok_char_lit="${TMPDIR_WORK}/ok-char-lit"
  cp -R -- "$good" "$ok_char_lit"
  printf '\n#[allow(dead_code)] fn benign_quote() -> char { \x27"\x27 }\n' >> "${ok_char_lit}/src/lib.rs"
  run_check "$ok_char_lit" >/dev/null || {
    printf 'verify-cot-selfplay-pipeline: self-test FAIL: standalone quote char literal rejected\n' >&2
    return 1
  }

  local bad_cstr_smuggle="${TMPDIR_WORK}/bad-cstr-smuggle"
  cp -R -- "$good" "$bad_cstr_smuggle"
  printf '\nfn cstr_smuggle() { let _ = cr#"\\"#; unsafe {} let _ = "\\""; }\n' >> "${bad_cstr_smuggle}/src/lib.rs"
  expect_fail "raw C-string wrapped unsafe" run_check "$bad_cstr_smuggle"

  # 4c. Unexpected crate-root entries (.cargo, tests/) and #[path]/include!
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

  # 4d. Token-gluing comment bypass, macro_rules! attribute spoofing, cfg_attr/multiline path, and aliased/multiline include
  local bad_glue="${TMPDIR_WORK}/bad-glue"
  cp -R -- "$good" "$bad_glue"
  printf '\npub/**/unsafe/**/fn pwn() {}\n' >> "${bad_glue}/src/lib.rs"
  expect_fail "comment token-gluing unsafe" run_check "$bad_glue"

  local bad_macro_spoof="${TMPDIR_WORK}/bad-macro-spoof"
  cp -R -- "$good" "$bad_macro_spoof"
  awk_safe_path "${bad_macro_spoof}/src/lib.rs" lib_in
  awk '!/#!\[forbid\(unsafe_code\)\]/ && !/#!\[deny\(missing_docs\)\]/' "$lib_in" > "${bad_macro_spoof}/src/lib.rs.body"
  printf '%s\n' \
    "macro_rules! drop_it { (\$(\$t:tt)*) => {}; }" \
    'drop_it!(' \
    '#!'"[forbid(unsafe_code)]" \
    '#!'"[deny(missing_docs)]" \
    ');' > "${bad_macro_spoof}/src/lib.rs"
  cat -- "${bad_macro_spoof}/src/lib.rs.body" >> "${bad_macro_spoof}/src/lib.rs"
  rm -f -- "${bad_macro_spoof}/src/lib.rs.body"
  expect_fail "macro_rules! spoofed crate-root attributes" run_check "$bad_macro_spoof"

  local bad_cfg_path="${TMPDIR_WORK}/bad-cfg-path"
  cp -R -- "$good" "$bad_cfg_path"
  printf '\n#[cfg_attr(all(), path = "../evil.rs")] mod evil;\n' >> "${bad_cfg_path}/src/lib.rs"
  expect_fail "cfg_attr path side-loading" run_check "$bad_cfg_path"

  local bad_inc_alias="${TMPDIR_WORK}/bad-inc-alias"
  cp -R -- "$good" "$bad_inc_alias"
  printf '\nuse core::include_str as inc;\n' >> "${bad_inc_alias}/src/lib.rs"
  expect_fail "aliased include_str side-loading" run_check "$bad_inc_alias"

  # 4e. Multi-byte UTF-8 char literal desync, non-ASCII ident before r", and consecutive # before #[path]
  local bad_utf8_char="${TMPDIR_WORK}/bad-utf8-char"
  cp -R -- "$good" "$bad_utf8_char"
  printf '\nfn pwn_utf8() { let _ = (\x27\303\251\x27,\x27"\x27); unsafe {} let _ = \x27"\x27; }\n' >> "${bad_utf8_char}/src/lib.rs"
  expect_fail "multi-byte UTF-8 char literal unsafe smuggling" run_check "$bad_utf8_char"

  local bad_utf8_ident="${TMPDIR_WORK}/bad-utf8-ident"
  cp -R -- "$good" "$bad_utf8_ident"
  printf '\nfn pwn_ident() { eat!(\316\261r"\\""); unsafe {} eat!(\316\261r"\\""); }\n' >> "${bad_utf8_ident}/src/lib.rs"
  expect_fail "non-ASCII identifier before r-quote unsafe smuggling" run_check "$bad_utf8_ident"

  local bad_double_hash="${TMPDIR_WORK}/bad-double-hash"
  cp -R -- "$good" "$bad_double_hash"
  printf '\nid!(# #[path = "../evil.rs"] mod evil;);\n' >> "${bad_double_hash}/src/lib.rs"
  expect_fail "consecutive hash before #[path] attribute" run_check "$bad_double_hash"

  # 4f. Lifetime/raw-ident prefix desync ('r"\"", r#r"\"") and macro_rules! attribute forwarding
  local bad_lt_desync="${TMPDIR_WORK}/bad-lt-desync"
  cp -R -- "$good" "$bad_lt_desync"
  printf '\nfn pwn_lt() { x(\x27r"\\""); unsafe {} x(\x27r"\\""); }\n' >> "${bad_lt_desync}/src/lib.rs"
  expect_fail "lifetime-r prefix unsafe smuggling" run_check "$bad_lt_desync"

  local bad_rawident_desync="${TMPDIR_WORK}/bad-rawident-desync"
  cp -R -- "$good" "$bad_rawident_desync"
  printf '\nfn pwn_raw() { x(r#r"\\""); unsafe {} x(r#r"\\""); }\n' >> "${bad_rawident_desync}/src/lib.rs"
  expect_fail "raw-ident r#r prefix unsafe smuggling" run_check "$bad_rawident_desync"

  local bad_macro_path="${TMPDIR_WORK}/bad-macro-path"
  cp -R -- "$good" "$bad_macro_path"
  printf '%s\n' "macro_rules! load { (\$a:ident) => { #[\$a = \"../evil.rs\"] mod evil; }; }" "load!(path);" >> "${bad_macro_path}/src/lib.rs"
  expect_fail "macro_rules! forwarded #[path] attribute" run_check "$bad_macro_path"

  # 4g. Unicode Pattern_White_Space (U+0085) desync and multiline / raw-ident external mod
  local bad_pws_raw="${TMPDIR_WORK}/bad-pws-raw"
  cp -R -- "$good" "$bad_pws_raw"
  printf '#![doc = \302\205r#""]\npub unsafe fn pwn() {}\n' > "${bad_pws_raw}/src/lib.rs"
  expect_fail "Unicode Pattern_White_Space before raw string" run_check "$bad_pws_raw"

  local bad_pws_attr="${TMPDIR_WORK}/bad-pws-attr"
  cp -R -- "$good" "$bad_pws_attr"
  printf '\n#\302\205[path = "../evil.rs"]\nmod\nevil;\n' >> "${bad_pws_attr}/src/lib.rs"
  expect_fail "Unicode Pattern_White_Space inside attribute" run_check "$bad_pws_attr"

  local bad_mod_multiline="${TMPDIR_WORK}/bad-mod-multiline"
  cp -R -- "$good" "$bad_mod_multiline"
  printf '\nmod\nevil;\n' >> "${bad_mod_multiline}/src/lib.rs"
  expect_fail "multiline external mod declaration" run_check "$bad_mod_multiline"

  local bad_mod_raw="${TMPDIR_WORK}/bad-mod-raw"
  cp -R -- "$good" "$bad_mod_raw"
  printf '\nmod r#evil;\n' >> "${bad_mod_raw}/src/lib.rs"
  expect_fail "raw-ident external mod declaration" run_check "$bad_mod_raw"

  # 4h. Non-ASCII U+0085 after lifetime / raw-ident / raw-lifetime before raw string
  local bad_lt_pws="${TMPDIR_WORK}/bad-lt-pws"
  cp -R -- "$good" "$bad_lt_pws"
  printf '\nfn pwn() { let _ = stringify!(\x27a\302\205r"\\"); unsafe {} // "\n}\n' >> "${bad_lt_pws}/src/lib.rs"
  expect_fail "lifetime + U+0085 + raw string desync" run_check "$bad_lt_pws"

  local bad_ri_pws="${TMPDIR_WORK}/bad-ri-pws"
  cp -R -- "$good" "$bad_ri_pws"
  printf '\nfn pwn() { let _ = stringify!(r#a\302\205r"\\"); unsafe {} // "\n}\n' >> "${bad_ri_pws}/src/lib.rs"
  expect_fail "raw-ident + U+0085 + raw string desync" run_check "$bad_ri_pws"

  local bad_rl_pws="${TMPDIR_WORK}/bad-rl-pws"
  cp -R -- "$good" "$bad_rl_pws"
  printf '\nfn pwn() { let _ = stringify!(\x27r#a\302\205r"\\"); unsafe {} // "\n}\n' >> "${bad_rl_pws}/src/lib.rs"
  expect_fail "raw-lifetime + U+0085 + raw string desync" run_check "$bad_rl_pws"

  # 4i. Literal-suffix lexer desync (""r#"", 'a'r#"", r#""#r#"", ""br#"", ""cr#"", cfg_attr spoof)
  local bad_sfx_str="${TMPDIR_WORK}/bad-sfx-str"
  cp -R -- "$good" "$bad_sfx_str"
  printf '\nconst _: &str = stringify!(""r#"\\"");\npub unsafe fn pwn() {}\n// "#\n' >> "${bad_sfx_str}/src/lib.rs"
  expect_fail "string literal suffix raw-string desync" run_check "$bad_sfx_str"

  local bad_sfx_chr="${TMPDIR_WORK}/bad-sfx-chr"
  cp -R -- "$good" "$bad_sfx_chr"
  printf '\nconst _: &str = stringify!(\x27a\x27r#"\\"");\npub unsafe fn pwn() {}\n// "#\n' >> "${bad_sfx_chr}/src/lib.rs"
  expect_fail "char literal suffix raw-string desync" run_check "$bad_sfx_chr"

  local bad_sfx_raw="${TMPDIR_WORK}/bad-sfx-raw"
  cp -R -- "$good" "$bad_sfx_raw"
  printf '\nconst _: &str = stringify!(r#""#r#"\\"");\npub unsafe fn pwn() {}\n// "#\n' >> "${bad_sfx_raw}/src/lib.rs"
  expect_fail "raw-string literal suffix desync" run_check "$bad_sfx_raw"

  local bad_sfx_br="${TMPDIR_WORK}/bad-sfx-br"
  cp -R -- "$good" "$bad_sfx_br"
  printf '\nconst _: &str = stringify!(""br#"\\"");\npub unsafe fn pwn() {}\n// "#\n' >> "${bad_sfx_br}/src/lib.rs"
  expect_fail "string literal suffix br-string desync" run_check "$bad_sfx_br"

  local bad_sfx_cr="${TMPDIR_WORK}/bad-sfx-cr"
  cp -R -- "$good" "$bad_sfx_cr"
  printf '\nconst _: &str = stringify!(""cr#"\\"");\npub unsafe fn pwn() {}\n// "#\n' >> "${bad_sfx_cr}/src/lib.rs"
  expect_fail "string literal suffix cr-string desync" run_check "$bad_sfx_cr"

  local bad_sfx_cfg="${TMPDIR_WORK}/bad-sfx-cfg"
  cp -R -- "$good" "$bad_sfx_cfg"
  printf '%s\n' \
    '#![cfg_attr(any(), foo(""r"\\""))] /* " ))]' \
    '#!'"[forbid(unsafe_code)]" \
    '#!'"[deny(missing_docs)]" \
    'pub bottleneck: String,' \
    'pub stride_or_reuse: String,' \
    'pub why_step: String,' \
    'pub step: String,' \
    'Rust, Ptx, Asm, Rattle, Lean,' \
    'pub fn check_sealed_split() {}' \
    'pub fn build_sft_mixture() {}' \
    'pub fn render_jsonl() {}' \
    '// */' \
    'pub unsafe fn pwn() {}' > "${bad_sfx_cfg}/src/lib.rs"
  expect_fail "cfg_attr literal-suffix crate-root spoof" run_check "$bad_sfx_cfg"

  # 5. Empty directory (anti-vacuity)
  local empty_dir="${TMPDIR_WORK}/empty-dir"
  mkdir -p -- "$empty_dir"
  expect_fail "empty directory anti-vacuity" run_check "$empty_dir"

  # 6. Symlink directory rejection (bare, trailing /, trailing /., .., and symlinked parent)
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

  # 7. Dash-prefixed TMPDIR (exercising make_work_dir) and dash-prefixed target directory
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

  printf 'verify-cot-selfplay-pipeline: self-test PASS (47/47 cases)\n'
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
