#!/usr/bin/env bash
# Zero-Python verifier for R13 build-cost static invariants and clean-build
# measurement gates (paiml/ruchy#743).
#
# Usage:
#   scripts/verify-build-cost-r13.sh --check [--] [REPO_ROOT]
#   scripts/verify-build-cost-r13.sh --check-measurement <wall_s> <rss_mib>
#   scripts/verify-build-cost-r13.sh --self-test
set -euo pipefail
export LC_ALL=C
unset CDPATH

TMPDIR_WORK=""
trap 'if [ -n "${TMPDIR_WORK:-}" ]; then chmod -R -- u+rwx "${TMPDIR_WORK:?}" 2>/dev/null || true; rm -rf -- "${TMPDIR_WORK:?}"; fi' EXIT

EXPECTED_LIMITS_HEADER='# <machine>	<measure>	<limit>; see README.md'
R13_MAX_WALL_S='37.0'
R13_MAX_RSS_MIB='204.8'

usage() {
  printf 'usage: %s --check [--] [REPO_ROOT] | --check-measurement <wall_s> <rss_mib> | --self-test\n' "$0" >&2
  return 2
}

# Prefix relative paths with ./ in-shell (never via $(...)) so awk never
# misinterprets leading '-' as an option or '=' as a variable assignment.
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
  created="$(mktemp -d -- "${tmp_base}/verify-build-cost-r13.XXXXXX")" || return 1
  created="$(cd -- "$created" && pwd)" || return 1
  printf -v "$outvar" '%s' "$created"
}

reject_symlink_components() {
  local repo_root="$1"
  local relpath="$2"
  local label="$3"
  local cur="$repo_root"
  local part=""
  local -a parts=()
  IFS='/' read -r -a parts <<< "$relpath"
  for part in "${parts[@]}"; do
    cur="${cur}/${part}"
    if [ -L "$cur" ]; then
      printf 'verify-build-cost-r13: %s: symlink not allowed in path: %q\n' "$label" "$relpath" >&2
      return 1
    fi
  done
}

run_awk() {
  local awk_bin="${AWK:-awk}"
  "$awk_bin" "$@"
}

check_cargo_toml() {
  local repo_root="$1"
  local relpath="Cargo.toml"
  local filepath="${repo_root}/${relpath}"
  local awk_path=""

  reject_symlink_components "$repo_root" "$relpath" "$relpath" || return 1
  if [ ! -f "$filepath" ]; then
    printf 'verify-build-cost-r13: missing Cargo.toml: %q\n' "$filepath" >&2
    return 1
  fi
  if [ ! -s "$filepath" ]; then
    printf 'verify-build-cost-r13: empty Cargo.toml (anti-vacuity): %q\n' "$filepath" >&2
    return 1
  fi

  awk_safe_path "$filepath" awk_path

  FNAME="$filepath" run_awk '
  function fail(msg) {
    printf("verify-build-cost-r13: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  function trim(s) {
    sub(/^[ \t]+/, "", s)
    sub(/[ \t]+$/, "", s)
    return s
  }
  function strip_quotes(s) {
    s = trim(s)
    if (length(s) >= 2 && substr(s, 1, 1) == "\"" && substr(s, length(s), 1) == "\"") {
      return substr(s, 2, length(s) - 2)
    }
    if (length(s) >= 2 && substr(s, 1, 1) == "\047" && substr(s, length(s), 1) == "\047") {
      return substr(s, 2, length(s) - 2)
    }
    return s
  }
  # Normalize a TOML dotted key/header into SEP-separated unquoted segments
  # while respecting quoted segments and rejecting backslash escapes.
  function normalize_dotted(raw,    n, i, c, in_dq, in_sq, tok, out) {
    in_dq = 0
    in_sq = 0
    tok = ""
    out = ""
    n = length(raw)
    for (i = 1; i <= n; i++) {
      c = substr(raw, i, 1)
      if (in_dq) {
        if (c == "\\") {
          fail("backslash escape not allowed in TOML key/header: " raw)
        } else if (c == "\"") {
          tok = tok c
          in_dq = 0
        } else {
          tok = tok c
        }
      } else if (in_sq) {
        tok = tok c
        if (c == "\047") in_sq = 0
      } else {
        if (c == "\"") {
          tok = tok c
          in_dq = 1
        } else if (c == "\047") {
          tok = tok c
          in_sq = 1
        } else if (c == ".") {
          tok = strip_quotes(tok)
          if (tok == "") fail("empty segment in dotted TOML key/header: " raw)
          out = (out == "" ? tok : out SEP tok)
          tok = ""
        } else {
          tok = tok c
        }
      }
    }
    if (in_dq || in_sq) fail("unterminated quote in TOML key/header: " raw)
    tok = strip_quotes(tok)
    if (tok == "") fail("empty segment in dotted TOML key/header: " raw)
    return (out == "" ? tok : out SEP tok)
  }
  # Strip comments and track multiline strings (""" and \047\047\047) across lines,
  # handling TOML 1.0 4- and 5-quote closing runs without state desync.
  # When track_depth != 0, also updates val_depth for brackets/braces outside strings.
  function strip_line(s, track_depth,    n, i, c, c3, q, in_dq, in_sq, esc, out) {
    in_dq = 0
    in_sq = 0
    esc = 0
    out = ""
    n = length(s)
    i = 1
    while (i <= n) {
      c = substr(s, i, 1)
      c3 = substr(s, i, 3)
      if (ml_mode == 1) {
        if (esc) {
          esc = 0
          i++
          continue
        }
        if (c == "\\") {
          esc = 1
          i++
          continue
        }
        if (c == "\"") {
          q = 0
          while (i + q <= n && substr(s, i + q, 1) == "\"") q++
          if (q > 5) fail("malformed multiline basic string delimiter (>5 quotes)")
          if (q >= 3) {
            ml_mode = 0
            out = out "\"\"\""
          }
          i += q
          continue
        }
        i++
        continue
      }
      if (ml_mode == 2) {
        if (c == "\047") {
          q = 0
          while (i + q <= n && substr(s, i + q, 1) == "\047") q++
          if (q > 5) fail("malformed multiline literal string delimiter (>5 quotes)")
          if (q >= 3) {
            ml_mode = 0
            out = out "\047\047\047"
          }
          i += q
          continue
        }
        i++
        continue
      }
      if (in_dq) {
        out = out c
        if (esc) {
          esc = 0
        } else if (c == "\\") {
          esc = 1
        } else if (c == "\"") {
          in_dq = 0
        }
        i++
        continue
      }
      if (in_sq) {
        out = out c
        if (c == "\047") in_sq = 0
        i++
        continue
      }
      if (c == "#") {
        break
      }
      if (c3 == "\"\"\"") {
        ml_mode = 1
        out = out "\"\"\""
        i += 3
        continue
      }
      if (c3 == "\047\047\047") {
        ml_mode = 2
        out = out "\047\047\047"
        i += 3
        continue
      }
      if (c == "\"") {
        in_dq = 1
        out = out c
        i++
        continue
      }
      if (c == "\047") {
        in_sq = 1
        out = out c
        i++
        continue
      }
      if (track_depth) {
        if (c == "[" || c == "{") {
          val_depth++
        } else if (c == "]" || c == "}") {
          val_depth--
          if (val_depth < 0) fail("unmatched closing bracket/brace")
        }
      }
      out = out c
      i++
    }
    if (in_dq || in_sq) fail("unterminated single-line string")
    return out
  }
  function update_value_depth(v,    n, i, c, in_dq, in_sq, esc) {
    in_dq = 0
    in_sq = 0
    esc = 0
    n = length(v)
    for (i = 1; i <= n; i++) {
      c = substr(v, i, 1)
      if (in_dq) {
        if (esc) esc = 0
        else if (c == "\\") esc = 1
        else if (c == "\"") in_dq = 0
      } else if (in_sq) {
        if (c == "\047") in_sq = 0
      } else {
        if (c == "\"") in_dq = 1
        else if (c == "\047") in_sq = 1
        else if (c == "[" || c == "{") val_depth++
        else if (c == "]" || c == "}") {
          val_depth--
          if (val_depth < 0) fail("unmatched closing bracket/brace in value")
        }
      }
    }
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    SEP = "\037"
    SEC_RELEASE = "profile" SEP "release"
    aborted = 0
    ml_mode = 0
    val_depth = 0
    section = ""
    seen_release = 0
    seen_deps = 0
    seen_bdeps = 0
    has_strip = 0
    has_cgu = 0
    has_lto = 0
    val_strip = ""
    val_cgu = ""
    val_lto = ""
  }
  {
    if (NR == 1 && index($0, "\357\273\277") == 1) fail("UTF-8 BOM not allowed")
    if ($0 ~ /[\000-\010\013-\037\177]/) fail("control character not allowed")
    was_nested = (ml_mode != 0 || val_depth > 0)
    line = trim(strip_line($0, was_nested))
    if (was_nested) next
    if (line == "") next

    if (line ~ /^\[/) {
      if (line ~ /^\[\[[^\[\]]+\]\]$/) {
        section = "[[" normalize_dotted(substr(line, 3, length(line) - 4)) "]]"
      } else if (line ~ /^\[[^\[\]]+\]$/) {
        section = normalize_dotted(substr(line, 2, length(line) - 2))
        if (section == SEC_RELEASE) {
          if (seen_release) fail("duplicate [profile.release] section")
          seen_release = 1
        } else if (index(section, SEC_RELEASE SEP) == 1) {
          fail("unexpected [profile.release.*] override section")
        } else if (section == "dependencies") {
          if (seen_deps) fail("duplicate [dependencies] section")
          seen_deps = 1
        } else if (section == "build-dependencies") {
          if (seen_bdeps) fail("duplicate [build-dependencies] section")
          seen_bdeps = 1
        } else if (index(section, "dependencies" SEP) == 1 || index(section, "build-dependencies" SEP) == 1) {
          fail("build/runtime dependency sub-table not allowed")
        } else if (section ~ ("^target" SEP "[^" SEP "]+" SEP "(dependencies|build-dependencies)" SEP)) {
          fail("target-scoped dependency sub-table not allowed")
        }
      } else {
        fail("malformed TOML section header: " line)
      }
      next
    }

    if (section == "dependencies" || section == "build-dependencies" ||
        section ~ ("^target" SEP "[^" SEP "]+" SEP "(dependencies|build-dependencies)$")) {
      fail("root dependency section must be empty (zero third-party build crates): " line)
    }

    eq = index(line, "=")
    if (eq > 0) {
      raw_k = trim(substr(line, 1, eq - 1))
      k = normalize_dotted(raw_k)
      v = trim(substr(line, eq + 1))
      full_k = (section == "" ? k : section SEP k)

      if (full_k == "dependencies" || index(full_k, "dependencies" SEP) == 1 ||
          full_k == "build-dependencies" || index(full_k, "build-dependencies" SEP) == 1) {
        fail("build/runtime dependency declaration not allowed: " line)
      }
      if (full_k == "target" || index(full_k, "target" SEP) == 1) {
        if (full_k !~ ("^target" SEP "[^" SEP "]+" SEP "dev-dependencies(" SEP "|$)")) {
          fail("target-scoped non-dev dependency declaration not allowed: " line)
        }
      }

      if (section == "") {
        if (k == "profile" || index(k, "profile" SEP) == 1) {
          fail("root-level inline/dotted profile override not allowed: " line)
        }
      } else if (section == "profile") {
        if (k == "release" || index(k, "release" SEP) == 1) {
          fail("inline/dotted [profile] release override not allowed: " line)
        }
      } else if (section == SEC_RELEASE) {
        if (index(k, SEP) > 0 || k == "build-override" || k == "package" || v ~ /^[\{\[]/) {
          fail("sub-table or inline/array override not allowed in [profile.release]: " line)
        }
        if (k == "strip") {
          if (has_strip) fail("duplicate strip key in [profile.release]")
          has_strip = 1
          val_strip = v
        } else if (k == "codegen-units") {
          if (has_cgu) fail("duplicate codegen-units key in [profile.release]")
          has_cgu = 1
          val_cgu = v
        } else if (k == "lto") {
          if (has_lto) fail("duplicate lto key in [profile.release]")
          has_lto = 1
          val_lto = v
        }
      }
      update_value_depth(v)
    } else if (section == SEC_RELEASE) {
      fail("expected key = value in [profile.release]: " line)
    }
  }
  END {
    if (aborted) exit 1
    if (ml_mode != 0) {
      printf("verify-build-cost-r13: %s: unterminated multiline string\n", fname) > "/dev/stderr"
      exit 1
    }
    if (val_depth != 0) {
      printf("verify-build-cost-r13: %s: unterminated array or inline table\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!seen_release) {
      printf("verify-build-cost-r13: %s: missing [profile.release] section\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_strip || val_strip != "true") {
      printf("verify-build-cost-r13: %s: [profile.release] must set strip = true (got: %s)\n", fname, has_strip ? val_strip : "<missing>") > "/dev/stderr"
      exit 1
    }
    if (!has_cgu || val_cgu != "2") {
      printf("verify-build-cost-r13: %s: [profile.release] must set codegen-units = 2 (got: %s)\n", fname, has_cgu ? val_cgu : "<missing>") > "/dev/stderr"
      exit 1
    }
    if (!has_lto || (val_lto != "\"off\"" && val_lto != "\047off\047")) {
      printf("verify-build-cost-r13: %s: [profile.release] must set lto = \"off\" (got: %s)\n", fname, has_lto ? val_lto : "<missing>") > "/dev/stderr"
      exit 1
    }
    printf("verify-build-cost-r13: Cargo.toml OK (strip=true, codegen-units=2, lto=\"off\", deps=0)\n")
  }
  ' "$awk_path"
}

check_allowlist() {
  local repo_root="$1"
  local relpath="allowlist.txt"
  local filepath="${repo_root}/${relpath}"
  local awk_path=""

  reject_symlink_components "$repo_root" "$relpath" "$relpath" || return 1
  if [ ! -f "$filepath" ]; then
    printf 'verify-build-cost-r13: missing allowlist.txt: %q\n' "$filepath" >&2
    return 1
  fi
  if [ ! -s "$filepath" ]; then
    printf 'verify-build-cost-r13: empty allowlist.txt (anti-vacuity): %q\n' "$filepath" >&2
    return 1
  fi

  awk_safe_path "$filepath" awk_path

  FNAME="$filepath" run_awk '
  function fail(msg) {
    printf("verify-build-cost-r13: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  BEGIN {
    fname = ENVIRON["FNAME"]
    aborted = 0
    count = 0
    has_ruchy = 0
  }
  {
    if (NR == 1 && index($0, "\357\273\277") == 1) fail("UTF-8 BOM not allowed")
    if ($0 ~ /[\000-\010\013-\037\177]/) fail("control character not allowed")
    if ($0 == "") fail("blank line not allowed")
    if (substr($0, 1, 1) == "#") next
    if ($0 !~ /^[a-z][a-z0-9_-]*$/) fail("invalid crate name: " $0)
    if ($0 !~ /^(ruchy|(ruchy|aprender)(-[a-z0-9]+)+)$/) {
      fail("non-paiml or malformed crate not allowed in allowlist.txt: " $0)
    }
    if ($0 in seen) fail("duplicate crate entry: " $0)
    seen[$0] = 1
    if ($0 == "ruchy") has_ruchy = 1
    count++
  }
  END {
    if (aborted) exit 1
    if (count == 0) {
      printf("verify-build-cost-r13: %s: zero crate entries (anti-vacuity)\n", fname) > "/dev/stderr"
      exit 1
    }
    if (!has_ruchy) {
      printf("verify-build-cost-r13: %s: missing required root crate '\''ruchy'\''\n", fname) > "/dev/stderr"
      exit 1
    }
    printf("verify-build-cost-r13: allowlist.txt OK (%d paiml crates, 0 external)\n", count)
  }
  ' "$awk_path"
}

check_limits_tsv() {
  local repo_root="$1"
  local relpath="bench/caps/limits.tsv"
  local filepath="${repo_root}/${relpath}"
  local awk_path=""

  reject_symlink_components "$repo_root" "$relpath" "$relpath" || return 1
  if [ ! -f "$filepath" ]; then
    printf 'verify-build-cost-r13: missing bench/caps/limits.tsv: %q\n' "$filepath" >&2
    return 1
  fi
  if [ ! -s "$filepath" ]; then
    printf 'verify-build-cost-r13: empty bench/caps/limits.tsv (anti-vacuity): %q\n' "$filepath" >&2
    return 1
  fi

  awk_safe_path "$filepath" awk_path

  EXP_HDR="$EXPECTED_LIMITS_HEADER" FNAME="$filepath" run_awk -F '\t' '
  function fail(msg) {
    printf("verify-build-cost-r13: %s:%d: %s\n", fname, NR, msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  BEGIN {
    exp_hdr = ENVIRON["EXP_HDR"]
    fname = ENVIRON["FNAME"]
    aborted = 0
    rows = 0
    build_ruchy_rows = 0
  }
  {
    if (NR == 1 && index($0, "\357\273\277") == 1) fail("UTF-8 BOM not allowed")
    if ($0 ~ /[\000-\010\013-\037\177]/) fail("control character not allowed")
    if ($0 == "") fail("blank line not allowed")
    if (NR == 1) {
      if ($0 != exp_hdr) fail("unexpected header line on line 1")
      next
    }
    if (substr($0, 1, 1) == "#") fail("comment line only permitted on line 1")
    if (NF != 3) fail("expected exactly 3 tab-separated columns, got " NF)
    if ($1 !~ /^[A-Za-z0-9_.-]+$/) fail("invalid machine identifier: " $1)
    if ($2 !~ /^[A-Za-z0-9_.-]+$/) fail("invalid measure identifier: " $2)
    if ($3 !~ /^[1-9][0-9]*$/ || length($3) > 15) {
      fail("limit must be a strictly positive finite integer (<=15 digits): " $3)
    }
    key = $1 "\t" $2
    if (key in seen) fail("duplicate machine/measure key: " $1 " " $2)
    seen[key] = 1
    rows++
    if ($2 == "build-ruchy") {
      build_ruchy_rows++
    }
  }
  END {
    if (aborted) exit 1
    if (rows == 0) {
      printf("verify-build-cost-r13: %s: zero data rows (anti-vacuity)\n", fname) > "/dev/stderr"
      exit 1
    }
    if (build_ruchy_rows == 0) {
      printf("verify-build-cost-r13: %s: zero build-ruchy rows (anti-vacuity)\n", fname) > "/dev/stderr"
      exit 1
    }
    printf("verify-build-cost-r13: limits.tsv OK (%d rows, %d build-ruchy rows)\n", rows, build_ruchy_rows)
  }
  ' "$awk_path"
}

check_repo() {
  local repo_root="${1-.}"
  if [ -z "$repo_root" ] || [[ "$repo_root" == *$'\n'* ]] || [[ "$repo_root" == *$'\r'* ]]; then
    printf 'verify-build-cost-r13: invalid REPO_ROOT: %q\n' "$repo_root" >&2
    return 1
  fi
  case "/${repo_root}/" in
    */../*)
      printf 'verify-build-cost-r13: REPO_ROOT must not contain .. segments: %q\n' "$repo_root" >&2
      return 1
      ;;
  esac
  local check_root="$repo_root"
  while [ "${#check_root}" -gt 1 ]; do
    if [ "${check_root%/}" != "$check_root" ]; then
      check_root="${check_root%/}"
    elif [ "${check_root%/.}" != "$check_root" ]; then
      check_root="${check_root%/.}"
    else
      break
    fi
  done
  if [ -z "$check_root" ]; then
    check_root="/"
  fi
  if [ -L "$check_root" ]; then
    printf 'verify-build-cost-r13: REPO_ROOT must not be a symlink: %q\n' "$repo_root" >&2
    return 1
  fi
  if [ ! -d "$check_root" ]; then
    printf 'verify-build-cost-r13: REPO_ROOT is not a directory: %q\n' "$repo_root" >&2
    return 1
  fi

  check_cargo_toml "$check_root" || return 1
  check_allowlist "$check_root" || return 1
  check_limits_tsv "$check_root" || return 1
}

validate_positive_decimal() {
  local label="$1"
  local val="$2"
  if [ -z "$val" ] || [[ "$val" == *$'\n'* ]] || [[ "$val" == *$'\r'* ]]; then
    printf 'verify-build-cost-r13: invalid %s (empty or multiline): %q\n' "$label" "$val" >&2
    return 1
  fi
  if (( ${#val} > 32 )) || [[ ! "$val" =~ ^[0-9]+(\.[0-9]+)?$ ]]; then
    printf 'verify-build-cost-r13: invalid %s (must be finite positive decimal): %q\n' "$label" "$val" >&2
    return 1
  fi
}

check_measurement() {
  local wall_s="$1"
  local rss_mib="$2"

  validate_positive_decimal "wall_s" "$wall_s" || return 1
  validate_positive_decimal "rss_mib" "$rss_mib" || return 1

  WALL_S="$wall_s" RSS_MIB="$rss_mib" MAX_WALL="$R13_MAX_WALL_S" MAX_RSS="$R13_MAX_RSS_MIB" run_awk '
  function fail(msg) {
    printf("verify-build-cost-r13: %s\n", msg) > "/dev/stderr"
    aborted = 1
    exit 1
  }
  function dec_int(s,    p, ip) {
    p = index(s, ".")
    ip = (p > 0 ? substr(s, 1, p - 1) : s)
    sub(/^0+/, "", ip)
    return (ip == "" ? "0" : ip)
  }
  function dec_frac(s,    p, fp) {
    p = index(s, ".")
    if (p == 0) return ""
    fp = substr(s, p + 1)
    sub(/0+$/, "", fp)
    return fp
  }
  function dec_is_positive(s) {
    return (dec_int(s) != "0" || dec_frac(s) != "")
  }
  # Exact base-10 decimal comparison using forced pure-string comparison:
  # returns -1 if a < b, 0 if a == b, 1 if a > b.
  function cmp_decimal(a, b,    ia, ib, fa, fb) {
    ia = dec_int(a)
    ib = dec_int(b)
    if (length(ia) != length(ib)) return (length(ia) < length(ib) ? -1 : 1)
    if (("x" ia) != ("x" ib)) return (("x" ia) < ("x" ib) ? -1 : 1)
    fa = dec_frac(a)
    fb = dec_frac(b)
    if (("x" fa) != ("x" fb)) return (("x" fa) < ("x" fb) ? -1 : 1)
    return 0
  }
  BEGIN {
    aborted = 0
    ws = ENVIRON["WALL_S"]
    rs = ENVIRON["RSS_MIB"]
    mw = ENVIRON["MAX_WALL"]
    mr = ENVIRON["MAX_RSS"]

    if (ws !~ /^[0-9]+(\.[0-9]+)?$/) fail("invalid wall_s: " ws)
    if (rs !~ /^[0-9]+(\.[0-9]+)?$/) fail("invalid rss_mib: " rs)

    if (!dec_is_positive(ws)) fail("wall_s must be strictly positive: " ws)
    if (!dec_is_positive(rs)) fail("rss_mib must be strictly positive: " rs)

    if (cmp_decimal(ws, mw) > 0) {
      fail(sprintf("wall_s %s exceeds R13 target %s s", ws, mw))
    }
    if (cmp_decimal(rs, mr) > 0) {
      fail(sprintf("rss_mib %s exceeds R13 target %s MiB (0.2 GiB)", rs, mr))
    }
    printf("verify-build-cost-r13: measurement OK (wall_s=%s <= %s s, rss_mib=%s <= %s MiB)\n",
      ws, mw, rs, mr)
    exit 0
  }
  END {
    if (aborted) exit 1
  }
  ' < /dev/null
}

expect_pass() {
  local label="$1"
  shift
  SELF_TEST_TOTAL=$((SELF_TEST_TOTAL + 1))
  if ! "$@" >/dev/null 2>&1; then
    printf 'self-test FAIL (%s): expected pass but failed\n' "$label" >&2
    return 1
  fi
  SELF_TEST_PASS=$((SELF_TEST_PASS + 1))
}

expect_fail() {
  local label="$1"
  shift
  SELF_TEST_TOTAL=$((SELF_TEST_TOTAL + 1))
  if "$@" >/dev/null 2>&1; then
    printf 'self-test FAIL (%s): expected failure but succeeded\n' "$label" >&2
    return 1
  fi
  SELF_TEST_PASS=$((SELF_TEST_PASS + 1))
}

write_valid_fixture() {
  local dir="$1"
  mkdir -p -- "${dir}/bench/caps"
  cat > "${dir}/Cargo.toml" <<'EOF'
[package]
name = "ruchy"
version = "5.22.0"

[dependencies]
# None.

[profile.release]
strip = true
codegen-units = 2
lto = "off"
EOF

  cat > "${dir}/allowlist.txt" <<'EOF'
# paiml crates only
aprender-fft
ruchy
ruchy-kernels
EOF

  printf '%s\naarch64\tbuild-ruchy\t14656598766\nx86_64\tbuild-ruchy\t15036227250\n' \
    "$EXPECTED_LIMITS_HEADER" > "${dir}/bench/caps/limits.tsv"
}

run_in_dir_with_tmpdir() {
  local dir="$1"
  local tmp_val="$2"
  shift 2
  (
    cd -- "$dir"
    TMPDIR="$tmp_val" "$@"
  )
}

probe_make_work_dir() {
  local dir="$1"
  local tmp_val="$2"
  (
    cd -- "$dir"
    local d=""
    TMPDIR="$tmp_val" make_work_dir d
    test -d "$d"
    case "$d" in
      "${TMPDIR_WORK}/"*) rm -rf -- "${d:?}" ;;
      *) return 1 ;;
    esac
  )
}

run_self_test() {
  make_work_dir TMPDIR_WORK || return 1
  SELF_TEST_PASS=0
  SELF_TEST_TOTAL=0

  local good="${TMPDIR_WORK}/good"
  write_valid_fixture "$good"

  # 1. Valid fixture passes --check
  expect_pass "valid-fixture" main --check "$good"

  # 2-4. Missing files fail
  local f_miss_cargo="${TMPDIR_WORK}/miss-cargo"
  write_valid_fixture "$f_miss_cargo"
  rm -f -- "${f_miss_cargo}/Cargo.toml"
  expect_fail "missing-cargo-toml" main --check "$f_miss_cargo"

  local f_miss_allow="${TMPDIR_WORK}/miss-allow"
  write_valid_fixture "$f_miss_allow"
  rm -f -- "${f_miss_allow}/allowlist.txt"
  expect_fail "missing-allowlist" main --check "$f_miss_allow"

  local f_miss_limits="${TMPDIR_WORK}/miss-limits"
  write_valid_fixture "$f_miss_limits"
  rm -f -- "${f_miss_limits}/bench/caps/limits.tsv"
  expect_fail "missing-limits" main --check "$f_miss_limits"

  # 5-7. Empty files fail (anti-vacuity)
  local f_empty_cargo="${TMPDIR_WORK}/empty-cargo"
  write_valid_fixture "$f_empty_cargo"
  : > "${f_empty_cargo}/Cargo.toml"
  expect_fail "empty-cargo-toml" main --check "$f_empty_cargo"

  local f_empty_allow="${TMPDIR_WORK}/empty-allow"
  write_valid_fixture "$f_empty_allow"
  : > "${f_empty_allow}/allowlist.txt"
  expect_fail "empty-allowlist" main --check "$f_empty_allow"

  local f_empty_limits="${TMPDIR_WORK}/empty-limits"
  write_valid_fixture "$f_empty_limits"
  : > "${f_empty_limits}/bench/caps/limits.tsv"
  expect_fail "empty-limits" main --check "$f_empty_limits"

  # 8-13. allowlist.txt failure modes
  local f_allow_comments="${TMPDIR_WORK}/allow-comments"
  write_valid_fixture "$f_allow_comments"
  printf '# only comments\n' > "${f_allow_comments}/allowlist.txt"
  expect_fail "allowlist-comment-only" main --check "$f_allow_comments"

  local f_allow_dup="${TMPDIR_WORK}/allow-dup"
  write_valid_fixture "$f_allow_dup"
  printf 'ruchy\nruchy\n' > "${f_allow_dup}/allowlist.txt"
  expect_fail "allowlist-duplicate" main --check "$f_allow_dup"

  local f_allow_ext="${TMPDIR_WORK}/allow-ext"
  write_valid_fixture "$f_allow_ext"
  printf 'ruchy\nserde\n' > "${f_allow_ext}/allowlist.txt"
  expect_fail "allowlist-external-crate" main --check "$f_allow_ext"

  local f_allow_noruchy="${TMPDIR_WORK}/allow-noruchy"
  write_valid_fixture "$f_allow_noruchy"
  printf 'aprender-fft\n' > "${f_allow_noruchy}/allowlist.txt"
  expect_fail "allowlist-missing-ruchy" main --check "$f_allow_noruchy"

  local f_allow_badname="${TMPDIR_WORK}/allow-badname"
  write_valid_fixture "$f_allow_badname"
  printf 'ruchy\nBadCrate\n' > "${f_allow_badname}/allowlist.txt"
  expect_fail "allowlist-invalid-name" main --check "$f_allow_badname"

  local f_allow_ctrl="${TMPDIR_WORK}/allow-ctrl"
  write_valid_fixture "$f_allow_ctrl"
  printf 'ruchy\r\n' > "${f_allow_ctrl}/allowlist.txt"
  expect_fail "allowlist-control-char" main --check "$f_allow_ctrl"

  # 14-20. Cargo.toml [profile.release] and [dependencies] failure modes
  local f_no_rel="${TMPDIR_WORK}/no-rel"
  write_valid_fixture "$f_no_rel"
  printf '[package]\nname = "ruchy"\n' > "${f_no_rel}/Cargo.toml"
  expect_fail "cargo-missing-profile-release" main --check "$f_no_rel"

  local f_bad_strip="${TMPDIR_WORK}/bad-strip"
  write_valid_fixture "$f_bad_strip"
  printf '[profile.release]\nstrip = false\ncodegen-units = 2\nlto = "off"\n' > "${f_bad_strip}/Cargo.toml"
  expect_fail "cargo-strip-false" main --check "$f_bad_strip"

  local f_bad_cgu="${TMPDIR_WORK}/bad-cgu"
  write_valid_fixture "$f_bad_cgu"
  printf '[profile.release]\nstrip = true\ncodegen-units = 16\nlto = "off"\n' > "${f_bad_cgu}/Cargo.toml"
  expect_fail "cargo-cgu-16" main --check "$f_bad_cgu"

  local f_bad_lto="${TMPDIR_WORK}/bad-lto"
  write_valid_fixture "$f_bad_lto"
  printf '[profile.release]\nstrip = true\ncodegen-units = 2\nlto = "fat"\n' > "${f_bad_lto}/Cargo.toml"
  expect_fail "cargo-lto-fat" main --check "$f_bad_lto"

  local f_nonempty_deps="${TMPDIR_WORK}/nonempty-deps"
  write_valid_fixture "$f_nonempty_deps"
  printf '[dependencies]\nserde = "1.0"\n[profile.release]\nstrip = true\ncodegen-units = 2\nlto = "off"\n' > "${f_nonempty_deps}/Cargo.toml"
  expect_fail "cargo-nonempty-dependencies" main --check "$f_nonempty_deps"

  local f_dup_key="${TMPDIR_WORK}/dup-key"
  write_valid_fixture "$f_dup_key"
  printf '[profile.release]\nstrip = true\nstrip = true\ncodegen-units = 2\nlto = "off"\n' > "${f_dup_key}/Cargo.toml"
  expect_fail "cargo-duplicate-release-key" main --check "$f_dup_key"

  local f_cargo_ctrl="${TMPDIR_WORK}/cargo-ctrl"
  write_valid_fixture "$f_cargo_ctrl"
  printf '[profile.release]\r\nstrip = true\ncodegen-units = 2\nlto = "off"\n' > "${f_cargo_ctrl}/Cargo.toml"
  expect_fail "cargo-control-char" main --check "$f_cargo_ctrl"

  # 21-28. bench/caps/limits.tsv failure modes
  local f_lim_hdr="${TMPDIR_WORK}/lim-hdr"
  write_valid_fixture "$f_lim_hdr"
  printf '%s\n' "$EXPECTED_LIMITS_HEADER" > "${f_lim_hdr}/bench/caps/limits.tsv"
  expect_fail "limits-header-only" main --check "$f_lim_hdr"

  local f_lim_nobuild="${TMPDIR_WORK}/lim-nobuild"
  write_valid_fixture "$f_lim_nobuild"
  printf '%s\nx86_64\tbinary-bytes\t5195505\n' "$EXPECTED_LIMITS_HEADER" > "${f_lim_nobuild}/bench/caps/limits.tsv"
  expect_fail "limits-missing-build-ruchy" main --check "$f_lim_nobuild"

  local f_lim_zero="${TMPDIR_WORK}/lim-zero"
  write_valid_fixture "$f_lim_zero"
  printf '%s\nx86_64\tbuild-ruchy\t0\n' "$EXPECTED_LIMITS_HEADER" > "${f_lim_zero}/bench/caps/limits.tsv"
  expect_fail "limits-zero" main --check "$f_lim_zero"

  local f_lim_neg="${TMPDIR_WORK}/lim-neg"
  write_valid_fixture "$f_lim_neg"
  printf '%s\nx86_64\tbuild-ruchy\t-42\n' "$EXPECTED_LIMITS_HEADER" > "${f_lim_neg}/bench/caps/limits.tsv"
  expect_fail "limits-negative" main --check "$f_lim_neg"

  local f_lim_nan="${TMPDIR_WORK}/lim-nan"
  write_valid_fixture "$f_lim_nan"
  printf '%s\nx86_64\tbuild-ruchy\tNaN\n' "$EXPECTED_LIMITS_HEADER" > "${f_lim_nan}/bench/caps/limits.tsv"
  expect_fail "limits-nan" main --check "$f_lim_nan"

  local f_lim_dup="${TMPDIR_WORK}/lim-dup"
  write_valid_fixture "$f_lim_dup"
  printf '%s\nx86_64\tbuild-ruchy\t100\nx86_64\tbuild-ruchy\t200\n' "$EXPECTED_LIMITS_HEADER" > "${f_lim_dup}/bench/caps/limits.tsv"
  expect_fail "limits-duplicate-key" main --check "$f_lim_dup"

  local f_lim_cols="${TMPDIR_WORK}/lim-cols"
  write_valid_fixture "$f_lim_cols"
  printf '%s\nx86_64\tbuild-ruchy\n' "$EXPECTED_LIMITS_HEADER" > "${f_lim_cols}/bench/caps/limits.tsv"
  expect_fail "limits-bad-columns" main --check "$f_lim_cols"

  local f_symlink="${TMPDIR_WORK}/symlink-allow"
  write_valid_fixture "$f_symlink"
  rm -f -- "${f_symlink}/allowlist.txt"
  ln -s -- "${good}/allowlist.txt" "${f_symlink}/allowlist.txt"
  expect_fail "symlink-allowlist" main --check "$f_symlink"

  # 29-42. --check-measurement pass & failure modes
  expect_pass "meas-within-target" main --check-measurement 30.5 180.25
  expect_pass "meas-exact-boundary" main --check-measurement 37.0 204.8
  expect_fail "meas-over-wall" main --check-measurement 37.01 180.0
  expect_fail "meas-over-rss" main --check-measurement 30.0 204.81
  expect_fail "meas-missing-args" main --check-measurement
  expect_fail "meas-one-arg" main --check-measurement 30.0
  expect_fail "meas-extra-arg" main --check-measurement 30.0 180.0 1
  expect_fail "meas-empty-wall" main --check-measurement "" 180.0
  expect_fail "meas-zero-wall" main --check-measurement 0 180.0
  expect_fail "meas-zero-rss" main --check-measurement 10.0 0.0
  expect_fail "meas-neg-wall" main --check-measurement -1.5 180.0
  expect_fail "meas-nan" main --check-measurement NaN 180.0
  expect_fail "meas-inf" main --check-measurement 10.0 Inf
  expect_fail "meas-sci-notation" main --check-measurement 1e1 180.0
  expect_fail "meas-multiline-wall" main --check-measurement $'10.0\n20.0' 180.0
  expect_fail "meas-multiline-rss" main --check-measurement 10.0 $'100.0\n200.0'

  local script_abs=""
  local script_dir="${0%/*}"
  local script_base="${0##*/}"
  local dir_abs=""
  if [ "$script_dir" = "$0" ]; then
    script_dir="."
  elif [ -z "$script_dir" ]; then
    script_dir="/"
  fi
  dir_abs="$(cd -- "$script_dir" && pwd)"
  if [ "$dir_abs" = "/" ]; then
    script_abs="/${script_base}"
  else
    script_abs="${dir_abs}/${script_base}"
  fi

  # Adversarial regression assertions: empty REPO_ROOT, symlinked REPO_ROOT,
  # TOML dependency/profile bypasses, malformed allowlist hyphens, and IEEE-754 boundary rounding.
  expect_fail "empty-repo-root" main --check ""

  local sym_repo="${TMPDIR_WORK}/sym-repo"
  ln -s -- "$good" "$sym_repo"
  expect_fail "symlink-repo-root" main --check "$sym_repo"
  expect_fail "symlink-repo-root-trailing-slash" main --check "${sym_repo}/"
  expect_fail "symlink-repo-root-trailing-dot" main --check "${sym_repo}/."
  expect_fail "symlink-repo-root-trailing-dot-slash" main --check "${sym_repo}/./"
  expect_fail "symlink-repo-root-dotdot" main --check "${sym_repo}/bench/.."

  local f_bom_cargo="${TMPDIR_WORK}/bom-cargo"
  write_valid_fixture "$f_bom_cargo"
  printf '\357\273\277[dependencies]\nserde = "1.0"\n[profile.release]\nstrip = true\ncodegen-units = 2\nlto = "off"\n' > "${f_bom_cargo}/Cargo.toml"
  expect_fail "cargo-utf8-bom-dep" main --check "$f_bom_cargo"

  local f_bom_allow="${TMPDIR_WORK}/bom-allow"
  write_valid_fixture "$f_bom_allow"
  printf '\357\273\277ruchy\n' > "${f_bom_allow}/allowlist.txt"
  expect_fail "allowlist-utf8-bom" main --check "$f_bom_allow"

  local f_bom_limits="${TMPDIR_WORK}/bom-limits"
  write_valid_fixture "$f_bom_limits"
  printf '\357\273\277%s\nx86_64\tbuild-ruchy\t15036227250\n' "$EXPECTED_LIMITS_HEADER" > "${f_bom_limits}/bench/caps/limits.tsv"
  expect_fail "limits-utf8-bom" main --check "$f_bom_limits"

  local f_ml_arr_root="${TMPDIR_WORK}/ml-arr-root"
  write_valid_fixture "$f_ml_arr_root"
  cat > "${f_ml_arr_root}/Cargo.toml" <<'EOF'
unused = [
  [1]
]
dependencies = { serde = "1.0" }
[package]
name = "ruchy"
version = "5.22.0"
[profile.release]
strip = true
codegen-units = 2
lto = "off"
EOF
  expect_fail "cargo-multiline-array-root-dep" main --check "$f_ml_arr_root"

  local f_ml_arr_rel="${TMPDIR_WORK}/ml-arr-rel"
  write_valid_fixture "$f_ml_arr_rel"
  cat > "${f_ml_arr_rel}/Cargo.toml" <<'EOF'
[package]
name = "ruchy"
version = "5.22.0"
[profile.release]
strip = true
codegen-units = 2
lto = "off"
unused = [
  [1]
]
build-override.codegen-units = 1
EOF
  expect_fail "cargo-multiline-array-release-override" main --check "$f_ml_arr_rel"

  local f_ml_arr_eq="${TMPDIR_WORK}/ml-arr-eq"
  write_valid_fixture "$f_ml_arr_eq"
  cat > "${f_ml_arr_eq}/Cargo.toml" <<'EOF'
[package]
name = "ruchy"
version = "5.22.0"
include = [
  "a=b",
]
[profile.release]
strip = true
codegen-units = 2
lto = "off"
EOF
  expect_pass "cargo-multiline-array-with-equals-valid" main --check "$f_ml_arr_eq"

  local f_ml_4q="${TMPDIR_WORK}/ml-4q"
  write_valid_fixture "$f_ml_4q"
  cat > "${f_ml_4q}/Cargo.toml" <<'EOF'
[package]
name = "ruchy"
version = "5.22.0"
description = """
foo"""" # " """
[dependencies]
serde = "1.0"
[profile.release]
strip = false
codegen-units = 16
lto = "fat"
[package.metadata]
spoof = """
[profile.release]
strip = true
codegen-units = 2
lto = "off"
[package]
""" # """
EOF
  expect_fail "cargo-ml-4quote-desync" main --check "$f_ml_4q"

  local f_ml_sq4="${TMPDIR_WORK}/ml-sq4"
  write_valid_fixture "$f_ml_sq4"
  cat > "${f_ml_sq4}/Cargo.toml" <<'EOF'
[package]
name = "ruchy"
description = '''
foo'''' # ' '''
[dependencies]
serde = "1.0"
[profile.release]
strip = true
codegen-units = 2
lto = "off"
EOF
  expect_fail "cargo-ml-literal-4quote-desync" main --check "$f_ml_sq4"

  local f_target_inline="${TMPDIR_WORK}/target-inline"
  write_valid_fixture "$f_target_inline"
  printf '[target.\047cfg(unix)\047]\ndependencies = { serde = "1.0" }\n[profile.release]\nstrip = true\ncodegen-units = 2\nlto = "off"\n' > "${f_target_inline}/Cargo.toml"
  expect_fail "cargo-target-inline-dep" main --check "$f_target_inline"

  local f_target_dotted="${TMPDIR_WORK}/target-dotted"
  write_valid_fixture "$f_target_dotted"
  printf '[target.\047cfg(unix)\047]\ndependencies.serde = "1.0"\n[profile.release]\nstrip = true\ncodegen-units = 2\nlto = "off"\n' > "${f_target_dotted}/Cargo.toml"
  expect_fail "cargo-target-dotted-dep" main --check "$f_target_dotted"

  local f_target_parent="${TMPDIR_WORK}/target-parent"
  write_valid_fixture "$f_target_parent"
  printf '[target]\n\047cfg(unix)\047.dependencies.serde = "1.0"\n[profile.release]\nstrip = true\ncodegen-units = 2\nlto = "off"\n' > "${f_target_parent}/Cargo.toml"
  expect_fail "cargo-target-parent-dotted-dep" main --check "$f_target_parent"

  local f_root_target="${TMPDIR_WORK}/root-target"
  write_valid_fixture "$f_root_target"
  printf 'target = { "cfg(all())" = { dependencies = { serde = "1.0" } } }\n[profile.release]\nstrip = true\ncodegen-units = 2\nlto = "off"\n' > "${f_root_target}/Cargo.toml"
  expect_fail "cargo-root-target-inline-dep" main --check "$f_root_target"

  local f_qdot_rel="${TMPDIR_WORK}/qdot-rel"
  write_valid_fixture "$f_qdot_rel"
  printf '["profile.release"]\nstrip = true\ncodegen-units = 2\nlto = "off"\n' > "${f_qdot_rel}/Cargo.toml"
  expect_fail "cargo-quoted-dotted-profile-release" main --check "$f_qdot_rel"

  local f_uesc_dep="${TMPDIR_WORK}/uesc-dep"
  write_valid_fixture "$f_uesc_dep"
  printf '["\\u0064ependencies"]\nserde = "1.0"\n[profile.release]\nstrip = true\ncodegen-units = 2\nlto = "off"\n' > "${f_uesc_dep}/Cargo.toml"
  expect_fail "cargo-unicode-escape-dep" main --check "$f_uesc_dep"

  local f_rel_bo_dot="${TMPDIR_WORK}/rel-bo-dot"
  write_valid_fixture "$f_rel_bo_dot"
  printf '[profile.release]\nstrip = true\ncodegen-units = 2\nlto = "off"\nbuild-override.codegen-units = 1\n' > "${f_rel_bo_dot}/Cargo.toml"
  expect_fail "cargo-release-build-override-dotted" main --check "$f_rel_bo_dot"

  local f_rel_bo_inl="${TMPDIR_WORK}/rel-bo-inl"
  write_valid_fixture "$f_rel_bo_inl"
  printf '[profile.release]\nstrip = true\ncodegen-units = 2\nlto = "off"\nbuild-override = { codegen-units = 1 }\n' > "${f_rel_bo_inl}/Cargo.toml"
  expect_fail "cargo-release-build-override-inline" main --check "$f_rel_bo_inl"

  local f_dep_sub="${TMPDIR_WORK}/dep-sub"
  write_valid_fixture "$f_dep_sub"
  printf '[dependencies.ruchy-kernels]\npath = "crates/ruchy-kernels"\n[profile.release]\nstrip = true\ncodegen-units = 2\nlto = "off"\n' > "${f_dep_sub}/Cargo.toml"
  expect_fail "cargo-dep-subtable" main --check "$f_dep_sub"

  local f_bdep="${TMPDIR_WORK}/bdep"
  write_valid_fixture "$f_bdep"
  printf '[build-dependencies]\ncc = "1.0"\n[profile.release]\nstrip = true\ncodegen-units = 2\nlto = "off"\n' > "${f_bdep}/Cargo.toml"
  expect_fail "cargo-build-dependencies" main --check "$f_bdep"

  local f_tdep="${TMPDIR_WORK}/tdep"
  write_valid_fixture "$f_tdep"
  printf '[target.\047cfg(all())\047.dependencies]\nserde = "1.0"\n[profile.release]\nstrip = true\ncodegen-units = 2\nlto = "off"\n' > "${f_tdep}/Cargo.toml"
  expect_fail "cargo-target-dependencies" main --check "$f_tdep"

  local f_qdep="${TMPDIR_WORK}/qdep"
  write_valid_fixture "$f_qdep"
  printf '["dependencies"]\nserde = "1.0"\n[profile.release]\nstrip = true\ncodegen-units = 2\nlto = "off"\n' > "${f_qdep}/Cargo.toml"
  expect_fail "cargo-quoted-dependencies" main --check "$f_qdep"

  local f_sprel="${TMPDIR_WORK}/sprel"
  write_valid_fixture "$f_sprel"
  printf '[profile.release]\nstrip = true\ncodegen-units = 2\nlto = "off"\n[profile . release]\nlto = "fat"\n' > "${f_sprel}/Cargo.toml"
  expect_fail "cargo-spaced-duplicate-release" main --check "$f_sprel"

  local f_inline_dep="${TMPDIR_WORK}/inline-dep"
  write_valid_fixture "$f_inline_dep"
  printf 'dependencies = { serde = "1.0" }\n[profile.release]\nstrip = true\ncodegen-units = 2\nlto = "off"\n' > "${f_inline_dep}/Cargo.toml"
  expect_fail "cargo-root-inline-dependencies" main --check "$f_inline_dep"

  local f_inline_rel="${TMPDIR_WORK}/inline-rel"
  write_valid_fixture "$f_inline_rel"
  printf '[profile]\nrelease = { strip = false, codegen-units = 16, lto = "fat" }\n[profile.release]\nstrip = true\ncodegen-units = 2\nlto = "off"\n' > "${f_inline_rel}/Cargo.toml"
  expect_fail "cargo-profile-inline-release" main --check "$f_inline_rel"

  local f_ml_spoof="${TMPDIR_WORK}/ml-spoof"
  write_valid_fixture "$f_ml_spoof"
  printf '[package]\ndescription = """\n[profile.release]\nstrip = true\ncodegen-units = 2\nlto = "off"\n"""\n' > "${f_ml_spoof}/Cargo.toml"
  expect_fail "cargo-multiline-string-spoof" main --check "$f_ml_spoof"

  local f_bad_arr="${TMPDIR_WORK}/bad-arr"
  write_valid_fixture "$f_bad_arr"
  printf '[[a]] [[b]]\n[profile.release]\nstrip = true\ncodegen-units = 2\nlto = "off"\n' > "${f_bad_arr}/Cargo.toml"
  expect_fail "cargo-malformed-array-header" main --check "$f_bad_arr"

  local f_allow_dbl="${TMPDIR_WORK}/allow-dbl"
  write_valid_fixture "$f_allow_dbl"
  printf 'ruchy\nruchy--\n' > "${f_allow_dbl}/allowlist.txt"
  expect_fail "allowlist-double-hyphen" main --check "$f_allow_dbl"

  expect_fail "meas-ulp-over-wall" main --check-measurement 37.000000000000003 180.0
  expect_fail "meas-ulp-over-rss" main --check-measurement 30.0 204.80000000000001
  expect_pass "meas-exact-boundary-trailing-zeros" main --check-measurement 37.000000000000000 204.800000000000000

  # Dash-prefixed TMPDIR (make_work_dir) & relative dash-prefixed REPO_ROOT
  local dash_parent="${TMPDIR_WORK}/dash-parent"
  mkdir -p -- "${dash_parent}/-dash-tmp" "${dash_parent}/-dash-repo"
  write_valid_fixture "${dash_parent}/-dash-repo"
  expect_pass "dash-prefixed-tmpdir-and-repo" \
    run_in_dir_with_tmpdir "$dash_parent" "-dash-tmp" "$script_abs" --check -- -dash-repo
  expect_pass "dash-prefixed-tmpdir-make-work-dir" \
    probe_make_work_dir "$dash_parent" "-dash-tmp"

  # '='-containing relative REPO_ROOT (awk must not treat as var=val)
  local eq_parent="${TMPDIR_WORK}/eq-parent"
  mkdir -p -- "${eq_parent}/a=b"
  write_valid_fixture "${eq_parent}/a=b"
  expect_pass "equals-in-relative-repo-path" \
    run_in_dir_with_tmpdir "$eq_parent" "${TMPDIR:-/tmp}" "$script_abs" --check a=b

  # gawk and mawk compatibility (when available)
  if command -v gawk >/dev/null 2>&1; then
    expect_pass "gawk-check" env AWK=gawk "$script_abs" --check "$good"
    expect_pass "gawk-measurement" env AWK=gawk "$script_abs" --check-measurement 30.0 180.0
  fi
  if command -v mawk >/dev/null 2>&1; then
    expect_pass "mawk-check" env AWK=mawk "$script_abs" --check "$good"
    expect_pass "mawk-measurement" env AWK=mawk "$script_abs" --check-measurement 30.0 180.0
  fi

  printf 'verify-build-cost-r13: self-test OK (%d/%d assertions passed)\n' \
    "$SELF_TEST_PASS" "$SELF_TEST_TOTAL"
}

main() {
  if [ "$#" -lt 1 ]; then
    usage || return $?
  fi

  case "$1" in
    --self-test)
      shift
      if [ "$#" -ne 0 ]; then
        usage || return $?
      fi
      run_self_test
      ;;
    --check)
      shift
      if [ "$#" -gt 0 ] && [ "$1" = "--" ]; then
        shift
      fi
      if [ "$#" -gt 1 ]; then
        usage || return $?
      fi
      if [ "$#" -eq 0 ]; then
        check_repo "."
      else
        check_repo "$1"
      fi
      ;;
    --check-measurement)
      shift
      if [ "$#" -ne 2 ]; then
        usage || return $?
      fi
      check_measurement "$1" "$2"
      ;;
    -h|--help)
      usage || return $?
      ;;
    *)
      usage || return $?
      ;;
  esac
}

main "$@"
