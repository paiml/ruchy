#!/usr/bin/env bash
# Zero-Python structural verifier for bench/aprender-hot-kernels.
# Validates standalone zero-dep isolation, #![forbid(unsafe_code)],
# #![deny(missing_docs)], all 7 prioritized aprender hot-kernel targets,
# short-slice dispatch, safe-fallback FMA helper, and anti-vacuity.

set -euo pipefail
export LC_ALL=C

TMPDIR_WORK=""
trap 'if [ -n "${TMPDIR_WORK:-}" ]; then chmod -R u+rwx -- "${TMPDIR_WORK:?}" 2>/dev/null || true; rm -rf -- "${TMPDIR_WORK:?}"; fi' EXIT

REQUIRED_KERNELS="dot argmax cosine axpy softmax rmsnorm q4k_dot"
DEFAULT_TARGET_DIR="bench/aprender-hot-kernels"

die() {
  printf 'ERROR: %s\n' "$1" >&2
  exit 1
}

# Pure-bash whole-string regex rejecting embedded newlines/CRs.
validate_no_newlines() {
  local val="$1"
  local label="$2"
  if [[ "$val" =~ ^[^$'\n'$'\r']*$ ]]; then
    return 0
  fi
  die "${label} contains forbidden newline character"
}

# Strip trailing slashes (preserving /) and prefix relative paths with ./ so
# dash-prefixed or awk-assignment-like paths are never misinterpreted.
safe_path() {
  local p="$1"
  validate_no_newlines "$p" "path"
  if [ -z "$p" ]; then
    die "empty path"
  fi
  while [ "${p%/}" != "$p" ] && [ "$p" != "/" ]; do
    p="${p%/}"
  done
  case "$p" in
    /*) printf '%s' "$p" ;;
    *)  printf './%s' "${p#./}" ;;
  esac
}

make_workdir() {
  local base="${TMPDIR:-/tmp}"
  validate_no_newlines "$base" "TMPDIR"
  if [ -z "$base" ]; then
    base="/tmp"
  fi
  local safe_base
  safe_base="$(safe_path "$base")"
  if [ ! -d "$safe_base" ]; then
    die "TMPDIR does not exist: ${base}"
  fi
  mktemp -d "${safe_base}/verify-aprender-hot-kernels.XXXXXX"
}

# Strict allowlist validator for Cargo.toml:
# - Rejects multiline TOML strings (""" or ''').
# - Only [workspace], [package], [dependencies], [dev-dependencies], [build-dependencies]
#   are permitted (after normalizing inner header whitespace).
# - Zero keys allowed at top-level, under [workspace], or under any dependency table.
# - Under [package], only flat metadata keys are allowed (no inline tables or dotted keys).
check_cargo_toml() {
  local file="$1"
  awk '
    function fail(msg) {
      print "ERROR: " msg > "/dev/stderr"
      aborted = 1
      exit 1
    }
    function strip_comment(s,    out, in_dq, in_sq, esc, i, ch) {
      out = ""
      in_dq = 0
      in_sq = 0
      esc = 0
      for (i = 1; i <= length(s); i++) {
        ch = substr(s, i, 1)
        if (in_dq) {
          out = out ch
          if (esc) { esc = 0 }
          else if (ch == "\\") { esc = 1 }
          else if (ch == "\"") { in_dq = 0 }
        } else if (in_sq) {
          out = out ch
          if (ch == "\047") { in_sq = 0 }
        } else {
          if (ch == "#") break
          if (ch == "\"") { in_dq = 1 }
          else if (ch == "\047") { in_sq = 1 }
          out = out ch
        }
      }
      return out
    }
    BEGIN {
      aborted = 0
      section = ""
      has_workspace = 0
      has_edition = 0
      has_pkg_name = 0
    }
    {
      if (index($0, "\"\"\"") > 0 || index($0, "\047\047\047") > 0) {
        fail("multiline TOML strings are not allowed in Cargo.toml (line " NR ")")
      }
      line = strip_comment($0)
      gsub(/^[ \t]+|[ \t]+$/, "", line)
      if (line == "") next

      if (line ~ /^\[/) {
        norm = line
        gsub(/[ \t]+/, "", norm)
        if (norm == "[workspace]") {
          section = "workspace"
          has_workspace = 1
        } else if (norm == "[package]") {
          section = "package"
        } else if (norm == "[dependencies]" ||
                   norm == "[dev-dependencies]" ||
                   norm == "[build-dependencies]") {
          section = "empty_dep"
        } else {
          fail("disallowed Cargo.toml section header: " line)
        }
        next
      }

      if (section == "" || section == "workspace" || section == "empty_dep") {
        fail("forbidden entry in Cargo.toml section [" section "]: " line)
      }

      if (section == "package") {
        if (index(line, "{") > 0) {
          fail("inline table not allowed in Cargo.toml [package]: " line)
        }
        if (line !~ /^(name|version|edition|publish|description|license|repository|rust-version)[ \t]*=/) {
          fail("disallowed key in Cargo.toml [package]: " line)
        }
        if (line ~ /^edition[ \t]*=[ \t]*"2021"$/) {
          has_edition = 1
        }
        if (line ~ /^name[ \t]*=[ \t]*"aprender-hot-kernels"$/) {
          has_pkg_name = 1
        }
      }
    }
    END {
      if (aborted) exit 1
      if (!has_workspace) fail("Cargo.toml missing standalone [workspace] section")
      if (!has_edition) fail("Cargo.toml missing edition = \"2021\"")
      if (!has_pkg_name) fail("Cargo.toml missing name = \"aprender-hot-kernels\"")
    }
  ' "$file"
}

# Strict allowlist validator for Cargo.lock:
# - Rejects multiline TOML strings.
# - Requires top-level `version = <digits>` and exactly one `[[package]]` entry
#   for `aprender-hot-kernels` with no `dependencies`, `source`, or `checksum`.
check_cargo_lock() {
  local file="$1"
  awk '
    function fail(msg) {
      print "ERROR: " msg > "/dev/stderr"
      aborted = 1
      exit 1
    }
    BEGIN {
      aborted = 0
      pkg_count = 0
      section = "top"
      saw_version = 0
      saw_root = 0
    }
    {
      if (index($0, "\"\"\"") > 0 || index($0, "\047\047\047") > 0) {
        fail("multiline TOML strings are not allowed in Cargo.lock (line " NR ")")
      }
      line = $0
      sub(/#.*/, "", line)
      gsub(/^[ \t]+|[ \t]+$/, "", line)
      if (line == "") next

      if (line ~ /^\[/) {
        norm = line
        gsub(/[ \t]+/, "", norm)
        if (norm == "[[package]]") {
          pkg_count++
          if (pkg_count > 1) {
            fail("Cargo.lock contains more than one [[package]] entry")
          }
          section = "pkg"
        } else {
          fail("disallowed section in Cargo.lock: " line)
        }
        next
      }

      if (section == "top") {
        if (line ~ /^version[ \t]*=[ \t]*[0-9]+$/) {
          saw_version = 1
        } else {
          fail("disallowed top-level entry in Cargo.lock: " line)
        }
        next
      }

      if (section == "pkg") {
        if (line ~ /^name[ \t]*=[ \t]*"aprender-hot-kernels"$/) {
          saw_root = 1
        } else if (line ~ /^version[ \t]*=[ \t]*"[^"]+"$/) {
          # allowed package version
        } else {
          fail("disallowed entry in Cargo.lock [[package]]: " line)
        }
      }
    }
    END {
      if (aborted) exit 1
      if (!saw_version) {
        fail("Cargo.lock missing top-level version = <digits>")
      }
      if (pkg_count != 1 || !saw_root) {
        fail("Cargo.lock must contain exactly one package (aprender-hot-kernels), found " pkg_count)
      }
    }
  ' "$file"
}

# Shared character-level Rust lexer in awk:
# Tracks nested /* ... */ block comments, // line comments, normal "..." strings
# (resetting str_esc across line continuations), raw strings (r#*"..."#*,
# br#*"..."#*, cr#*"..."#*), ASCII and multi-byte UTF-8 char/byte literals,
# and {}, [], () delimiter depths with strict underflow rejection.
# Mode is passed via ENVIRON["LEX_MODE"]: "attrs", "kernels", or "candidate".
check_rust_structure() {
  local file="$1"
  local label="$2"
  local mode="$3"
  LABEL="$label" LEX_MODE="$mode" EXPECTED_KERNELS="$REQUIRED_KERNELS" awk '
    function fail(msg) {
      print "ERROR: " msg > "/dev/stderr"
      aborted = 1
      exit 1
    }
    function is_raw_start(s, i,    prev, prev2) {
      prev = (i > 1) ? substr(s, i - 1, 1) : ""
      if (prev !~ /[A-Za-z0-9_]/) return 1
      if (prev == "b" || prev == "c") {
        prev2 = (i > 2) ? substr(s, i - 2, 1) : ""
        if (prev2 !~ /[A-Za-z0-9_]/) return 1
      }
      return 0
    }
    # Recognizes Rust char/byte literals: escaped (\...), 1-byte ASCII, or 2-4 byte UTF-8.
    function char_lit_end(s, i, len,    j, k, mid) {
      if (i >= len) return 0
      if (substr(s, i + 1, 1) == "\\") {
        j = i + 2
        if (j <= len) j++
        while (j <= len && substr(s, j, 1) != "\047") {
          j++
        }
        if (j <= len && substr(s, j, 1) == "\047") return j + 1
        return 0
      }
      if (i + 2 <= len && substr(s, i + 1, 1) != "\047" && substr(s, i + 2, 1) == "\047") {
        return i + 3
      }
      # Multi-byte UTF-8 scalar char literal (2..4 bytes, all bytes >= 0x80).
      for (k = 3; k <= 5; k++) {
        if (i + k <= len && substr(s, i + k, 1) == "\047") {
          mid = substr(s, i + 1, k - 1)
          if (mid !~ /[\001-\177]/) {
            return i + k + 1
          }
          break
        }
      }
      return 0
    }
    BEGIN {
      aborted = 0
      lbl = ENVIRON["LABEL"]
      mode = ENVIRON["LEX_MODE"]
      block_depth = 0
      in_str = 0
      str_esc = 0
      in_raw = 0
      raw_hashes = 0
      brace_depth = 0
      bracket_depth = 0
      paren_depth = 0
      saw_item = 0
      has_forbid_unsafe = 0
      has_deny_docs = 0
      has_short_thresh = 0
      has_fma_safe = 0

      if (mode == "kernels") {
        n = split(ENVIRON["EXPECTED_KERNELS"], klist, /[ \t]+/)
        if (n == 0) fail("empty EXPECTED_KERNELS")
        for (i = 1; i <= n; i++) {
          if (klist[i] != "") expected[klist[i]] = 1
        }
      }
    }
    {
      # A trailing backslash at EOL in Rust is a string line continuation, not an
      # escape of column 1 on the next line.
      str_esc = 0
      s = $0
      len = length(s)
      line_depth0 = ""
      started_at_zero = (block_depth == 0 && !in_str && !in_raw && brace_depth == 0 && bracket_depth == 0 && paren_depth == 0)
      i = 1
      while (i <= len) {
        ch = substr(s, i, 1)
        ch2 = (i < len) ? substr(s, i, 2) : ""

        if (block_depth > 0) {
          if (ch2 == "/*") {
            block_depth++
            i += 2
          } else if (ch2 == "*/") {
            block_depth--
            i += 2
          } else {
            i++
          }
          continue
        }

        if (in_str) {
          if (str_esc) {
            str_esc = 0
          } else if (ch == "\\") {
            str_esc = 1
          } else if (ch == "\"") {
            in_str = 0
          }
          i++
          continue
        }

        if (in_raw) {
          if (ch == "\"") {
            matched = 1
            for (h = 1; h <= raw_hashes; h++) {
              if (i + h > len || substr(s, i + h, 1) != "#") {
                matched = 0
                break
              }
            }
            if (matched) {
              in_raw = 0
              i += 1 + raw_hashes
              continue
            }
          }
          i++
          continue
        }

        # Outside comments and strings.
        if (ch2 == "//") {
          break
        }
        if (ch2 == "/*") {
          block_depth = 1
          i += 2
          continue
        }
        if (ch == "\047") {
          cend = char_lit_end(s, i, len)
          if (cend > 0) {
            if (brace_depth == 0 && bracket_depth == 0 && paren_depth == 0) {
              line_depth0 = line_depth0 "\047\047"
            }
            i = cend
            continue
          }
        }
        if (ch == "\"") {
          in_str = 1
          str_esc = 0
          if (brace_depth == 0 && bracket_depth == 0 && paren_depth == 0) {
            line_depth0 = line_depth0 "\"\""
          }
          i++
          continue
        }
        # Raw string literal: r"...", r#+"..."#+, br#+"..."#+, cr#+"..."#+
        if (ch == "r" && is_raw_start(s, i)) {
          j = i + 1
          hc = 0
          while (j <= len && substr(s, j, 1) == "#") {
            hc++
            j++
          }
          if (j <= len && substr(s, j, 1) == "\"") {
            in_raw = 1
            raw_hashes = hc
            if (brace_depth == 0 && bracket_depth == 0 && paren_depth == 0) {
              line_depth0 = line_depth0 "\"\""
            }
            i = j + 1
            continue
          }
        }

        if (ch == "{") {
          if (brace_depth == 0 && bracket_depth == 0 && paren_depth == 0) {
            line_depth0 = line_depth0 "{"
          }
          brace_depth++
          i++
          continue
        }
        if (ch == "}") {
          if (brace_depth == 0) fail("unmatched closing brace in " lbl " line " NR)
          brace_depth--
          i++
          continue
        }
        if (ch == "[") {
          if (brace_depth == 0 && paren_depth == 0) line_depth0 = line_depth0 "["
          bracket_depth++
          i++
          continue
        }
        if (ch == "]") {
          if (bracket_depth == 0) fail("unmatched closing bracket in " lbl " line " NR)
          bracket_depth--
          if (brace_depth == 0 && paren_depth == 0) line_depth0 = line_depth0 "]"
          i++
          continue
        }
        if (ch == "(") {
          if (brace_depth == 0 && paren_depth == 0) line_depth0 = line_depth0 "("
          paren_depth++
          i++
          continue
        }
        if (ch == ")") {
          if (paren_depth == 0) fail("unmatched closing paren in " lbl " line " NR)
          paren_depth--
          if (brace_depth == 0 && paren_depth == 0) line_depth0 = line_depth0 ")"
          i++
          continue
        }

        if (brace_depth == 0 && (paren_depth == 0 || bracket_depth > 0)) {
          line_depth0 = line_depth0 ch
        }
        i++
      }

      gsub(/^[ \t]+|[ \t]+$/, "", line_depth0)
      if (line_depth0 == "") next

      if (mode == "attrs") {
        if (started_at_zero && !saw_item) {
          if (line_depth0 == "#![forbid(unsafe_code)]") {
            has_forbid_unsafe = 1
          } else if (line_depth0 == "#![deny(missing_docs)]") {
            has_deny_docs = 1
          } else {
            saw_item = 1
          }
        }
      } else if (mode == "kernels") {
        if (started_at_zero && line_depth0 ~ /^pub[ \t]+fn[ \t]+[A-Za-z_][A-Za-z0-9_]*[ \t]*[(<]/) {
          kname = line_depth0
          sub(/^pub[ \t]+fn[ \t]+/, "", kname)
          sub(/[^A-Za-z0-9_].*/, "", kname)
          found[kname] = 1
        }
      } else if (mode == "candidate") {
        if (started_at_zero && line_depth0 ~ /^pub[ \t]+const[ \t]+SHORT_SLICE_THRESHOLD[ \t]*:[ \t]*usize[ \t]*=[ \t]*31;$/) {
          has_short_thresh = 1
        }
        if (started_at_zero && line_depth0 ~ /^pub[ \t]+fn[ \t]+fma_safe[ \t]*\(/) {
          has_fma_safe = 1
        }
      }
    }
    END {
      if (aborted) exit 1
      if (block_depth != 0 || in_str != 0 || in_raw != 0 || brace_depth != 0 || bracket_depth != 0 || paren_depth != 0) {
        fail("unbalanced comments, strings, or delimiters in " lbl)
      }
      if (mode == "attrs") {
        if (!has_forbid_unsafe) fail(lbl " missing crate-level #![forbid(unsafe_code)] before first item")
        if (!has_deny_docs) fail(lbl " missing crate-level #![deny(missing_docs)] before first item")
      } else if (mode == "kernels") {
        for (k in expected) {
          if (!(k in found)) {
            fail("missing required top-level kernel pub fn " k " in " lbl)
          }
        }
      } else if (mode == "candidate") {
        if (!has_short_thresh) fail("candidate.rs missing top-level SHORT_SLICE_THRESHOLD = 31")
        if (!has_fma_safe) fail("candidate.rs missing top-level pub fn fma_safe")
      }
    }
  ' "$file"
}

# Reject:
# 1. Any standalone `unsafe` identifier anywhere outside `#![forbid(unsafe_code)]`.
# 2. Any standalone `include` identifier (blocks `include!`, multiline `include\n!`,
#    and `use core::include as inc;`).
# 3. Any `path =` token pair (including inside `#[cfg_attr(all(), path = ...)]`).
# 4. Unbalanced comments or string literals at EOF.
check_rust_safety() {
  local file="$1"
  local label="$2"
  LABEL="$label" awk '
    function fail(msg) {
      print "ERROR: " msg > "/dev/stderr"
      aborted = 1
      exit 1
    }
    function is_raw_start(s, i,    prev, prev2) {
      prev = (i > 1) ? substr(s, i - 1, 1) : ""
      if (prev !~ /[A-Za-z0-9_]/) return 1
      if (prev == "b" || prev == "c") {
        prev2 = (i > 2) ? substr(s, i - 2, 1) : ""
        if (prev2 !~ /[A-Za-z0-9_]/) return 1
      }
      return 0
    }
    function char_lit_end(s, i, len,    j, k, mid) {
      if (i >= len) return 0
      if (substr(s, i + 1, 1) == "\\") {
        j = i + 2
        if (j <= len) j++
        while (j <= len && substr(s, j, 1) != "\047") j++
        if (j <= len && substr(s, j, 1) == "\047") return j + 1
        return 0
      }
      if (i + 2 <= len && substr(s, i + 1, 1) != "\047" && substr(s, i + 2, 1) == "\047") {
        return i + 3
      }
      for (k = 3; k <= 5; k++) {
        if (i + k <= len && substr(s, i + k, 1) == "\047") {
          mid = substr(s, i + 1, k - 1)
          if (mid !~ /[\001-\177]/) return i + k + 1
          break
        }
      }
      return 0
    }
    function emit_tok(tok, line_no) {
      if (tok == "include") {
        fail("forbidden include identifier in " lbl " near line " line_no)
      }
      if (prev_tok == "path" && tok == "=") {
        fail("forbidden path = attribute/directive in " lbl " near line " line_no)
      }
      prev_tok = tok
    }
    BEGIN {
      aborted = 0
      lbl = ENVIRON["LABEL"]
      block_depth = 0
      in_str = 0
      str_esc = 0
      in_raw = 0
      raw_hashes = 0
      prev_tok = ""
    }
    {
      str_esc = 0
      raw = $0
      if (raw !~ /^[ \t]*#!\[forbid\(unsafe_code\)\][ \t]*$/) {
        if (raw ~ /(^|[^A-Za-z0-9_])unsafe([^A-Za-z0-9_]|$)/) {
          fail("forbidden unsafe token found in " lbl " line " NR)
        }
      }

      s = raw
      len = length(s)
      i = 1
      while (i <= len) {
        ch = substr(s, i, 1)
        ch2 = (i < len) ? substr(s, i, 2) : ""

        if (block_depth > 0) {
          if (ch2 == "/*") { block_depth++; i += 2 }
          else if (ch2 == "*/") { block_depth--; i += 2 }
          else { i++ }
          continue
        }
        if (in_str) {
          if (str_esc) { str_esc = 0 }
          else if (ch == "\\") { str_esc = 1 }
          else if (ch == "\"") { in_str = 0 }
          i++
          continue
        }
        if (in_raw) {
          if (ch == "\"") {
            matched = 1
            for (h = 1; h <= raw_hashes; h++) {
              if (i + h > len || substr(s, i + h, 1) != "#") { matched = 0; break }
            }
            if (matched) { in_raw = 0; i += 1 + raw_hashes; continue }
          }
          i++
          continue
        }

        if (ch2 == "//") break
        if (ch2 == "/*") { block_depth = 1; i += 2; continue }
        if (ch == "\047") {
          cend = char_lit_end(s, i, len)
          if (cend > 0) { emit_tok("CHAR", NR); i = cend; continue }
        }
        if (ch == "\"") { in_str = 1; str_esc = 0; emit_tok("STR", NR); i++; continue }
        if (ch == "r" && is_raw_start(s, i)) {
          j = i + 1
          hc = 0
          while (j <= len && substr(s, j, 1) == "#") { hc++; j++ }
          if (j <= len && substr(s, j, 1) == "\"") {
            in_raw = 1; raw_hashes = hc; emit_tok("STR", NR); i = j + 1; continue
          }
        }
        if (ch ~ /[ \t]/) { i++; continue }
        if (ch ~ /[A-Za-z_]/) {
          j = i + 1
          while (j <= len && substr(s, j, 1) ~ /[A-Za-z0-9_]/) j++
          emit_tok(substr(s, i, j - i), NR)
          i = j
          continue
        }
        emit_tok(ch, NR)
        i++
      }
    }
    END {
      if (aborted) exit 1
      if (block_depth != 0 || in_str != 0 || in_raw != 0) {
        fail("unbalanced comments or strings in " lbl)
      }
    }
  ' "$file"
}

check_readme() {
  local file="$1"
  EXPECTED_KERNELS="$REQUIRED_KERNELS" awk '
    function fail(msg) {
      print "ERROR: " msg > "/dev/stderr"
      aborted = 1
      exit 1
    }
    BEGIN {
      aborted = 0
      n = split(ENVIRON["EXPECTED_KERNELS"], klist, /[ \t]+/)
      for (i = 1; i <= n; i++) {
        if (klist[i] != "") expected[klist[i]] = 1
      }
    }
    {
      for (k in expected) {
        if ($0 ~ ("(^|[^A-Za-z0-9_])" k "([^A-Za-z0-9_]|$)")) {
          found[k] = 1
        }
      }
    }
    END {
      if (aborted) exit 1
      for (k in expected) {
        if (!(k in found)) {
          fail("README.md missing mention of kernel: " k)
        }
      }
    }
  ' "$file"
}

run_check() {
  local raw_dir="$1"
  local dir
  dir="$(safe_path "$raw_dir")"

  if [ -L "$dir" ]; then
    die "target directory must not be a symlink: ${raw_dir}"
  fi
  if [ ! -d "$dir" ]; then
    die "target directory does not exist: ${raw_dir}"
  fi

  # NUL-delimited tree walk with explicit find exit-status check:
  # - Rejects embedded newlines/CRs in any entry path.
  # - Rejects symlinks and special files.
  # - Enforces strict crate layout (no build.rs, tests/, examples/, benches/,
  #   src/bin/, or non-.rs source files that could bypass crate-root checks).
  local entries=()
  local entry=""
  local find_pid=0
  while IFS= read -r -d '' entry; do
    entries+=("$entry")
  done < <(find "$dir" -print0)
  find_pid=$!
  if ! wait "$find_pid"; then
    die "find failed while scanning ${raw_dir}"
  fi

  local rs_files=()
  local rel=""
  for entry in "${entries[@]}"; do
    validate_no_newlines "$entry" "crate entry path"
    if [ -L "$entry" ]; then
      die "symlinks are forbidden inside ${raw_dir}: ${entry}"
    fi
    if [ "$entry" = "$dir" ]; then
      continue
    fi
    rel="${entry#"${dir}/"}"
    if [ -d "$entry" ]; then
      if [ "$rel" != "src" ]; then
        die "unexpected directory in standalone crate ${raw_dir}: ${rel}"
      fi
      continue
    fi
    if [ ! -f "$entry" ]; then
      die "non-regular file forbidden in ${raw_dir}: ${rel}"
    fi
    case "$rel" in
      Cargo.toml|Cargo.lock|README.md)
        ;;
      src/*.rs)
        rs_files+=("$entry")
        ;;
      *)
        die "unexpected file in standalone crate ${raw_dir}: ${rel}"
        ;;
    esac
  done

  local req_file
  for req_file in Cargo.toml Cargo.lock README.md src/lib.rs src/main.rs src/reference.rs src/candidate.rs; do
    if [ ! -f "${dir}/${req_file}" ]; then
      die "missing required file: ${dir}/${req_file}"
    fi
  done

  # Anti-vacuity + safety check on every Rust source file in src/.
  local rs_count="${#rs_files[@]}"
  if [ "$rs_count" -lt 4 ]; then
    die "anti-vacuity failure: expected at least 4 .rs files in ${dir}/src, found ${rs_count}"
  fi

  local rs_file
  for rs_file in "${rs_files[@]}"; do
    local safe_rs
    safe_rs="$(safe_path "$rs_file")"
    check_rust_safety "$safe_rs" "$rs_file" || return 1
  done

  check_cargo_toml "${dir}/Cargo.toml" || return 1
  check_cargo_lock "${dir}/Cargo.lock" || return 1
  check_rust_structure "${dir}/src/lib.rs" "src/lib.rs" "attrs" || return 1
  check_rust_structure "${dir}/src/main.rs" "src/main.rs" "attrs" || return 1
  check_rust_structure "${dir}/src/reference.rs" "src/reference.rs" "kernels" || return 1
  check_rust_structure "${dir}/src/candidate.rs" "src/candidate.rs" "kernels" || return 1
  check_rust_structure "${dir}/src/candidate.rs" "src/candidate.rs" "candidate" || return 1
  check_readme "${dir}/README.md" || return 1

  printf 'PASS: %s verified (%d Rust sources, 7 kernels, zero deps, forbid(unsafe_code))\n' \
    "$raw_dir" "$rs_count"
}

make_valid_fixture() {
  local dest="$1"
  mkdir -p -- "${dest}/src"
  cat > "${dest}/Cargo.toml" <<'EOF'
[workspace]

[package]
name = "aprender-hot-kernels"
version = "0.1.0"
edition = "2021"

[dependencies]

[dev-dependencies]

[build-dependencies]
EOF

  cat > "${dest}/Cargo.lock" <<'EOF'
version = 4

[[package]]
name = "aprender-hot-kernels"
version = "0.1.0"
EOF

  cat > "${dest}/README.md" <<'EOF'
# Fixture
dot argmax cosine axpy softmax rmsnorm q4k_dot
EOF

  cat > "${dest}/src/lib.rs" <<'EOF'
#![forbid(unsafe_code)]
#![deny(missing_docs)]
EOF

  cat > "${dest}/src/main.rs" <<'EOF'
#![forbid(unsafe_code)]
#![deny(missing_docs)]
EOF

  cat > "${dest}/src/reference.rs" <<'EOF'
pub fn dot() {}
pub fn argmax() {}
pub fn cosine() {}
pub fn axpy() {}
pub fn softmax() {}
pub fn rmsnorm() {}
pub fn q4k_dot() {}
EOF

  cat > "${dest}/src/candidate.rs" <<'EOF'
pub const SHORT_SLICE_THRESHOLD: usize = 31;
pub fn fma_safe(a: f32, b: f32, c: f32) -> f32 { a * b + c }
pub fn dot() {}
pub fn argmax() {}
pub fn cosine() {}
pub fn axpy() {}
pub fn softmax() {}
pub fn rmsnorm() {}
pub fn q4k_dot() {}
EOF
}

expect_fail() {
  local desc="$1"
  shift
  if bash "$SCRIPT_PATH" "$@" >/dev/null 2>&1; then
    die "self-test FAILED: expected failure for '${desc}', but command succeeded"
  fi
}

run_self_test() {
  TMPDIR_WORK="$(make_workdir)"
  local assertions=0

  # 1. Valid baseline fixture must pass.
  local base_ok="${TMPDIR_WORK}/valid"
  make_valid_fixture "$base_ok"
  bash "$SCRIPT_PATH" --check "$base_ok" >/dev/null
  assertions=$((assertions + 1))

  # 2. Missing kernel (remove q4k_dot from candidate.rs).
  local bad_kernel="${TMPDIR_WORK}/bad-missing-kernel"
  cp -R -- "$base_ok" "$bad_kernel"
  awk '!/pub fn q4k_dot/' "${base_ok}/src/candidate.rs" > "${bad_kernel}/src/candidate.rs"
  expect_fail "missing kernel q4k_dot" --check "$bad_kernel"
  assertions=$((assertions + 1))

  # 3. Cargo.toml bypasses: direct dep, subtable dep, inline table, multiline """.
  local bad_dep="${TMPDIR_WORK}/bad-dep-toml"
  cp -R -- "$base_ok" "$bad_dep"
  printf 'serde = "1.0"\n' >> "${bad_dep}/Cargo.toml"
  expect_fail "forbidden dependency in Cargo.toml" --check "$bad_dep"
  assertions=$((assertions + 1))

  local bad_inline="${TMPDIR_WORK}/bad-inline-toml"
  cp -R -- "$base_ok" "$bad_inline"
  printf '\n[ dependencies.serde ]\nversion = "1.0"\n' >> "${bad_inline}/Cargo.toml"
  expect_fail "subtable dependency bypass in Cargo.toml" --check "$bad_inline"
  assertions=$((assertions + 1))

  local bad_dotted="${TMPDIR_WORK}/bad-dotted-toml"
  cp -R -- "$base_ok" "$bad_dotted"
  awk '{ print } /^\[package\]/ { print "dependencies = { serde = \"1.0\" }" }' \
    "${base_ok}/Cargo.toml" > "${bad_dotted}/Cargo.toml"
  expect_fail "inline table dependency in [package]" --check "$bad_dotted"
  assertions=$((assertions + 1))

  local bad_ml="${TMPDIR_WORK}/bad-multiline-toml"
  cp -R -- "$base_ok" "$bad_ml"
  cat > "${bad_ml}/Cargo.toml" <<'EOF'
[package]
name = "aprender-hot-kernels"
version = "0.1.0"
edition = "2021"
description = """
[workspace]
"""
EOF
  expect_fail "multiline TOML string spoofing [workspace]" --check "$bad_ml"
  assertions=$((assertions + 1))

  # 4. Cargo.lock bypasses: whitespace [[ package ]], dependencies field, missing version.
  local bad_lock_ws="${TMPDIR_WORK}/bad-lock-ws"
  cp -R -- "$base_ok" "$bad_lock_ws"
  printf '\n[[ package ]]\nname = "serde"\nversion = "1.0.0"\n' >> "${bad_lock_ws}/Cargo.lock"
  expect_fail "whitespace [[ package ]] in Cargo.lock" --check "$bad_lock_ws"
  assertions=$((assertions + 1))

  local bad_lock_deps="${TMPDIR_WORK}/bad-lock-deps"
  cp -R -- "$base_ok" "$bad_lock_deps"
  printf 'dependencies = ["serde"]\n' >> "${bad_lock_deps}/Cargo.lock"
  expect_fail "dependencies field in Cargo.lock" --check "$bad_lock_deps"
  assertions=$((assertions + 1))

  local bad_lock_ver="${TMPDIR_WORK}/bad-lock-ver"
  cp -R -- "$base_ok" "$bad_lock_ver"
  cat > "${bad_lock_ver}/Cargo.lock" <<'EOF'
[[package]]
name = "aprender-hot-kernels"
version = "0.1.0"
EOF
  expect_fail "Cargo.lock missing top-level version" --check "$bad_lock_ver"
  assertions=$((assertions + 1))

  # 5. Crate attribute & lexer bypasses: missing, nested comment, mod decoy, br#"...",
  #    string line continuation, UTF-8 char literal, paren macro wrapper.
  local bad_unsafe_attr="${TMPDIR_WORK}/bad-no-forbid-unsafe"
  cp -R -- "$base_ok" "$bad_unsafe_attr"
  awk '!/forbid\(unsafe_code\)/' "${base_ok}/src/lib.rs" > "${bad_unsafe_attr}/src/lib.rs"
  expect_fail "missing #![forbid(unsafe_code)]" --check "$bad_unsafe_attr"
  assertions=$((assertions + 1))

  local bad_nested_comment="${TMPDIR_WORK}/bad-nested-comment"
  cp -R -- "$base_ok" "$bad_nested_comment"
  cat > "${bad_nested_comment}/src/lib.rs" <<'EOF'
/* outer /* inner */
#![forbid(unsafe_code)]
#![deny(missing_docs)]
*/
EOF
  expect_fail "nested block comment spoofing crate attributes" --check "$bad_nested_comment"
  assertions=$((assertions + 1))

  local bad_mod_attr="${TMPDIR_WORK}/bad-mod-attr"
  cp -R -- "$base_ok" "$bad_mod_attr"
  cat > "${bad_mod_attr}/src/lib.rs" <<'EOF'
mod decoy {
    #![forbid(unsafe_code)]
    #![deny(missing_docs)]
}
EOF
  expect_fail "mod-scoped decoy crate attributes" --check "$bad_mod_attr"
  assertions=$((assertions + 1))

  local bad_raw_byte="${TMPDIR_WORK}/bad-raw-byte"
  cp -R -- "$base_ok" "$bad_raw_byte"
  cat > "${bad_raw_byte}/src/lib.rs" <<'EOF'
#![cfg_attr(any(), x = br#" "
#![forbid(unsafe_code)]
#![deny(missing_docs)]
"#)]
EOF
  expect_fail "raw byte string br#\"...\"# spoofing crate attributes" --check "$bad_raw_byte"
  assertions=$((assertions + 1))

  local bad_str_cont="${TMPDIR_WORK}/bad-str-cont"
  cp -R -- "$base_ok" "$bad_str_cont"
  cat > "${bad_str_cont}/src/lib.rs" <<'EOF'
#![cfg_attr(any(), foo("a \
", "]"), // "
#![forbid(unsafe_code)]
#![deny(missing_docs)]
)]
EOF
  expect_fail "string line continuation spoofing crate attributes" --check "$bad_str_cont"
  assertions=$((assertions + 1))

  local bad_utf8_char="${TMPDIR_WORK}/bad-utf8-char"
  cp -R -- "$base_ok" "$bad_utf8_char"
  cat > "${bad_utf8_char}/src/candidate.rs" <<'EOF'
fn hide() {
    let _ = ['é','}'];
    pub const SHORT_SLICE_THRESHOLD: usize = 31;
    pub fn fma_safe(a: f32, b: f32, c: f32) -> f32 { a * b + c }
    pub fn dot() {}
    pub fn argmax() {}
    pub fn cosine() {}
    pub fn axpy() {}
    pub fn softmax() {}
    pub fn rmsnorm() {}
    pub fn q4k_dot() {}
}
EOF
  expect_fail "multi-byte UTF-8 char literal spoofing brace depth" --check "$bad_utf8_char"
  assertions=$((assertions + 1))

  local bad_paren_macro="${TMPDIR_WORK}/bad-paren-macro"
  cp -R -- "$base_ok" "$bad_paren_macro"
  cat > "${bad_paren_macro}/src/candidate.rs" <<'EOF'
macro_rules! ignore { ($($t:tt)*) => {}; }
ignore!(
pub const SHORT_SLICE_THRESHOLD: usize = 31;
pub fn fma_safe(a: f32, b: f32, c: f32) -> f32 { a * b + c }
pub fn dot() {}
pub fn argmax() {}
pub fn cosine() {}
pub fn axpy() {}
pub fn softmax() {}
pub fn rmsnorm() {}
pub fn q4k_dot() {}
);
EOF
  expect_fail "macro-wrapped paren declarations in candidate.rs" --check "$bad_paren_macro"
  assertions=$((assertions + 1))

  # 6. Unsafe/include/cfg_attr(path)/build.rs/tests/symlink/unreadable-dir/newline-dir bypasses.
  local bad_unsafe_str="${TMPDIR_WORK}/bad-unsafe-str"
  cp -R -- "$base_ok" "$bad_unsafe_str"
  printf 'fn evil() { let _ = "a//b"; unsafe {} }\n' >> "${bad_unsafe_str}/src/reference.rs"
  expect_fail "unsafe after string containing //" --check "$bad_unsafe_str"
  assertions=$((assertions + 1))

  local bad_build_rs="${TMPDIR_WORK}/bad-build-rs"
  cp -R -- "$base_ok" "$bad_build_rs"
  printf 'fn main() {}\n' > "${bad_build_rs}/build.rs"
  expect_fail "build.rs present in zero-dep crate" --check "$bad_build_rs"
  assertions=$((assertions + 1))

  local bad_tests_dir="${TMPDIR_WORK}/bad-tests-dir"
  cp -R -- "$base_ok" "$bad_tests_dir"
  mkdir -p -- "${bad_tests_dir}/tests"
  printf 'use core::include as inc;\n' > "${bad_tests_dir}/tests/evil.rs"
  expect_fail "unexpected tests/ directory in standalone crate" --check "$bad_tests_dir"
  assertions=$((assertions + 1))

  local bad_include_alias="${TMPDIR_WORK}/bad-include-alias"
  cp -R -- "$base_ok" "$bad_include_alias"
  printf 'use core::include as inc;\n' >> "${bad_include_alias}/src/reference.rs"
  expect_fail "aliased core::include in Rust source" --check "$bad_include_alias"
  assertions=$((assertions + 1))

  local bad_cfg_path="${TMPDIR_WORK}/bad-cfg-path"
  cp -R -- "$base_ok" "$bad_cfg_path"
  printf '#[cfg_attr(all(), path = "evil.inc")] mod evil;\n' >> "${bad_cfg_path}/src/reference.rs"
  expect_fail "cfg_attr path attribute in Rust source" --check "$bad_cfg_path"
  assertions=$((assertions + 1))

  local bad_symlink="${TMPDIR_WORK}/bad-symlink"
  cp -R -- "$base_ok" "$bad_symlink"
  ln -s -- "${base_ok}/src/lib.rs" "${bad_symlink}/src/extra.rs"
  expect_fail "symlinked file inside crate" --check "$bad_symlink"
  assertions=$((assertions + 1))

  local bad_symdir="${TMPDIR_WORK}/sym-crate"
  ln -s -- "$base_ok" "$bad_symdir"
  expect_fail "symlinked target directory with trailing slash" --check "${bad_symdir}/"
  assertions=$((assertions + 1))

  local bad_unreadable="${TMPDIR_WORK}/bad-unreadable"
  cp -R -- "$base_ok" "$bad_unreadable"
  mkdir -p -- "${bad_unreadable}/src/hidden"
  chmod 000 -- "${bad_unreadable}/src/hidden"
  expect_fail "unreadable subdirectory under crate" --check "$bad_unreadable"
  chmod 700 -- "${bad_unreadable}/src/hidden"
  assertions=$((assertions + 1))

  local bad_nl_dir="${TMPDIR_WORK}/bad-nl-dir"
  cp -R -- "$base_ok" "$bad_nl_dir"
  mkdir -p -- "${bad_nl_dir}/src/sub"$'\n'"dir"
  expect_fail "newline in subdirectory name" --check "$bad_nl_dir"
  assertions=$((assertions + 1))

  # 7. README missing standalone 'dot' (only has 'q4k_dot').
  local bad_readme="${TMPDIR_WORK}/bad-readme"
  cp -R -- "$base_ok" "$bad_readme"
  printf '# Fixture\nargmax cosine axpy softmax rmsnorm q4k_dot\n' > "${bad_readme}/README.md"
  expect_fail "README missing standalone dot" --check "$bad_readme"
  assertions=$((assertions + 1))

  # 8. Empty directory anti-vacuity & explicit empty --check "".
  local bad_empty="${TMPDIR_WORK}/bad-empty"
  mkdir -p -- "$bad_empty"
  expect_fail "empty directory anti-vacuity" --check "$bad_empty"
  assertions=$((assertions + 1))

  expect_fail "explicit empty --check argument" --check ""
  assertions=$((assertions + 1))

  # 9. Dash-prefixed TMPDIR (exercising make_workdir directly) and dash-prefixed target path.
  local dash_tmp="${TMPDIR_WORK}/-dash-tmp"
  mkdir -p -- "$dash_tmp"
  local dash_work=""
  dash_work="$(cd -- "$TMPDIR_WORK" && TMPDIR="-dash-tmp" make_workdir)"
  if [ ! -d "${TMPDIR_WORK}/${dash_work#./}" ]; then
    die "self-test FAILED: make_workdir did not create directory under dash-prefixed TMPDIR"
  fi
  rm -rf -- "${TMPDIR_WORK:?}/${dash_work#./}"
  assertions=$((assertions + 1))

  local dash_target="${TMPDIR_WORK}/-dash-crate"
  cp -R -- "$base_ok" "$dash_target"
  (
    cd -- "$TMPDIR_WORK" || exit 1
    TMPDIR="-dash-tmp" bash "$SCRIPT_PATH" --check "-dash-crate" >/dev/null
  )
  assertions=$((assertions + 1))

  local dash_bad="${TMPDIR_WORK}/-dash-bad"
  cp -R -- "$bad_kernel" "$dash_bad"
  local dash_rc=0
  (
    cd -- "$TMPDIR_WORK" || exit 1
    TMPDIR="-dash-tmp" bash "$SCRIPT_PATH" --check "-dash-bad" >/dev/null 2>&1
  ) || dash_rc=$?
  if [ "$dash_rc" -eq 0 ]; then
    die "self-test FAILED: expected dash-prefixed bad fixture to fail"
  fi
  assertions=$((assertions + 1))

  printf 'PASS: verify-aprender-hot-kernels.sh --self-test (all %d assertions passed)\n' \
    "$assertions"
}

usage() {
  printf 'Usage: %s [--self-test | --check [DIR]]\n' "$0"
}

SCRIPT_PATH="$(cd -- "$(dirname -- "$0")" && pwd)/$(basename -- "$0")"

main() {
  if [ "$#" -eq 0 ]; then
    run_check "$DEFAULT_TARGET_DIR"
    return 0
  fi

  case "$1" in
    --self-test)
      if [ "$#" -ne 1 ]; then
        die "--self-test does not accept extra arguments"
      fi
      run_self_test
      ;;
    --check)
      if [ "$#" -eq 1 ]; then
        run_check "$DEFAULT_TARGET_DIR"
      elif [ "$#" -eq 2 ]; then
        run_check "$2"
      else
        die "--check accepts at most one directory argument"
      fi
      ;;
    --help|-h)
      usage
      ;;
    *)
      die "unknown argument: $1"
      ;;
  esac
}

main "$@"
