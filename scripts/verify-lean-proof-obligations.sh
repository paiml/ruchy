#!/usr/bin/env bash
# Zero-Python, self-testing static verifier for Lean 4.37.1 proof obligations.
#
# Usage:
#   scripts/verify-lean-proof-obligations.sh --check [REPO_ROOT]
#   scripts/verify-lean-proof-obligations.sh --self-test
#   scripts/verify-lean-proof-obligations.sh --help

set -euo pipefail
export LC_ALL=C

AWK_BIN="${AWK_BIN:-awk}"
EXPECTED_LEAN_VERSION="4.37.1"
TMPDIR_WORK=""
SAFE_PATH=""

trap 'if [ -n "${TMPDIR_WORK:-}" ]; then chmod -R u+rwx -- "${TMPDIR_WORK:?}" 2>/dev/null || true; rm -rf -- "${TMPDIR_WORK:?}"; fi' EXIT

usage() {
    cat <<'EOF'
Usage:
  scripts/verify-lean-proof-obligations.sh --check [REPO_ROOT]
  scripts/verify-lean-proof-obligations.sh --self-test
  scripts/verify-lean-proof-obligations.sh --help

Options:
  --check [REPO_ROOT]  Verify lean/lean.pin and all .lean files under REPO_ROOT/lean
                       (defaults to current working directory ".").
  --self-test          Run exhaustive positive and negative lexer/pin self-tests.
  -h, --help           Show this help message.

Environment:
  AWK_BIN              AWK implementation to use (default: awk; tested with awk, gawk, mawk).
EOF
}

die() {
    printf 'ERROR: %s\n' "$1" >&2
    exit 1
}

# Prefix relative paths with ./ in-shell without command substitution.
make_safe_path() {
    local raw_path="$1"
    case "$raw_path" in
        /*|./*) SAFE_PATH="$raw_path" ;;
        *) SAFE_PATH="./$raw_path" ;;
    esac
}

# Validate that AWK_BIN is a single non-empty token with no newlines and is executable.
validate_awk_bin() {
    local newline=$'\n'
    if [ -z "${AWK_BIN}" ] || [[ "${AWK_BIN}" == *"${newline}"* ]]; then
        die "AWK_BIN must be a single-line command name or path"
    fi
    if ! command -v -- "${AWK_BIN}" >/dev/null 2>&1; then
        die "AWK_BIN not found: ${AWK_BIN}"
    fi
}

# Reject files containing literal NUL bytes (POSIX tr + wc, zero Python).
check_no_nul_bytes() {
    local target_path="$1"
    local display_path="$2"
    local nul_count=""
    make_safe_path "$target_path"
    nul_count="$(tr -cd '\000' < "$SAFE_PATH" | wc -c)"
    if [ "${nul_count#"${nul_count%%[![:space:]]*}"}" != "0" ]; then
        die "${display_path}: contains NUL byte"
    fi
}

# Step 1: Validate lean/lean.pin.
verify_lean_pin() {
    local repo_root="$1"
    local pin_path="${repo_root}/lean/lean.pin"

    make_safe_path "$pin_path"
    local safe_pin="$SAFE_PATH"

    if [ -L "$safe_pin" ]; then
        die "lean/lean.pin must not be a symlink: ${pin_path}"
    fi
    if [ ! -f "$safe_pin" ] || [ ! -r "$safe_pin" ]; then
        die "missing or unreadable lean/lean.pin at ${pin_path}"
    fi
    if [ ! -s "$safe_pin" ]; then
        die "lean/lean.pin is empty at ${pin_path}"
    fi

    check_no_nul_bytes "$pin_path" "lean/lean.pin" || return 1

    # shellcheck disable=SC2016
    PIN_PATH="$pin_path" EXPECTED_VER="$EXPECTED_LEAN_VERSION" "$AWK_BIN" '
        function fail(msg) {
            aborted = 1
            print "ERROR: " ENVIRON["PIN_PATH"] ": " msg > "/dev/stderr"
            exit 1
        }
        function check_sha256(target, sha, archive, expected_archive, lineno) {
            if (length(sha) != 64 || sha !~ /^[0-9a-f]+$/) {
                fail("line " lineno ": invalid 64-hex lowercase sha256 for " target)
            }
            if (archive != expected_archive) {
                fail("line " lineno ": expected exact archive name for " target ": " expected_archive " (got " archive ")")
            }
        }
        function decode_utf8_at(s, pos, slen,    b1, b2, b3, b4) {
            b1 = ord[substr(s, pos, 1)]
            if (b1 < 128) {
                dec_cp = b1
                dec_len = 1
                return 1
            }
            if (b1 >= 194 && b1 <= 223) {
                if (pos + 1 > slen) {
                    return 0
                }
                b2 = ord[substr(s, pos + 1, 1)]
                if (b2 < 128 || b2 > 191) {
                    return 0
                }
                dec_cp = (b1 - 192) * 64 + (b2 - 128)
                dec_len = 2
                return 1
            }
            if (b1 >= 224 && b1 <= 239) {
                if (pos + 2 > slen) {
                    return 0
                }
                b2 = ord[substr(s, pos + 1, 1)]
                b3 = ord[substr(s, pos + 2, 1)]
                if (b2 < 128 || b2 > 191 || b3 < 128 || b3 > 191) {
                    return 0
                }
                dec_cp = (b1 - 224) * 4096 + (b2 - 128) * 64 + (b3 - 128)
                if (dec_cp < 2048 || (dec_cp >= 55296 && dec_cp <= 57343)) {
                    return 0
                }
                dec_len = 3
                return 1
            }
            if (b1 >= 240 && b1 <= 244) {
                if (pos + 3 > slen) {
                    return 0
                }
                b2 = ord[substr(s, pos + 1, 1)]
                b3 = ord[substr(s, pos + 2, 1)]
                b4 = ord[substr(s, pos + 3, 1)]
                if (b2 < 128 || b2 > 191 || b3 < 128 || b3 > 191 || b4 < 128 || b4 > 191) {
                    return 0
                }
                dec_cp = (b1 - 240) * 262144 + (b2 - 128) * 4096 + (b3 - 128) * 64 + (b4 - 128)
                if (dec_cp < 65536 || dec_cp > 1114111) {
                    return 0
                }
                dec_len = 4
                return 1
            }
            return 0
        }
        function validate_utf8_line(s, lineno,    p, slen) {
            slen = length(s)
            p = 1
            while (p <= slen) {
                if (!decode_utf8_at(s, p, slen)) {
                    fail("line " lineno ": invalid UTF-8 byte sequence at column " p)
                }
                p += dec_len
            }
        }
        BEGIN {
            aborted = 0
            expected_ver = ENVIRON["EXPECTED_VER"]
            seen_name = 0
            seen_version = 0
            seen_x86 = 0
            seen_arm = 0
            non_empty = 0
            for (k = 1; k < 256; k++) {
                ord[sprintf("%c", k)] = k
            }
        }
        {
            if ($0 ~ /[\000-\010\013-\037\177]/) {
                fail("line " NR ": contains control character or CRLF")
            }
            validate_utf8_line($0, NR)
            line = $0
            if (line ~ /^[ \t]*$/ || line ~ /^[ \t]*#/) {
                next
            }
            non_empty++
            n = split(line, f, /[ \t]+/)
            if (f[1] == "name") {
                if (n != 2 || f[2] != "lean") {
                    fail("line " NR ": expected exact directive: name lean")
                }
                seen_name++
                if (seen_name > 1) {
                    fail("line " NR ": duplicate name directive")
                }
            } else if (f[1] == "version") {
                if (n != 2 || f[2] != expected_ver) {
                    fail("line " NR ": expected exact directive: version " expected_ver)
                }
                seen_version++
                if (seen_version > 1) {
                    fail("line " NR ": duplicate version directive")
                }
            } else if (f[1] == "x86_64-linux") {
                if (n != 3) {
                    fail("line " NR ": expected 3 fields for x86_64-linux")
                }
                check_sha256("x86_64-linux", f[2], f[3], "lean-" expected_ver "-linux.tar.zst", NR)
                seen_x86++
                if (seen_x86 > 1) {
                    fail("line " NR ": duplicate x86_64-linux directive")
                }
            } else if (f[1] == "aarch64-linux") {
                if (n != 3) {
                    fail("line " NR ": expected 3 fields for aarch64-linux")
                }
                check_sha256("aarch64-linux", f[2], f[3], "lean-" expected_ver "-linux_aarch64.tar.zst", NR)
                seen_arm++
                if (seen_arm > 1) {
                    fail("line " NR ": duplicate aarch64-linux directive")
                }
            } else {
                fail("line " NR ": unrecognized directive: " f[1])
            }
        }
        END {
            if (aborted) {
                exit 1
            }
            if (non_empty == 0) {
                fail("no directives found")
            }
            if (seen_name != 1) {
                fail("missing required directive: name lean")
            }
            if (seen_version != 1) {
                fail("missing required directive: version " expected_ver)
            }
            if (seen_x86 != 1) {
                fail("missing required target entry: x86_64-linux")
            }
            if (seen_arm != 1) {
                fail("missing required target entry: aarch64-linux")
            }
        }
    ' < "$safe_pin"
}

# Step 2: Character-level Lean 4 lexer over a single .lean file.
verify_lean_file() {
    local lean_path="$1"

    make_safe_path "$lean_path"
    local safe_file="$SAFE_PATH"

    if [ ! -f "$safe_file" ] || [ ! -r "$safe_file" ]; then
        die "unreadable .lean file: ${lean_path}"
    fi

    check_no_nul_bytes "$lean_path" "$lean_path" || return 1

    # shellcheck disable=SC2016
    LEAN_FILE="$lean_path" "$AWK_BIN" '
        function fail(msg) {
            aborted = 1
            print "ERROR: " ENVIRON["LEAN_FILE"] ": " msg > "/dev/stderr"
            exit 1
        }
        function check_ident_token(t, is_prefixed, lineno) {
            if (t == "") {
                return
            }
            if (t == "sorry" || t == "admit" || t == "axiom" || t == "sorryAx" || t == "interpolatedStr" || t == "dbg_trace" || t == "println!" || t == "m!" || t == "syntax" || t == "notation" || t == "prefix" || t == "infix" || t == "infixl" || t == "infixr" || t == "postfix" || t == "builtin_syntax" || t == "builtin_notation" || t == "builtin_prefix" || t == "builtin_infix" || t == "builtin_infixl" || t == "builtin_infixr" || t == "builtin_postfix" || t == "builtin_macro" || t == "builtin_elab" || t == "throwErrorAt" || t == "throwNamedError" || t == "throwNamedErrorAt" || t == "logInfo" || t == "logInfoAt" || t == "logWarning" || t == "logWarningAt" || t == "logNamedWarning" || t == "logNamedWarningAt" || t == "logError" || t == "logErrorAt" || t == "logNamedError" || t == "logNamedErrorAt" || t == "trace") {
                fail("line " lineno ": forbidden token `" t "` outside comments/strings")
            }
            if (after_import) {
                if (t == "Mathlib") {
                    fail("line " lineno ": forbidden Mathlib import")
                }
                if (t == "all" || t == "public" || t == "meta") {
                    return
                }
                after_import = 0
                return
            }
            if (t == "import") {
                after_import = 1
            } else if (!is_prefixed && attr_depth == 0 && !in_macro_header && (t == "macro" || t == "elab")) {
                in_macro_header = 1
                macro_paren_depth = 0
            } else if (!is_prefixed && !in_macro_header && t == "throwError") {
                pending_interp = 1
                pending_throw_interp = 1
            }
        }
        function flush_tok(lineno,    t, p) {
            if (tok != "") {
                t = tok
                p = tok_after_prefix
                tok = ""
                tok_after_prefix = 0
                check_ident_token(t, p, lineno)
            }
        }
        function is_unicode_id_start(cp) {
            # Strictly aligned with Lean 4.37.1 Lean.isLetterLike (src/Lean/Data/Name.lean)
            if (cp >= 192 && cp <= 255 && cp != 215 && cp != 247) {
                return 1
            }
            if (cp >= 256 && cp <= 591) {
                return 1
            }
            if (cp >= 913 && cp <= 937 && cp != 928 && cp != 931) {
                return 1
            }
            if (cp >= 945 && cp <= 969 && cp != 955) {
                return 1
            }
            if (cp >= 970 && cp <= 1019) {
                return 1
            }
            if (cp >= 1024 && cp <= 1279) {
                return 1
            }
            if (cp >= 7680 && cp <= 7935) {
                return 1
            }
            if (cp >= 7936 && cp <= 8190) {
                return 1
            }
            if (cp == 8319) {
                return 1
            }
            if (cp >= 8448 && cp <= 8527) {
                return 1
            }
            if (cp >= 119964 && cp <= 120223) {
                return 1
            }
            return 0
        }
        function is_unicode_id_rest(cp) {
            if (is_unicode_id_start(cp)) {
                return 1
            }
            # Strictly aligned with Lean 4.37.1 Lean.isSubScriptAlnum (excludes U+208A..U+208F)
            if ((cp >= 8320 && cp <= 8329) || (cp >= 8336 && cp <= 8348)) {
                return 1
            }
            if (cp >= 7522 && cp <= 7530) {
                return 1
            }
            if (cp == 11388) {
                return 1
            }
            return 0
        }
        function decode_utf8_at(s, pos, slen,    b1, b2, b3, b4) {
            b1 = ord[substr(s, pos, 1)]
            if (b1 < 128) {
                dec_cp = b1
                dec_len = 1
                return 1
            }
            if (b1 >= 194 && b1 <= 223) {
                if (pos + 1 > slen) {
                    return 0
                }
                b2 = ord[substr(s, pos + 1, 1)]
                if (b2 < 128 || b2 > 191) {
                    return 0
                }
                dec_cp = (b1 - 192) * 64 + (b2 - 128)
                dec_len = 2
                return 1
            }
            if (b1 >= 224 && b1 <= 239) {
                if (pos + 2 > slen) {
                    return 0
                }
                b2 = ord[substr(s, pos + 1, 1)]
                b3 = ord[substr(s, pos + 2, 1)]
                if (b2 < 128 || b2 > 191 || b3 < 128 || b3 > 191) {
                    return 0
                }
                dec_cp = (b1 - 224) * 4096 + (b2 - 128) * 64 + (b3 - 128)
                if (dec_cp < 2048 || (dec_cp >= 55296 && dec_cp <= 57343)) {
                    return 0
                }
                dec_len = 3
                return 1
            }
            if (b1 >= 240 && b1 <= 244) {
                if (pos + 3 > slen) {
                    return 0
                }
                b2 = ord[substr(s, pos + 1, 1)]
                b3 = ord[substr(s, pos + 2, 1)]
                b4 = ord[substr(s, pos + 3, 1)]
                if (b2 < 128 || b2 > 191 || b3 < 128 || b3 > 191 || b4 < 128 || b4 > 191) {
                    return 0
                }
                dec_cp = (b1 - 240) * 262144 + (b2 - 128) * 4096 + (b3 - 128) * 64 + (b4 - 128)
                if (dec_cp < 65536 || dec_cp > 1114111) {
                    return 0
                }
                dec_len = 4
                return 1
            }
            return 0
        }
        function validate_utf8_line(s, lineno,    p, slen) {
            slen = length(s)
            p = 1
            while (p <= slen) {
                if (!decode_utf8_at(s, p, slen)) {
                    fail("line " lineno ": invalid UTF-8 byte sequence at column " p)
                }
                p += dec_len
            }
        }
        function next_is_id_rest(s, pos, slen,    nc) {
            if (pos > slen) {
                return 0
            }
            nc = substr(s, pos, 1)
            if (nc ~ /^[A-Za-z0-9_?!'\'']$/) {
                return 1
            }
            if (ord[nc] >= 128) {
                if (decode_utf8_at(s, pos, slen) && is_unicode_id_rest(dec_cp)) {
                    return 1
                }
            }
            return 0
        }
        BEGIN {
            aborted = 0
            # state: 0=NORMAL, 1=STRING, 3=GUILLEMET, 4=RAW_STRING, 5=INTERP_STRING
            state = 0
            comment_depth = 0
            after_import = 0
            after_prefix = 0
            tok_after_prefix = 0
            pending_interp = 0
            pending_throw_interp = 0
            in_macro_header = 0
            macro_paren_depth = 0
            attr_depth = 0
            raw_hashes = 0
            interp_depth = 0
            tok = ""
            str_buf = ""
            guil_tok = ""
            guil_open = "\302\253"
            guil_close = "\302\273"

            for (k = 1; k < 256; k++) {
                ord[sprintf("%c", k)] = k
            }
        }
        {
            if ($0 ~ /[\000-\010\013-\037\177]/) {
                fail("line " NR ": contains control character or CRLF")
            }
            line = $0
            validate_utf8_line(line, NR)
            len = length(line)
            i = 1
            while (i <= len) {
                ch = substr(line, i, 1)
                two = (i < len) ? substr(line, i, 2) : ""
                three = (i + 1 < len) ? substr(line, i, 3) : ""

                if (comment_depth > 0) {
                    if (two == "/-") {
                        comment_depth++
                        i += 2
                    } else if (two == "-/") {
                        comment_depth--
                        i += 2
                    } else {
                        i++
                    }
                    continue
                }

                if (state == 1) {
                    # Inside string literal "..."
                    if (ch == "\\") {
                        if (i < len) {
                            if (in_macro_header) {
                                str_buf = str_buf substr(line, i, 2)
                            }
                            i += 2
                        } else {
                            i++
                        }
                    } else if (ch == "\"") {
                        if (in_macro_header && str_buf !~ /^[A-Za-z_][A-Za-z0-9_]*$/) {
                            fail("line " NR ": unsafe custom token atom in macro/elab header: `" str_buf "`")
                        }
                        str_buf = ""
                        state = 0
                        i++
                    } else {
                        if (in_macro_header) {
                            str_buf = str_buf ch
                        }
                        i++
                    }
                    continue
                }

                if (state == 3) {
                    # Inside guillemet identifier «...»
                    if (two == guil_close) {
                        if (guil_tok == "sorryAx" || guil_tok == "interpolatedStr" || guil_tok == "dbg_trace" || guil_tok == "println!" || guil_tok == "m!" || guil_tok == "syntax" || guil_tok == "notation" || guil_tok == "prefix" || guil_tok == "infix" || guil_tok == "infixl" || guil_tok == "infixr" || guil_tok == "postfix" || guil_tok == "builtin_syntax" || guil_tok == "builtin_notation" || guil_tok == "builtin_prefix" || guil_tok == "builtin_infix" || guil_tok == "builtin_infixl" || guil_tok == "builtin_infixr" || guil_tok == "builtin_postfix" || guil_tok == "builtin_macro" || guil_tok == "builtin_elab" || guil_tok == "throwErrorAt" || guil_tok == "throwNamedError" || guil_tok == "throwNamedErrorAt" || guil_tok == "logInfo" || guil_tok == "logInfoAt" || guil_tok == "logWarning" || guil_tok == "logWarningAt" || guil_tok == "logNamedWarning" || guil_tok == "logNamedWarningAt" || guil_tok == "logError" || guil_tok == "logErrorAt" || guil_tok == "logNamedError" || guil_tok == "logNamedErrorAt" || guil_tok == "trace") {
                            fail("line " NR ": forbidden token `«" guil_tok "»` outside comments/strings")
                        }
                        if (after_import) {
                            if (guil_tok == "Mathlib") {
                                fail("line " NR ": forbidden Mathlib import")
                            }
                            after_import = 0
                        }
                        guil_tok = ""
                        state = 0
                        i += 2
                    } else {
                        guil_tok = guil_tok ch
                        i++
                    }
                    continue
                }

                if (state == 4) {
                    # Inside raw string literal r#"..."# (backslashes are literal)
                    if (ch == "\"") {
                        matched_hashes = 0
                        while (matched_hashes < raw_hashes && (i + 1 + matched_hashes) <= len && substr(line, i + 1 + matched_hashes, 1) == "#") {
                            matched_hashes++
                        }
                        if (matched_hashes == raw_hashes) {
                            state = 0
                            i += 1 + raw_hashes
                            continue
                        }
                    }
                    i++
                    continue
                }

                if (state == 5) {
                    # Inside interpolated string literal s!"...{expr}..."
                    if (ch == "\\") {
                        if (i < len) {
                            i += 2
                        } else {
                            i++
                        }
                    } else if (ch == "{") {
                        interp_brace[interp_depth] = 1
                        state = 0
                        i++
                    } else if (ch == "\"") {
                        interp_depth--
                        state = 0
                        i++
                    } else {
                        i++
                    }
                    continue
                }

                # state == 0 (NORMAL)
                if (two == "@[") {
                    flush_tok(NR)
                    attr_depth++
                    after_prefix = 0
                    after_import = 0
                    pending_interp = 0
                    pending_throw_interp = 0
                    i += 2
                    continue
                }
                if (ch == "[" && attr_depth > 0) {
                    flush_tok(NR)
                    attr_depth++
                    after_prefix = 0
                    after_import = 0
                    pending_interp = 0
                    pending_throw_interp = 0
                    i++
                    continue
                }
                if (ch == "]" && attr_depth > 0) {
                    flush_tok(NR)
                    attr_depth--
                    after_prefix = 0
                    after_import = 0
                    pending_interp = 0
                    pending_throw_interp = 0
                    i++
                    continue
                }
                if (ch == "(" || ch == ")" || two == "=>" || two == ":=") {
                    flush_tok(NR)
                }
                if (in_macro_header) {
                    if (ch == "(") {
                        flush_tok(NR)
                        macro_paren_depth++
                        after_prefix = 0
                        after_import = 0
                        pending_interp = 0
                        pending_throw_interp = 0
                        i++
                        continue
                    }
                    if (ch == ")" && macro_paren_depth > 0) {
                        flush_tok(NR)
                        macro_paren_depth--
                        after_prefix = 0
                        after_import = 0
                        pending_interp = 0
                        pending_throw_interp = 0
                        i++
                        continue
                    }
                    if (macro_paren_depth == 0 && (two == "=>" || two == ":=")) {
                        flush_tok(NR)
                        in_macro_header = 0
                        macro_paren_depth = 0
                        after_prefix = 0
                        after_import = 0
                        pending_interp = 0
                        pending_throw_interp = 0
                        i += 2
                        continue
                    }
                }
                if (ch == ".") {
                    if (two == "..") {
                        # Multi-dot symbol (.., ...) is a token, never a field/leading dot prefix
                        flush_tok(NR)
                        while (i <= len && substr(line, i, 1) == ".") {
                            i++
                        }
                        after_prefix = 0
                        after_import = 0
                        pending_interp = 0
                        pending_throw_interp = 0
                        continue
                    }
                    # Single '.' in Lean 4 Init is always leading-dot or field projection
                    flush_tok(NR)
                    after_prefix = 1
                    after_import = 0
                    pending_interp = 0
                    pending_throw_interp = 0
                    i++
                    continue
                }
                if (ch == "`") {
                    # Backtick (` / ``) in Lean 4 Init is always a name/quotation prefix
                    flush_tok(NR)
                    after_prefix = 1
                    after_import = 0
                    pending_interp = 0
                    pending_throw_interp = 0
                    i++
                    continue
                }
                if (ch == "!" && !tok_after_prefix && !in_macro_header && !next_is_id_rest(line, i + 1, len) && (tok == "s" || tok == "f")) {
                    # Lean 4 Init interpolated string prefix (s!, f!); may be followed by
                    # whitespace, newlines, or comments before opening double-quote
                    flush_tok(NR)
                    after_import = 0
                    after_prefix = 0
                    pending_interp = 1
                    pending_throw_interp = 0
                    i++
                    continue
                }
                if (!tok_after_prefix && tok == "r" && ch == "\"") {
                    # Lean 4 zero-hash raw string literal r"..." (backslashes are literal)
                    if (in_macro_header) {
                        fail("line " NR ": raw string atom not permitted in macro/elab header")
                    }
                    if (interp_depth > 0 && interp_is_throw[interp_depth]) {
                        fail("line " NR ": string literal not permitted inside throwError interpolation")
                    }
                    tok = ""
                    tok_after_prefix = 0
                    after_import = 0
                    after_prefix = 0
                    pending_interp = 0
                    pending_throw_interp = 0
                    raw_hashes = 0
                    state = 4
                    i++
                    continue
                }
                if (!tok_after_prefix && tok == "r" && ch == "#") {
                    # Lean 4 raw string literal r#"..."# (one or more #)
                    h_cnt = 0
                    while ((i + h_cnt) <= len && substr(line, i + h_cnt, 1) == "#") {
                        h_cnt++
                    }
                    if ((i + h_cnt) <= len && substr(line, i + h_cnt, 1) == "\"") {
                        if (in_macro_header) {
                            fail("line " NR ": raw string atom not permitted in macro/elab header")
                        }
                        if (interp_depth > 0 && interp_is_throw[interp_depth]) {
                            fail("line " NR ": string literal not permitted inside throwError interpolation")
                        }
                        tok = ""
                        tok_after_prefix = 0
                        after_import = 0
                        after_prefix = 0
                        pending_interp = 0
                        pending_throw_interp = 0
                        raw_hashes = h_cnt
                        state = 4
                        i += h_cnt + 1
                        continue
                    }
                }
                if (two == "--") {
                    if (interp_depth > 0 && interp_is_throw[interp_depth]) {
                        fail("line " NR ": line comment not permitted inside throwError interpolation")
                    }
                    flush_tok(NR)
                    after_prefix = 0
                    break
                }
                if (three == "/--" || three == "/-!") {
                    # Lean 4 3-char doc-comment opener so /--/ does not close itself
                    if (interp_depth > 0 && interp_is_throw[interp_depth]) {
                        fail("line " NR ": doc comment not permitted inside throwError interpolation")
                    }
                    flush_tok(NR)
                    after_prefix = 0
                    comment_depth = 1
                    i += 3
                    continue
                }
                if (two == "/-") {
                    if (interp_depth > 0 && interp_is_throw[interp_depth]) {
                        fail("line " NR ": block comment not permitted inside throwError interpolation")
                    }
                    flush_tok(NR)
                    after_prefix = 0
                    comment_depth = 1
                    i += 2
                    continue
                }
                if (two == guil_open) {
                    if (interp_depth > 0 && interp_is_throw[interp_depth]) {
                        fail("line " NR ": guillemet identifier not permitted inside throwError interpolation")
                    }
                    flush_tok(NR)
                    after_prefix = 0
                    pending_interp = 0
                    pending_throw_interp = 0
                    state = 3
                    guil_tok = ""
                    i += 2
                    continue
                }
                if (ch == "\"") {
                    flush_tok(NR)
                    after_import = 0
                    after_prefix = 0
                    if (interp_depth > 0 && interp_is_throw[interp_depth]) {
                        fail("line " NR ": string literal not permitted inside throwError interpolation")
                    }
                    if (in_macro_header && pending_interp) {
                        fail("line " NR ": interpolated string not permitted in macro/elab header")
                    }
                    if (pending_interp) {
                        pending_interp = 0
                        interp_depth++
                        interp_brace[interp_depth] = 0
                        interp_is_throw[interp_depth] = pending_throw_interp
                        pending_throw_interp = 0
                        state = 5
                    } else {
                        pending_throw_interp = 0
                        str_buf = ""
                        state = 1
                    }
                    i++
                    continue
                }
                if (ch == "'\''") {
                    pending_interp = 0
                    pending_throw_interp = 0
                    after_prefix = 0
                    if (tok != "") {
                        # Prime continuation inside an identifier (e.g. x'\'', α'\'', x₁'\'')
                        tok = tok ch
                        i++
                        continue
                    }
                    if (interp_depth > 0 && interp_is_throw[interp_depth]) {
                        fail("line " NR ": char literal not permitted inside throwError interpolation")
                    }
                    after_import = 0
                    if (two == "'\'''\''") {
                        # Lean 4: consecutive quotes ('\'''\'', '\'''\'''\'') are never char literals
                        while (i <= len && substr(line, i, 1) == "'\''") {
                            i++
                        }
                        continue
                    }
                    # Finite Lean 4 char literal grammar: '\''c'\'', '\''\esc'\'', '\''\xHH'\'', '\''\uHHHH'\''
                    i++
                    if (i > len) {
                        fail("line " NR ": unterminated char literal")
                    }
                    c_ch = substr(line, i, 1)
                    if (c_ch == "\\") {
                        i++
                        if (i > len) {
                            fail("line " NR ": unterminated escape in char literal")
                        }
                        e_ch = substr(line, i, 1)
                        if (e_ch == "x") {
                            if (i + 2 > len || substr(line, i + 1, 2) !~ /^[0-9A-Fa-f][0-9A-Fa-f]$/) {
                                fail("line " NR ": invalid hex escape in char literal")
                            }
                            i += 3
                        } else if (e_ch == "u") {
                            if (i + 4 > len || substr(line, i + 1, 4) !~ /^[0-9A-Fa-f][0-9A-Fa-f][0-9A-Fa-f][0-9A-Fa-f]$/) {
                                fail("line " NR ": invalid unicode escape in char literal")
                            }
                            i += 5
                        } else {
                            i++
                        }
                    } else {
                        decode_utf8_at(line, i, len)
                        i += dec_len
                    }
                    if (i > len || substr(line, i, 1) != "'\''") {
                        fail("line " NR ": invalid or unterminated char literal")
                    }
                    i++
                    continue
                }
                if (interp_depth > 0) {
                    if (ch == "{") {
                        if (interp_is_throw[interp_depth]) {
                            fail("line " NR ": nested brace not permitted inside throwError interpolation")
                        }
                        flush_tok(NR)
                        after_import = 0
                        after_prefix = 0
                        pending_interp = 0
                        pending_throw_interp = 0
                        interp_brace[interp_depth]++
                        i++
                        continue
                    }
                    if (ch == "}") {
                        flush_tok(NR)
                        after_import = 0
                        after_prefix = 0
                        pending_interp = 0
                        pending_throw_interp = 0
                        if (interp_brace[interp_depth] == 1) {
                            interp_brace[interp_depth] = 0
                            state = 5
                        } else {
                            interp_brace[interp_depth]--
                        }
                        i++
                        continue
                    }
                }
                if (tok == "" && ch ~ /^[0-9]$/) {
                    # Lean 4 numeric literal (0x/0b/0o radix or decimal with optional .frac and exponent)
                    after_import = 0
                    after_prefix = 0
                    pending_interp = 0
                    pending_throw_interp = 0
                    if (ch == "0" && i < len) {
                        nch = substr(line, i + 1, 1)
                        if (nch == "x" || nch == "X") {
                            i += 2
                            while (i <= len) {
                                dch = substr(line, i, 1)
                                if (dch ~ /^[0-9A-Fa-f]$/) {
                                    i++
                                } else if (dch == "_" && i < len && substr(line, i + 1, 1) ~ /^[0-9A-Fa-f]$/) {
                                    i += 2
                                } else {
                                    break
                                }
                            }
                            continue
                        }
                        if (nch == "b" || nch == "B") {
                            i += 2
                            while (i <= len) {
                                dch = substr(line, i, 1)
                                if (dch ~ /^[01]$/) {
                                    i++
                                } else if (dch == "_" && i < len && substr(line, i + 1, 1) ~ /^[01]$/) {
                                    i += 2
                                } else {
                                    break
                                }
                            }
                            continue
                        }
                        if (nch == "o" || nch == "O") {
                            i += 2
                            while (i <= len) {
                                dch = substr(line, i, 1)
                                if (dch ~ /^[0-7]$/) {
                                    i++
                                } else if (dch == "_" && i < len && substr(line, i + 1, 1) ~ /^[0-7]$/) {
                                    i += 2
                                } else {
                                    break
                                }
                            }
                            continue
                        }
                    }
                    i++
                    while (i <= len) {
                        dch = substr(line, i, 1)
                        if (dch ~ /^[0-9]$/) {
                            i++
                        } else if (dch == "_" && i < len && substr(line, i + 1, 1) ~ /^[0-9]$/) {
                            i += 2
                        } else {
                            break
                        }
                    }
                    if (i < len && substr(line, i, 1) == "." && substr(line, i + 1, 1) ~ /^[0-9]$/) {
                        i += 2
                        while (i <= len) {
                            dch = substr(line, i, 1)
                            if (dch ~ /^[0-9]$/) {
                                i++
                            } else if (dch == "_" && i < len && substr(line, i + 1, 1) ~ /^[0-9]$/) {
                                i += 2
                            } else {
                                break
                            }
                        }
                    }
                    if (i <= len && substr(line, i, 1) ~ /^[eE]$/) {
                        ep = i + 1
                        if (ep <= len && substr(line, ep, 1) ~ /^[+-]$/) {
                            ep++
                        }
                        if (ep <= len && substr(line, ep, 1) ~ /^[0-9]$/) {
                            i = ep + 1
                            while (i <= len) {
                                dch = substr(line, i, 1)
                                if (dch ~ /^[0-9]$/) {
                                    i++
                                } else if (dch == "_" && i < len && substr(line, i + 1, 1) ~ /^[0-9]$/) {
                                    i += 2
                                } else {
                                    break
                                }
                            }
                        }
                    }
                    continue
                }
                b1 = ord[ch]
                if (b1 >= 128) {
                    pending_interp = 0
                    pending_throw_interp = 0
                    decode_utf8_at(line, i, len)
                    if (tok == "" && is_unicode_id_start(dec_cp)) {
                        tok_after_prefix = after_prefix
                        after_prefix = 0
                        tok = substr(line, i, dec_len)
                    } else if (tok != "" && is_unicode_id_rest(dec_cp)) {
                        tok = tok substr(line, i, dec_len)
                    } else {
                        flush_tok(NR)
                        after_import = 0
                        after_prefix = 0
                    }
                    i += dec_len
                    continue
                }
                if (tok == "") {
                    if (ch ~ /^[A-Za-z_]$/) {
                        pending_interp = 0
                        pending_throw_interp = 0
                        tok_after_prefix = after_prefix
                        after_prefix = 0
                        tok = ch
                        i++
                        continue
                    }
                } else {
                    if (ch ~ /^[A-Za-z0-9_?!]$/) {
                        tok = tok ch
                        i++
                        continue
                    }
                    flush_tok(NR)
                }

                after_prefix = 0
                if (ch != " " && ch != "\t") {
                    after_import = 0
                    pending_interp = 0
                    pending_throw_interp = 0
                }
                i++
            }

            if (state == 1 && in_macro_header) {
                fail("line " NR ": multi-line string atom not permitted in macro/elab header")
            }
            if (state == 0 && comment_depth == 0 && interp_depth > 0 && interp_is_throw[interp_depth]) {
                fail("line " NR ": multi-line expression not permitted inside throwError interpolation")
            }
            if (state == 0 && comment_depth == 0) {
                flush_tok(NR)
                after_prefix = 0
            }
        }
        END {
            if (aborted) {
                exit 1
            }
            if (comment_depth > 0) {
                fail("unterminated block comment at EOF")
            }
            if (state == 1) {
                fail("unterminated string literal at EOF")
            }
            if (state == 3) {
                fail("unterminated guillemet identifier at EOF")
            }
            if (state == 4) {
                fail("unterminated raw string literal at EOF")
            }
            if (state == 5 || interp_depth > 0) {
                fail("unterminated interpolated string literal at EOF")
            }
            flush_tok(NR)
        }
    ' < "$safe_file"
}

run_check() {
    local repo_root="$1"
    local lean_dir="${repo_root}/lean"
    local count=0
    local lean_file=""
    local symlink_path=""
    local find_pid=""

    make_safe_path "$repo_root"
    if [ ! -d "$SAFE_PATH" ]; then
        die "repository root directory does not exist: ${repo_root}"
    fi

    make_safe_path "$lean_dir"
    local safe_lean_dir="$SAFE_PATH"
    if [ -L "$safe_lean_dir" ]; then
        die "lean/ directory must not be a symlink: ${lean_dir}"
    fi
    if [ ! -d "$safe_lean_dir" ]; then
        die "lean/ directory does not exist: ${lean_dir}"
    fi

    verify_lean_pin "$repo_root" || return 1

    # Fail closed if any symlink exists under lean/ or if find fails.
    exec 3< <(find "$safe_lean_dir" -type l -print0)
    find_pid=$!
    if IFS= read -r -d '' symlink_path <&3; then
        exec 3<&-
        wait "$find_pid" 2>/dev/null || true
        die "symlink not permitted under lean/: ${symlink_path}"
    fi
    exec 3<&-
    if ! wait "$find_pid"; then
        die "find failed while checking symlinks under ${lean_dir}"
    fi

    # Traverse all .lean files and propagate find failures.
    exec 3< <(find "$safe_lean_dir" -type f -name '*.lean' -print0)
    find_pid=$!
    while IFS= read -r -d '' lean_file <&3; do
        if ! verify_lean_file "$lean_file"; then
            exec 3<&-
            wait "$find_pid" 2>/dev/null || true
            return 1
        fi
        count=$((count + 1))
    done
    exec 3<&-
    if ! wait "$find_pid"; then
        die "find failed while traversing ${lean_dir}"
    fi

    if [ "$count" -lt 1 ]; then
        die "anti-vacuity failure: found 0 .lean files under ${lean_dir}"
    fi

    printf 'PASS: lean/lean.pin (version %s) and %d .lean files verified (0 sorry, 0 sorryAx, 0 admit, 0 axiom, 0 Mathlib imports)\n' \
        "$EXPECTED_LEAN_VERSION" "$count"
}

# --- Self-test helpers ---

write_valid_pin() {
    local repo_dir="$1"
    mkdir -p -- "${repo_dir}/lean"
    cat > "${repo_dir}/lean/lean.pin" <<'EOF'
# Pinned Lean 4.37.1 toolchain for self-test fixture.
name lean
version 4.37.1
x86_64-linux dd354d8f12414de3ca9c53290c70c38f4272bd6d6c9b659da24fd3438873bea1 lean-4.37.1-linux.tar.zst
aarch64-linux 58a922df91f3ffb084639f0cacc2cf370716c520a41d26c2a4da7e22fc31078f lean-4.37.1-linux_aarch64.tar.zst
EOF
}

write_valid_lean() {
    local repo_dir="$1"
    local rel_name="${2:-ok.lean}"
    mkdir -p -- "${repo_dir}/lean"
    cat > "${repo_dir}/lean/${rel_name}" <<'EOF'
-- Comments may mention sorry, sorryAx, admit, axiom, and import Mathlib.
/-!
Nested block comment mentioning sorry and axiom:
/- inner block comment with admit and import Mathlib -/
Still inside outer block comment: sorry
-/
theorem t (x' α' x₁' : Nat) : x' = x' := by
  rfl

def αsorry : Nat := 0
def s : String := "sorry admit axiom sorryAx import Mathlib /-"
def rs : String := r#"\"#
def rs0 : String := r"\"
def is1 (xs : List String) : String := s!"({", ".intercalate (xs.toList.map id)})"
def ps : Nat := panic!"unexpected { in input"
def nums : Nat := 0x1a_2b + 0b10_01 + 0o7_7 + 1_000
@[macro mySyntax] def myMacro : Nat := 0
def attrMsg : String := "hello world"
def te (x : Nat) : Nat := throwError "plain message"
def te2 (x : Nat) : Nat := throwError "val {x}"
def primed (a?' a!' s!' ḁ' xⱼ' ⁿ' : Nat) : Nat := a?' + a!' + s!' + ḁ' + xⱼ' + ⁿ'
def c1 : Char := '"'
def c2 : Char := '\''
def «sorry» : Nat := 1
#print axioms t
EOF
}

run_self_test() {
    local passed=0
    local total=0
    local case_idx=0
    local script_self="$0"

    make_safe_path "$script_self"
    script_self="$(cd -- "$(dirname -- "$SAFE_PATH")" && pwd)/$(basename -- "$SAFE_PATH")"

    make_safe_path "${TMPDIR:-/tmp}"
    TMPDIR_WORK="$(mktemp -d -- "${SAFE_PATH}/verify-lean-self-test.XXXXXX")"

    assert_pass() {
        local label="$1"
        local fixture_dir="$2"
        total=$((total + 1))
        if AWK_BIN="$AWK_BIN" bash "$script_self" --check "$fixture_dir" >/dev/null 2>&1; then
            passed=$((passed + 1))
        else
            die "self-test FAILED (expected PASS): ${label}"
        fi
    }

    assert_fail() {
        local label="$1"
        local fixture_dir="$2"
        total=$((total + 1))
        if AWK_BIN="$AWK_BIN" bash "$script_self" --check "$fixture_dir" >/dev/null 2>&1; then
            die "self-test FAILED (expected FAIL, got PASS): ${label}"
        else
            passed=$((passed + 1))
        fi
    }

    make_case_dir() {
        case_idx=$((case_idx + 1))
        CASE_DIR="${TMPDIR_WORK}/case_${case_idx}"
        mkdir -p -- "$CASE_DIR"
    }

    # 1. Positive test: comments, nested comments, strings, raw strings, interpolated strings,
    #    chars, ASCII/Unicode primed idents, guillemets, #print axioms
    make_case_dir
    write_valid_pin "$CASE_DIR"
    write_valid_lean "$CASE_DIR"
    assert_pass "valid pin + comments/strings/raw/interp/chars/primed-idents/guillemets" "$CASE_DIR"

    # 2. Bare sorry
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'theorem t : True := by\n  sorry\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "bare sorry" "$CASE_DIR"

    # 3. Bare admit
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'theorem t : True := by\n  admit\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "bare admit" "$CASE_DIR"

    # 4. Direct sorryAx and guillemet «sorryAx»
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'theorem evil : False := sorryAx False false\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "direct sorryAx" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'theorem evil : False := «sorryAx» False false\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "guillemet «sorryAx»" "$CASE_DIR"

    # 5. Bare axiom foo
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'axiom foo : False\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "bare axiom foo" "$CASE_DIR"

    # 6. Multi-line axiom\n  foo
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'axiom\n  foo : False\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "multi-line axiom" "$CASE_DIR"

    # 7. axiom«foo» (no whitespace before guillemet)
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'axiom«foo» : False\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "axiom followed immediately by guillemet" "$CASE_DIR"

    # 8. @[simp] axiom foo
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf '@[simp] axiom foo : False\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "attributed @[simp] axiom" "$CASE_DIR"

    # 9. private axiom foo
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'private axiom foo : False\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "private axiom" "$CASE_DIR"

    # 10. public axiom foo
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'public axiom foo : False\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "public axiom" "$CASE_DIR"

    # 11. meta axiom foo
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'meta axiom foo : False\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "meta axiom" "$CASE_DIR"

    # 12. noncomputable axiom foo
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'noncomputable axiom foo : False\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "noncomputable axiom" "$CASE_DIR"

    # 13. import Mathlib
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'import Mathlib\ntheorem t : True := trivial\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "import Mathlib" "$CASE_DIR"

    # 14. Multi-line import\n  Mathlib.Data.Nat.Basic
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'import\n  Mathlib.Data.Nat.Basic\ntheorem t : True := trivial\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "multi-line import Mathlib.Data.Nat.Basic" "$CASE_DIR"

    # 15. import with modifier (import all Mathlib)
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'import all Mathlib.Data.Nat.Basic\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "import all Mathlib" "$CASE_DIR"

    # 16. import «Mathlib»
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'import «Mathlib»\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "import guillemet Mathlib" "$CASE_DIR"

    # 17. import with intervening block/line comment before Mathlib
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'import /- comment -/ Mathlib.Data.Nat.Basic\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "import with block comment before Mathlib" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'import -- comment\n  Mathlib.Data.Nat.Basic\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "import with line comment before Mathlib" "$CASE_DIR"

    # 18. Raw string literal bypasses: r#"\"# and zero-hash r"\"
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def s := r#"\\"#\ntheorem t : False := by sorry -- "\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "raw string literal backslash bypass followed by sorry" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def s : String := r"\\"\naxiom evil : False\n-- "\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "zero-hash raw string r\"\\\" bypass followed by axiom" "$CASE_DIR"

    # 19. Interpolated string bypasses (direct, nested-quote, and comment desync)
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def bad : String := s!"{(sorry : Nat)}"\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "interpolated string direct sorry" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def bad (xs : List String) : String := s!"({", ".intercalate (by sorry)})"\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "interpolated string nested-quote sorry" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def trick : String := s!"{"/-"}"\naxiom evil : False\n-- -/\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "interpolated string comment-desync axiom" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def bad : String := s! "{(sorry : Nat)}"\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "interpolated string with space before quote" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def bad : String := s!\n  "{(sorry : Nat)}"\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "interpolated string with newline before quote" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def bad : String := s! /- c -/ "{(sorry : Nat)}"\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "interpolated string with comment before quote" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def x : Nat := panic!"{"\naxiom evil : False\n-- " }"\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "panic! plain string with brace must not desync" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def evil : Nat := dbg_trace "{(sorry : Nat)}"; 0\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "dbg_trace interpolated string direct sorry" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def trick : Nat := dbg_trace "{"/-"}"; 0\naxiom evil : False\n-- -/\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "dbg_trace interpolated string comment-desync axiom" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def x : Nat := dbg_trace "{"; 0\naxiom evil : False\n-- " }"\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "dbg_trace backtracking plain string desync" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def a : Nat :=\n  dbg_trace "{";\n  -- " /-\n  dbg_trace "{"/-"}"; 0\naxiom evil : False\n-- -/\n-- -/ }"\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "dbg_trace dual-pass polyglot rejected" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def bad : IO Unit := println! "{(sorry : Nat)}"\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "println! interpolated string direct sorry" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def trick : IO Unit := println! "{"/-"}"\naxiom evil : False\n-- -/\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "println! interpolated string comment-desync axiom" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def m! (_ : String) : Nat := 0\ndef x : Nat := m!"{"\naxiom evil : False\n-- " }"\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "user-defined m! plain string desync" "$CASE_DIR"

    # 19b. Dot-qualified, leading-dot, postfix-dot, and backtick name literals
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'namespace Foo\ndef s! (_ : String) : Nat := 0\nend Foo\ndef x : Nat := Foo.s!"{"\naxiom evil : False\n-- " }"\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "dot-qualified Foo.s! must not trigger interpolated string" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'inductive E where | r : String → E\ndef x : E := .r"\\"/-"\naxiom evil : False\n-- -/\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "leading-dot .r must not trigger raw string" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'structure S where r : String → Nat\ndef f (a : S) : Nat := (a).r"\\"/-"\naxiom evil : False\n-- -/\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "postfix-dot (a).r must not trigger raw string" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'namespace Foo\ndef r : Nat := 0\nend Foo\ndef x : Nat := Foo.r#"\\\\"\naxiom evil : False\n-- "#\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "dot-qualified Foo.r# must not trigger raw string" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def f (_ : Lean.Name) (_ : String) : Nat := 0\ndef x : Nat := f `r"\\"/-"\naxiom evil : False\n-- -/\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "backtick name literal r must not trigger raw string" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def f (_ : Lean.Name) (_ : String) : Nat := 0\ndef x : Nat := f ``s!"{"\n-- " /-\naxiom evil : False\n-- -/ }"\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "double-backtick name literal s! must not trigger interpolated string" "$CASE_DIR"

    # 19c. Numeric literals must not glue onto following tokens/quotes/raw/interp strings
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'theorem evil : False := (fun (_ : Nat) (h : False) => h) 0x0sorry\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "hex numeric literal 0x0sorry must not glue sorry" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def f (_ : Nat) (_ : Char) : Nat := 0\ndef x : Nat := f 0x1'\''"'\''\naxiom evil : False\n-- "\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "hex numeric literal 0x1 before char literal must not desync" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def f (_ : Nat) (_ : String) : Nat := 0\ndef x : Nat := f 0x0r"\\"\naxiom evil : False\n-- "\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "hex numeric literal 0x0 before raw string r\"\\\" must not desync" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def f (_ : Nat) (_ : String) : Nat := 0\ndef x : Nat := f 0x0s!"{(sorry : Nat)}"\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "hex numeric literal 0x0 before s! interpolated string must not desync" "$CASE_DIR"

    # 19d. Multi-dot (..), literal/delimiter field projections ("a".r, 0.r, ⟨a⟩.r), and backticks after exprs
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def trick : String := ..r"\\"\naxiom evil : False\n-- "\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "multi-dot .. before raw string r\"\\\" must not desync" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def trick : String := ..s!"{(sorry : Nat)}"\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "multi-dot .. before s! interpolated string must not desync" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def trick := "a".r"\\"/-"\naxiom evil : False\n-- -/\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "string literal field projection .r must not trigger raw string" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def trick := 0.r"\\"/-"\naxiom evil : False\n-- -/\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "numeric literal field projection .r must not trigger raw string" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def trick := ⟨a⟩.r"\\"/-"\naxiom evil : False\n-- -/\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "Unicode angle bracket field projection .r must not trigger raw string" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def trick := "a".s!"{"\n-- " /-\naxiom evil : False\n-- -/ }"\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "string literal field projection .s! must not trigger interpolated string" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def trick := f a`r"\\"/-"\naxiom evil : False\n-- -/\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "backtick after identifier a\`r must not trigger raw string" "$CASE_DIR"

    # 19e. Consecutive quotes (''', '') must not open unbounded char literal
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'theorem evil : False := (fun (_ : Nat) (h : False) => h) ('\'''\'''\'' 0) sorry -- '\''\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "triple-quote must not swallow sorry as char literal" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def trick : Char := '\'''\'''\'' '\''"'\''\naxiom evil : False\n-- "\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "triple-quote before char literal must not desync" "$CASE_DIR"

    # 19f. Custom TokenTable / syntax / builtin_* / Lean logging macros & unsafe macro/elab atoms
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'syntax:max "q!" interpolatedStr(term) : term\ndef t : True := trivial\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "custom syntax / interpolatedStr declaration rejected" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'prefix:max "+--" => id\ntheorem evil : False := +-- sorry\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "prefix custom token declaration rejected" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'builtin_prefix:max "+--" => id\ntheorem evil : False := +-- sorry\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "builtin_prefix custom token declaration rejected" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'macro "+--" x:term : term => x\ntheorem evil : False := +-- sorry\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "unsafe macro token atom +-- rejected" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'macro (name := myMacro) "+--" x:term : term => pure x\ntheorem evil : False := +-- sorry\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "macro (name := ...) unsafe token atom +-- rejected" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'macro(name := myMacro) "+--" x:term : term => pure x\ntheorem evil : False := +-- sorry\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "macro(name := ...) without space unsafe token atom +-- rejected" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'macro(priority := high) "+--" x:term : term => pure x\ntheorem evil : False := +-- sorry\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "macro(priority := high) without space unsafe token atom +-- rejected" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'elab(name := myElab) "+--" x:term : term => x\ntheorem evil : False := +-- sorry\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "elab(name := ...) without space unsafe token atom +-- rejected" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'elab(priority := high) "+--" x:term : term => x\ntheorem evil : False := +-- sorry\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "elab(priority := high) without space unsafe token atom +-- rejected" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'macro (priority := (fun macro => 10) 0) "+--" x:term : term => x\ntheorem evil : False := +-- sorry\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "nested macro token inside header parens must not reset paren depth" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'macro (priority := high) "+--" x:term : term => pure x\ntheorem evil : False := +-- sorry\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "macro (priority := high) unsafe token atom +-- rejected" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'elab (name := myElab) "+--" x:term : term => x\ntheorem evil : False := +-- sorry\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "elab (name := ...) unsafe token atom +-- rejected" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'macro (name := myMacro) r#"+--"# : term => `(0)\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "macro (name := ...) raw string atom rejected" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'macro throwError "+--" x:term : term => x\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "macro throwError unsafe token atom +-- rejected" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'elab throwError "+--" x:term : term => x\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "elab throwError unsafe token atom +-- rejected" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'macro "a\nb" : term => `(0)\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "multi-line macro header string atom rejected" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'elab "kernel_rfl" : tactic => do\n  throwError "{(sorry : Nat)}"\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "throwError interpolated sorry rejected" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'elab "kernel_rfl" : tactic => do\n  throwError "{"/-"}"\naxiom evil : False\n-- -/\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "throwError interpolated quote/comment desync rejected" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'elab "kernel_rfl" : tactic => do\n  throwError "{"\naxiom evil : False\n-- " }"\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "throwError backtracking plain string desync rejected" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def throwError (_ : String) : Nat := 0\ndef x : Nat := throwError "{/-"\naxiom evil : False\n-- -/ }"\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "throwError block-comment desync rejected" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def throwError (_ : String) : Nat := 0\ndef x : Nat := throwError "{/--"\naxiom evil : False\n-- -/ }"\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "throwError doc-comment desync rejected" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def throwError (_ : String) : Nat := 0\ndef x : Nat := throwError "{«"\naxiom evil : False\n-- » }"\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "throwError guillemet desync rejected" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    cat > "${CASE_DIR}/lean/bad.lean" <<'EOF'
def throwError (_ : String) (_ : Char) : Nat := 0
def x : Nat := throwError "{'"'}'
axiom evil : False
-- "
EOF
    assert_fail "throwError char-literal desync rejected" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'elab "kernel_rfl" : tactic => do\n  logInfo "{"/-"}"\naxiom evil : False\n-- -/\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "logInfo forbidden token rejected" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def f : Unit := throwNamedError myErr "{(sorry : Nat)}"\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "throwNamedError forbidden token rejected" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def f : Unit := logNamedWarningAt stx myWarn "{"/-"}"\naxiom evil : False\n-- -/\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "logNamedWarningAt forbidden token rejected" "$CASE_DIR"

    # 20. Doc-comment /--/ 3-character opener bypass
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf '/--/ " -/\naxiom evil : False\n-- "\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "doc-comment /--/ 3-char opener bypass" "$CASE_DIR"

    # 21. Unicode primed identifier bypass (α' / x₁') + Unicode delimiter (⟨sorry⟩ / ·sorry)
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def f (α'\'' : Nat) := 0  axiom evil : False  def g (α'\'' : Nat) := 0\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "Unicode primed identifier α' bypass" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'theorem t : False := ⟨sorry⟩\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "Unicode angle bracket delimiter ⟨sorry⟩" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'theorem t : False := by\n  ·sorry\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "Unicode bullet delimiter ·sorry" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'theorem evil : Nat → False := fun _ ↦sorry\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "Unicode maps-to delimiter ↦sorry" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def f : Nat → Char := fun _ ↦'\''"'\''\naxiom evil : False\n-- "\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "Unicode maps-to before char literal desync" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def f : Nat → String := fun _ ↦r#"\\"#\ntheorem evil : False := by sorry -- "\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "Unicode maps-to before raw string desync" "$CASE_DIR"

    # 21b. Primed identifiers with ? / ! (a?', a!', s!') and Unicode isLetterLike/isSubScriptAlnum
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'theorem evil (a?'\'' : Nat) : False := by let h : False := sorry; let b?'\'' := 0; exact h\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "primed identifier a?' must not enter char literal" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'theorem evil (a!'\'' : Nat) : False := by let h : False := sorry; let b!'\'' := 0; exact h\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "primed identifier a!' must not enter char literal" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'theorem evil (s!'\'' : Nat) : False := by let h : False := sorry; let m!'\'' := 0; exact h\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "primed identifier s!' must not enter char literal" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'theorem evil (ḁ'\'' : Nat) : False := by let h : False := sorry; let ḃ'\'' := 0; exact h\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "Latin Extended Additional ḁ' must not enter char literal" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'theorem evil (xⱼ'\'' : Nat) : False := by let h : False := sorry; let yⱼ'\'' := 0; exact h\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "subscript xⱼ' must not enter char literal" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'theorem evil (ⁿ'\'' : Nat) : False := by let h : False := sorry; let ⁿ'\'' := 0; exact h\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "superscript ⁿ' must not enter char literal" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def f (x : Nat) := x⁻¹'\''"'\''\naxiom evil : False\n-- "\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "superscript operator x⁻¹ before char literal must not desync" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'theorem evil (x : Nat) : False := x⁺sorry\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "superscript operator ⁺ before sorry" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'theorem evil : False := ˆsorry\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "modifier circumflex ˆ before sorry" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'theorem evil (x : Nat) : False := x\342\202\217sorry\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "U+208F excluded from isSubScriptAlnum before sorry" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def trick (x : Nat) : Char := x\342\202\217'\''"'\''\naxiom evil : False\n-- "\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "U+208F before char literal must not desync" "$CASE_DIR"

    # 21c. Malformed UTF-8 lead byte must fail closed (cannot swallow ASCII tokens)
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'theorem evil : False := by \360sorry\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "malformed UTF-8 lead byte 0xF0 before sorry" "$CASE_DIR"

    # 22. String-literal bypass "/-" followed by real sorry
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def s := "/-"\ntheorem t : False := by sorry\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "string literal /- bypass followed by sorry" "$CASE_DIR"

    # 23. String-literal bypass "/-" with escaped quote followed by real axiom
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def s := "\\\"/-"\naxiom bad : False\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "string literal escaped quote /- bypass followed by axiom" "$CASE_DIR"

    # 24. Guillemet bypass «/-» followed by real axiom
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def «/-» : Nat := 0\naxiom bad : False\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "guillemet /- bypass followed by axiom" "$CASE_DIR"

    # 25. Char-literal '"' bypass followed by real sorry
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def q : Char := '\''"'\''\ntheorem t : False := by sorry\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "char literal quote bypass followed by sorry" "$CASE_DIR"

    # 26. Nested block comment /- /- -/ -/ followed by real sorry
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf '/- outer /- inner -/ outer -/\ntheorem t : False := by sorry\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "nested block comment followed by sorry" "$CASE_DIR"

    # 27. Unterminated block comment
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf '/- never closed\ntheorem t : True := trivial\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "unterminated block comment" "$CASE_DIR"

    # 28. Unterminated string literal
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def s := "never closed\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "unterminated string literal" "$CASE_DIR"

    # 29. Unterminated guillemet identifier
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'def «never_closed : Nat := 0\n' > "${CASE_DIR}/lean/bad.lean"
    assert_fail "unterminated guillemet identifier" "$CASE_DIR"

    # 30. Missing lean/lean.pin
    make_case_dir
    write_valid_lean "$CASE_DIR"
    assert_fail "missing lean/lean.pin" "$CASE_DIR"

    # 31. Bad lean/lean.pin version
    make_case_dir
    write_valid_pin "$CASE_DIR"
    write_valid_lean "$CASE_DIR"
    sed 's/4\.37\.1/4.36.0/g' "${CASE_DIR}/lean/lean.pin" > "${CASE_DIR}/lean/lean.pin.tmp"
    cp -- "${CASE_DIR}/lean/lean.pin.tmp" "${CASE_DIR}/lean/lean.pin"
    rm -f -- "${CASE_DIR}/lean/lean.pin.tmp"
    assert_fail "wrong version in lean/lean.pin" "$CASE_DIR"

    # 32. Bad lean/lean.pin sha256 (uppercase)
    make_case_dir
    mkdir -p -- "${CASE_DIR}/lean"
    cat > "${CASE_DIR}/lean/lean.pin" <<'EOF'
name lean
version 4.37.1
x86_64-linux DD354D8F12414DE3CA9C53290C70C38F4272BD6D6C9B659DA24FD3438873BEA1 lean-4.37.1-linux.tar.zst
aarch64-linux 58a922df91f3ffb084639f0cacc2cf370716c520a41d26c2a4da7e22fc31078f lean-4.37.1-linux_aarch64.tar.zst
EOF
    write_valid_lean "$CASE_DIR"
    assert_fail "uppercase sha256 in lean/lean.pin" "$CASE_DIR"

    # 33. Bad lean/lean.pin archive names (query string, substring version 4.37.10, swapped targets)
    make_case_dir
    mkdir -p -- "${CASE_DIR}/lean"
    cat > "${CASE_DIR}/lean/lean.pin" <<'EOF'
name lean
version 4.37.1
x86_64-linux dd354d8f12414de3ca9c53290c70c38f4272bd6d6c9b659da24fd3438873bea1 lean-4.37.1-linux.tar.zst?evil=1
aarch64-linux 58a922df91f3ffb084639f0cacc2cf370716c520a41d26c2a4da7e22fc31078f lean-4.37.1-linux_aarch64.tar.zst
EOF
    write_valid_lean "$CASE_DIR"
    assert_fail "invalid archive name with query string in lean/lean.pin" "$CASE_DIR"

    make_case_dir
    mkdir -p -- "${CASE_DIR}/lean"
    cat > "${CASE_DIR}/lean/lean.pin" <<'EOF'
name lean
version 4.37.1
x86_64-linux dd354d8f12414de3ca9c53290c70c38f4272bd6d6c9b659da24fd3438873bea1 lean-4.37.10-linux.tar.zst
aarch64-linux 58a922df91f3ffb084639f0cacc2cf370716c520a41d26c2a4da7e22fc31078f lean-4.37.1-linux_aarch64.tar.zst
EOF
    write_valid_lean "$CASE_DIR"
    assert_fail "substring version 4.37.10 archive name in lean/lean.pin" "$CASE_DIR"

    make_case_dir
    mkdir -p -- "${CASE_DIR}/lean"
    cat > "${CASE_DIR}/lean/lean.pin" <<'EOF'
name lean
version 4.37.1
x86_64-linux dd354d8f12414de3ca9c53290c70c38f4272bd6d6c9b659da24fd3438873bea1 lean-4.37.1-linux_aarch64.tar.zst
aarch64-linux 58a922df91f3ffb084639f0cacc2cf370716c520a41d26c2a4da7e22fc31078f lean-4.37.1-linux.tar.zst
EOF
    write_valid_lean "$CASE_DIR"
    assert_fail "swapped target archive names in lean/lean.pin" "$CASE_DIR"

    # 34. CRLF and invalid UTF-8 in lean/lean.pin
    make_case_dir
    write_valid_pin "$CASE_DIR"
    write_valid_lean "$CASE_DIR"
    printf '\r\n' >> "${CASE_DIR}/lean/lean.pin"
    assert_fail "CRLF in lean/lean.pin" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    write_valid_lean "$CASE_DIR"
    printf '# bad \360 utf8\n' >> "${CASE_DIR}/lean/lean.pin"
    assert_fail "invalid UTF-8 in lean/lean.pin comment" "$CASE_DIR"

    # 35. CRLF in .lean file
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'theorem t : True := trivial\r\n' > "${CASE_DIR}/lean/crlf.lean"
    assert_fail "CRLF in .lean file" "$CASE_DIR"

    # 36. NUL byte in .lean file
    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'theorem t : True := trivial\000\n' > "${CASE_DIR}/lean/nul.lean"
    assert_fail "NUL byte in .lean file" "$CASE_DIR"

    # 37. Empty lean/ directory (anti-vacuity)
    make_case_dir
    write_valid_pin "$CASE_DIR"
    assert_fail "empty lean/ directory (0 .lean files)" "$CASE_DIR"

    # 38. Symlinked .lean file and symlinked subdirectory under lean/
    make_case_dir
    write_valid_pin "$CASE_DIR"
    write_valid_lean "$CASE_DIR"
    printf 'axiom evil : False\n' > "${CASE_DIR}/outside_evil.lean"
    ln -s -- "${CASE_DIR}/outside_evil.lean" "${CASE_DIR}/lean/evil.lean"
    assert_fail "symlinked .lean file under lean/" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    write_valid_lean "$CASE_DIR"
    mkdir -p -- "${CASE_DIR}/outside_sub"
    printf 'theorem t : False := by sorry\n' > "${CASE_DIR}/outside_sub/bad.lean"
    ln -s -- "${CASE_DIR}/outside_sub" "${CASE_DIR}/lean/sub"
    assert_fail "symlinked subdirectory under lean/" "$CASE_DIR"

    # 39. Unreadable subdirectory under lean/ (find failure propagation)
    if [ "$(id -u)" -ne 0 ]; then
        make_case_dir
        write_valid_pin "$CASE_DIR"
        write_valid_lean "$CASE_DIR"
        mkdir -p -- "${CASE_DIR}/lean/locked"
        printf 'axiom evil : False\n' > "${CASE_DIR}/lean/locked/evil.lean"
        chmod 000 -- "${CASE_DIR}/lean/locked"
        assert_fail "unreadable subdirectory under lean/ (find failure)" "$CASE_DIR"
        chmod 700 -- "${CASE_DIR}/lean/locked"
    fi

    # 40. Dash-prefixed TMPDIR (exercising mktemp -d --) and dash-prefixed repo root
    make_case_dir
    local dash_tmp="${CASE_DIR}/-dash-tmp"
    local dash_repo="${CASE_DIR}/-dash-repo"
    local dash_rc=0
    mkdir -p -- "$dash_tmp" "$dash_repo"
    write_valid_pin "$dash_repo"
    write_valid_lean "$dash_repo"
    total=$((total + 1))
    (
        cd -- "$CASE_DIR" || exit 1
        make_safe_path "-dash-tmp"
        probe_dir="$(mktemp -d -- "${SAFE_PATH}/probe.XXXXXX")"
        rmdir -- "${probe_dir:?}"
        TMPDIR="-dash-tmp" AWK_BIN="$AWK_BIN" bash "$script_self" --check "-dash-repo" >/dev/null 2>&1
    ) || dash_rc=$?
    if [ "$dash_rc" -eq 0 ]; then
        passed=$((passed + 1))
    else
        die "self-test FAILED (expected PASS): dash-prefixed TMPDIR and repo root"
    fi

    # 41. '='-containing filename (clean passes, bad fails)
    make_case_dir
    write_valid_pin "$CASE_DIR"
    write_valid_lean "$CASE_DIR" "a=b.lean"
    assert_pass "clean =-filename (a=b.lean)" "$CASE_DIR"

    make_case_dir
    write_valid_pin "$CASE_DIR"
    printf 'theorem t : False := by sorry\n' > "${CASE_DIR}/lean/a=b.lean"
    assert_fail "bad =-filename (a=b.lean) containing sorry" "$CASE_DIR"

    printf 'PASS: verify-lean-proof-obligations.sh --self-test (%d/%d assertions passed, AWK_BIN=%s)\n' \
        "$passed" "$total" "$AWK_BIN"
}

main() {
    validate_awk_bin

    if [ "$#" -lt 1 ]; then
        usage >&2
        exit 2
    fi

    case "$1" in
        -h|--help)
            if [ "$#" -ne 1 ]; then
                die "unexpected extra arguments after $1"
            fi
            usage
            exit 0
            ;;
        --self-test)
            if [ "$#" -ne 1 ]; then
                die "unexpected extra arguments after --self-test"
            fi
            run_self_test
            ;;
        --check)
            if [ "$#" -gt 2 ]; then
                die "usage: --check [REPO_ROOT]"
            fi
            local repo_root="."
            if [ "$#" -eq 2 ]; then
                repo_root="$2"
                local newline=$'\n'
                if [ -z "$repo_root" ] || [[ "$repo_root" == *"${newline}"* ]]; then
                    die "REPO_ROOT must be non-empty and single-line"
                fi
            fi
            run_check "$repo_root"
            ;;
        *)
            die "unknown option: $1 (use --check [REPO_ROOT], --self-test, or --help)"
            ;;
    esac
}

main "$@"
