#!/usr/bin/env bash
# Zero-Python, self-testing verifier for docs/getting-started-self-check.md.
#
# Usage:
#   scripts/verify-getting-started-3steps.sh --self-test
#   scripts/verify-getting-started-3steps.sh [docs/getting-started-self-check.md]

set -euo pipefail

SELF_TEST_TMP_DIR=""
EXTRACT_TMP_DIR=""
trap 'if [ -n "${SELF_TEST_TMP_DIR:-}" ]; then rm -rf -- "${SELF_TEST_TMP_DIR}"; fi; if [ -n "${EXTRACT_TMP_DIR:-}" ]; then rm -rf -- "${EXTRACT_TMP_DIR}"; fi' EXIT

cleanup_extract_dir() {
    if [ -n "${EXTRACT_TMP_DIR:-}" ]; then
        rm -rf -- "${EXTRACT_TMP_DIR}"
        EXTRACT_TMP_DIR=""
    fi
}

verify_structure_and_extract() {
    doc_path="$1"
    out_dir="$2"

    OUT_DIR="${out_dir}" awk '
        function fail(msg) {
            aborted = 1
            print "ERROR: " msg > "/dev/stderr"
            exit 1
        }
        function strip_html_comments(text,    out, s_idx, e_idx) {
            out = ""
            while (length(text) > 0) {
                if (in_html_comment) {
                    e_idx = index(text, "-->")
                    if (e_idx == 0) {
                        return out
                    }
                    in_html_comment = 0
                    text = substr(text, e_idx + 3)
                } else {
                    s_idx = index(text, "<!--")
                    if (s_idx == 0) {
                        return out text
                    }
                    out = out substr(text, 1, s_idx - 1)
                    in_html_comment = 1
                    text = substr(text, s_idx + 4)
                }
            }
            return out
        }
        function check_prose_disclaimers(prose,    low) {
            low = tolower(prose)
            if (low ~ /(^|[^a-z0-9_])wins?([^a-z0-9_]|$)/) {
                has_win = 1
            }
            if (low ~ /(^|[^a-z0-9_])ties?([^a-z0-9_]|$)/) {
                has_tie = 1
            }
            if (low ~ /(^|[^a-z0-9_])loss(es)?([^a-z0-9_]|$)/) {
                has_loss = 1
            }
            if (low ~ /(^|[^a-z0-9_])native([^a-z0-9_]|$)/) {
                has_native = 1
            }
            if (low ~ /(^|[^a-z0-9_])wasm([^a-z0-9_]|$)/) {
                has_wasm = 1
            }
            if (low ~ /(^|[^a-z0-9_])(bit-exact|to_bits)([^a-z0-9_]|$)/) {
                has_bit_exact = 1
            }
        }
        function try_open_fence(line,    trimmed, ch, i, run, rest, lang, n_parts, parts) {
            if (line !~ /^ {0,3}(```|~~~)/) {
                return 0
            }
            trimmed = line
            sub(/^ {0,3}/, "", trimmed)
            ch = substr(trimmed, 1, 1)
            run = 0
            for (i = 1; i <= length(trimmed); i++) {
                if (substr(trimmed, i, 1) == ch) {
                    run++
                } else {
                    break
                }
            }
            if (run < 3) {
                return 0
            }
            rest = substr(trimmed, run + 1)
            if (ch == "`" && index(rest, "`") > 0) {
                return 0
            }
            in_fence = 1
            fence_char = ch
            fence_len = run
            sub(/^[ \t]+/, "", rest)
            n_parts = split(rest, parts, /[ \t]+/)
            lang = (n_parts >= 1) ? tolower(parts[1]) : ""
            if (lang == "bash" || lang == "sh" || lang == "shell" || lang == "zsh") {
                in_shell = 1
                block_buf = ""
                block_has_code = 0
            } else {
                in_shell = 0
            }
            return 1
        }
        function is_close_fence(line,    trimmed, i, run, rest) {
            if (line !~ /^ {0,3}(```|~~~)/) {
                return 0
            }
            trimmed = line
            sub(/^ {0,3}/, "", trimmed)
            if (substr(trimmed, 1, 1) != fence_char) {
                return 0
            }
            run = 0
            for (i = 1; i <= length(trimmed); i++) {
                if (substr(trimmed, i, 1) == fence_char) {
                    run++
                } else {
                    break
                }
            }
            if (run < fence_len) {
                return 0
            }
            rest = substr(trimmed, run + 1)
            return (rest ~ /^[ \t]*$/)
        }
        function flush_block(    path) {
            if (block_has_code == 0) {
                fail("empty or comment-only shell block")
            }
            block_count++
            if (current_step >= 1 && current_step <= 3) {
                step_blocks[current_step]++
            }
            path = ENVIRON["OUT_DIR"] "/block_" block_count ".sh"
            printf "%s", block_buf > path
            close(path)
            block_buf = ""
            block_has_code = 0
        }
        BEGIN {
            aborted = 0
            current_step = 0
            in_fence = 0
            in_shell = 0
            in_html_comment = 0
            fence_char = ""
            fence_len = 0
            block_count = 0
            block_buf = ""
            block_has_code = 0
            has_win = 0
            has_tie = 0
            has_loss = 0
            has_native = 0
            has_wasm = 0
            has_bit_exact = 0
            step_seen[1] = 0
            step_seen[2] = 0
            step_seen[3] = 0
            step_blocks[1] = 0
            step_blocks[2] = 0
            step_blocks[3] = 0
        }
        {
            sub(/\r$/, "", $0)
            line = $0
            if (in_fence == 0) {
                if (in_html_comment == 0 && try_open_fence(line)) {
                    next
                }
                if (in_html_comment == 0) {
                    if (line ~ /^ {0,3}##[ \t]+Step 1:/) {
                        if (current_step != 0 || step_seen[1] != 0) {
                            fail("Step 1 heading out of order or duplicated")
                        }
                        step_seen[1] = 1
                        current_step = 1
                    } else if (line ~ /^ {0,3}##[ \t]+Step 2:/) {
                        if (current_step != 1 || step_seen[2] != 0) {
                            fail("Step 2 heading out of order or duplicated")
                        }
                        step_seen[2] = 1
                        current_step = 2
                    } else if (line ~ /^ {0,3}##[ \t]+Step 3:/) {
                        if (current_step != 2 || step_seen[3] != 0) {
                            fail("Step 3 heading out of order or duplicated")
                        }
                        step_seen[3] = 1
                        current_step = 3
                    } else if (tolower(line) ~ /^ {0,3}##[ \t]+step[ \t]+[0-9]+/) {
                        fail("unexpected extra step heading: " line)
                    } else if (line ~ /^ {0,3}#{1,2}[ \t]+/) {
                        current_step = 0
                    }
                }
                prose = strip_html_comments(line)
                check_prose_disclaimers(prose)
            } else {
                if (is_close_fence(line)) {
                    if (in_shell == 1) {
                        flush_block()
                    }
                    in_fence = 0
                    in_shell = 0
                } else if (in_shell == 1) {
                    if (line ~ /^[ \t]*[^# \t]/) {
                        block_has_code = 1
                    }
                    block_buf = block_buf line "\n"
                }
            }
        }
        END {
            if (aborted) {
                exit 1
            }
            if (NR == 0) {
                fail("document is empty")
            }
            if (in_fence != 0) {
                fail("unclosed code fence at end of document")
            }
            if (step_seen[1] != 1 || step_seen[2] != 1 || step_seen[3] != 1) {
                fail("missing required Step 1, Step 2, or Step 3 heading")
            }
            if (step_blocks[1] < 1 || step_blocks[2] < 1 || step_blocks[3] < 1) {
                fail("each of Step 1, Step 2, and Step 3 must contain a non-empty shell block")
            }
            if (has_win != 1 || has_tie != 1 || has_loss != 1) {
                fail("missing wins/ties/losses honesty disclosure")
            }
            if (has_native != 1 || has_wasm != 1) {
                fail("missing Native vs Browser/WASM timing separation disclosure")
            }
            if (has_bit_exact != 1) {
                fail("missing bit-exact / to_bits verification note")
            }
            printf "%d\n", block_count
        }
    ' < "${doc_path}"
}

verify_doc() {
    doc_path="$1"

    if [ ! -f "${doc_path}" ]; then
        echo "ERROR: document not found: ${doc_path}" >&2
        return 1
    fi
    if [ ! -s "${doc_path}" ]; then
        echo "ERROR: document is empty: ${doc_path}" >&2
        return 1
    fi

    EXTRACT_TMP_DIR="$(mktemp -d)"
    if ! block_count="$(verify_structure_and_extract "${doc_path}" "${EXTRACT_TMP_DIR}")"; then
        cleanup_extract_dir
        return 1
    fi
    if [ -z "${block_count}" ] || [ "${block_count}" -lt 3 ]; then
        echo "ERROR: expected at least 3 extracted shell blocks, got '${block_count}'" >&2
        cleanup_extract_dir
        return 1
    fi

    i=1
    while [ "${i}" -le "${block_count}" ]; do
        block_file="${EXTRACT_TMP_DIR}/block_${i}.sh"
        if ! bash -n -- "${block_file}"; then
            echo "ERROR: invalid shell syntax in shell block ${i}" >&2
            cleanup_extract_dir
            return 1
        fi
        i=$((i + 1))
    done

    cleanup_extract_dir
    return 0
}

write_valid_fixture() {
    target="$1"
    cat <<'EOF' > "${target}"
# Getting Started Fixture

Wins, ties, and losses are shown side by side.
Native vs Browser/WASM timings are labelled apart.
Bit-exact `to_bits` verification covers `-0.0`, subnormals, Inf, and NaN.

## Step 1: Check a Ruchy program

```bash
echo "step 1"
```

## Step 2: Build and verify bit-exact parity against plain Rust

```bash
echo "step 2"
```

## Step 3: Verify the offline HTML/SVG self-check report

```bash
echo "step 3"
```
EOF
}

expect_fail() {
    label="$1"
    path="$2"
    total=$((total + 1))
    if TMPDIR="${subtmp}" verify_doc "${path}" >/dev/null 2>&1; then
        echo "SELF-TEST FAIL: ${label} unexpectedly passed" >&2
        return 1
    fi
    passed=$((passed + 1))
    return 0
}

expect_pass() {
    label="$1"
    path="$2"
    total=$((total + 1))
    if ! TMPDIR="${subtmp}" verify_doc "${path}" >/dev/null 2>&1; then
        echo "SELF-TEST FAIL: ${label} unexpectedly failed" >&2
        return 1
    fi
    passed=$((passed + 1))
    return 0
}

run_self_test() {
    SELF_TEST_TMP_DIR="$(mktemp -d)"
    subtmp="${SELF_TEST_TMP_DIR}/subtmp"
    mkdir -p -- "${subtmp}"
    passed=0
    total=0

    # 1. Missing doc file -> fail
    expect_fail "missing doc file" "${SELF_TEST_TMP_DIR}/does-not-exist.md"

    # 2. Empty doc file (anti-vacuity) -> fail
    : > "${SELF_TEST_TMP_DIR}/empty.md"
    expect_fail "empty doc file" "${SELF_TEST_TMP_DIR}/empty.md"

    # 3. Missing Step 3 heading -> fail
    cat <<'EOF' > "${SELF_TEST_TMP_DIR}/missing-step.md"
# Missing Step
Wins, ties, and losses. Native vs Browser/WASM. Bit-exact to_bits.
## Step 1: One
```bash
echo 1
```
## Step 2: Two
```bash
echo 2
```
EOF
    expect_fail "missing step heading" "${SELF_TEST_TMP_DIR}/missing-step.md"

    # 4. Out-of-order steps -> fail
    cat <<'EOF' > "${SELF_TEST_TMP_DIR}/out-of-order.md"
# Out of Order
Wins, ties, and losses. Native vs Browser/WASM. Bit-exact to_bits.
## Step 2: Two
```bash
echo 2
```
## Step 1: One
```bash
echo 1
```
## Step 3: Three
```bash
echo 3
```
EOF
    expect_fail "out-of-order steps" "${SELF_TEST_TMP_DIR}/out-of-order.md"

    # 5. Duplicate step heading -> fail
    cat <<'EOF' > "${SELF_TEST_TMP_DIR}/dup-step.md"
# Dup Step
Wins, ties, and losses. Native vs Browser/WASM. Bit-exact to_bits.
## Step 1: One
```bash
echo 1
```
## Step 1: One again
```bash
echo 1b
```
## Step 2: Two
```bash
echo 2
```
## Step 3: Three
```bash
echo 3
```
EOF
    expect_fail "duplicate step heading" "${SELF_TEST_TMP_DIR}/dup-step.md"

    # 6. Extra Step 4 heading -> fail
    cat <<'EOF' > "${SELF_TEST_TMP_DIR}/step-4.md"
# Step 4
Wins, ties, and losses. Native vs Browser/WASM. Bit-exact to_bits.
## Step 1: One
```bash
echo 1
```
## Step 2: Two
```bash
echo 2
```
## Step 3: Three
```bash
echo 3
```
## Step 4: Four
```bash
echo 4
```
EOF
    expect_fail "extra Step 4 heading" "${SELF_TEST_TMP_DIR}/step-4.md"

    # 7. Comment-only bash block -> fail
    cat <<'EOF' > "${SELF_TEST_TMP_DIR}/comment-only.md"
# Comment Only
Wins, ties, and losses. Native vs Browser/WASM. Bit-exact to_bits.
## Step 1: One
```bash
  # TODO: write command
```
## Step 2: Two
```bash
echo 2
```
## Step 3: Three
```bash
echo 3
```
EOF
    expect_fail "comment-only bash block" "${SELF_TEST_TMP_DIR}/comment-only.md"

    # 8. Unclosed tilde fence -> fail
    cat <<'EOF' > "${SELF_TEST_TMP_DIR}/unclosed-tilde.md"
# Unclosed Tilde
Wins, ties, and losses. Native vs Browser/WASM. Bit-exact to_bits.
## Step 1: One
~~~bash
echo 1
~~~
## Step 2: Two
~~~bash
echo 2
~~~
## Step 3: Three
~~~bash
echo 3
EOF
    expect_fail "unclosed tilde fence" "${SELF_TEST_TMP_DIR}/unclosed-tilde.md"

    # 9. Invalid syntax inside ~~~sh block -> fail
    cat <<'EOF' > "${SELF_TEST_TMP_DIR}/bad-sh-syntax.md"
# Bad Syntax
Wins, ties, and losses. Native vs Browser/WASM. Bit-exact to_bits.
## Step 1: One
~~~sh
if true; then
~~~
## Step 2: Two
```bash
echo 2
```
## Step 3: Three
```bash
echo 3
```
EOF
    expect_fail "invalid shell syntax in ~~~sh block" "${SELF_TEST_TMP_DIR}/bad-sh-syntax.md"

    # 10. Substring collision spoof ("alternative window glossy") -> fail
    cat <<'EOF' > "${SELF_TEST_TMP_DIR}/substring-spoof.md"
# Substring Spoof
An alternative window glossy finish with native wasm bit-exact notes.
## Step 1: One
```bash
echo 1
```
## Step 2: Two
```bash
echo 2
```
## Step 3: Three
```bash
echo 3
```
EOF
    expect_fail "substring collision spoof" "${SELF_TEST_TMP_DIR}/substring-spoof.md"

    # 11. Disclaimer hidden in HTML comment -> fail
    cat <<'EOF' > "${SELF_TEST_TMP_DIR}/comment-disclaimer.md"
# Comment Disclaimer
<!-- Wins, ties, and losses. Native vs Browser/WASM. Bit-exact to_bits. -->
## Step 1: One
```bash
echo 1
```
## Step 2: Two
```bash
echo 2
```
## Step 3: Three
```bash
echo 3
```
EOF
    expect_fail "disclaimer inside HTML comment" "${SELF_TEST_TMP_DIR}/comment-disclaimer.md"

    # 12. Disclaimer hidden in fence info-string -> fail
    cat <<'EOF' > "${SELF_TEST_TMP_DIR}/info-disclaimer.md"
# Info Disclaimer
Wins, ties, and losses. Bit-exact to_bits.
```text native wasm
hidden
```
## Step 1: One
```bash
echo 1
```
## Step 2: Two
```bash
echo 2
```
## Step 3: Three
```bash
echo 3
```
EOF
    expect_fail "disclaimer inside fence info-string" "${SELF_TEST_TMP_DIR}/info-disclaimer.md"

    # 13. Missing bit-exact note -> fail
    cat <<'EOF' > "${SELF_TEST_TMP_DIR}/missing-bit-exact.md"
# Missing Bit Exact
Wins, ties, and losses. Native vs Browser/WASM.
## Step 1: One
```bash
echo 1
```
## Step 2: Two
```bash
echo 2
```
## Step 3: Three
```bash
echo 3
```
EOF
    expect_fail "missing bit-exact note" "${SELF_TEST_TMP_DIR}/missing-bit-exact.md"

    # 14. Block under later ## heading cannot satisfy Step 3 -> fail
    cat <<'EOF' > "${SELF_TEST_TMP_DIR}/after-step3.md"
# After Step 3
Wins, ties, and losses. Native vs Browser/WASM. Bit-exact to_bits.
## Step 1: One
```bash
echo 1
```
## Step 2: Two
```bash
echo 2
```
## Step 3: Three
Prose only.
## Appendix
```bash
echo 3
```
EOF
    expect_fail "block under later heading cannot satisfy Step 3" "${SELF_TEST_TMP_DIR}/after-step3.md"

    # 15. Bash block inside HTML comment cannot satisfy Step 3 -> fail
    cat <<'EOF' > "${SELF_TEST_TMP_DIR}/fence-in-comment.md"
# Fence In Comment
Wins, ties, and losses. Native vs Browser/WASM. Bit-exact to_bits.
## Step 1: One
```bash
echo 1
```
## Step 2: Two
```bash
echo 2
```
## Step 3: Three
<!--
```bash
echo 3
```
-->
EOF
    expect_fail "bash block inside HTML comment" "${SELF_TEST_TMP_DIR}/fence-in-comment.md"

    # 16. Identifier/substring disclaimer spoofs ("habit-exactly", "foo_win_bar") -> fail
    cat <<'EOF' > "${SELF_TEST_TMP_DIR}/ident-spoof.md"
# Ident Spoof
foo_win_bar ties losses native wasm habit-exactly auto_bitsy.
## Step 1: One
```bash
echo 1
```
## Step 2: Two
```bash
echo 2
```
## Step 3: Three
```bash
echo 3
```
EOF
    expect_fail "identifier/substring disclaimer spoof" "${SELF_TEST_TMP_DIR}/ident-spoof.md"

    # 17. H1 heading after empty Step 3 resets current_step -> fail
    cat <<'EOF' > "${SELF_TEST_TMP_DIR}/h1-after-step3.md"
# H1 Reset
Wins, ties, and losses. Native vs Browser/WASM. Bit-exact to_bits.
## Step 1: One
```bash
echo 1
```
## Step 2: Two
```bash
echo 2
```
## Step 3: Three
Prose only.
# Appendix
```bash
echo 3
```
EOF
    expect_fail "H1 heading after empty Step 3" "${SELF_TEST_TMP_DIR}/h1-after-step3.md"

    # 18. Indented lowercase " ## step 4: Four" -> fail
    cat <<'EOF' > "${SELF_TEST_TMP_DIR}/indented-step4.md"
# Indented Step 4
Wins, ties, and losses. Native vs Browser/WASM. Bit-exact to_bits.
## Step 1: One
```bash
echo 1
```
## Step 2: Two
```bash
echo 2
```
## Step 3: Three
```bash
echo 3
```
 ## step 4: Four
```bash
echo 4
```
EOF
    expect_fail "indented lowercase step 4 heading" "${SELF_TEST_TMP_DIR}/indented-step4.md"

    # 19. Comment-prefixed heading "<!-- x -->## Step 1: One" -> fail
    cat <<'EOF' > "${SELF_TEST_TMP_DIR}/comment-prefix-heading.md"
# Comment Prefix Heading
Wins, ties, and losses. Native vs Browser/WASM. Bit-exact to_bits.
<!-- x -->## Step 1: One
```bash
echo 1
```
## Step 2: Two
```bash
echo 2
```
## Step 3: Three
```bash
echo 3
```
EOF
    expect_fail "comment-prefixed Step 1 heading" "${SELF_TEST_TMP_DIR}/comment-prefix-heading.md"

    # 15. Valid CRLF 3-step fixture -> pass
    write_valid_fixture "${SELF_TEST_TMP_DIR}/valid.md"
    awk '{ printf "%s\r\n", $0 }' < "${SELF_TEST_TMP_DIR}/valid.md" > "${SELF_TEST_TMP_DIR}/valid-crlf.md"
    expect_pass "valid CRLF 3-step fixture" "${SELF_TEST_TMP_DIR}/valid-crlf.md"

    # 16. Valid 3-step fixture -> pass
    expect_pass "valid 3-step fixture" "${SELF_TEST_TMP_DIR}/valid.md"

    # 17. Assert ZERO leaked temp directories in isolated TMPDIR
    total=$((total + 1))
    leaked="$(find "${subtmp}" -mindepth 1 -maxdepth 1)"
    if [ -n "${leaked}" ]; then
        echo "SELF-TEST FAIL: leaked temp dirs in TMPDIR: ${leaked}" >&2
        return 1
    fi
    passed=$((passed + 1))

    echo "PASS (${passed}/${total} cases)"
}

main() {
    if [ "${1:-}" = "--self-test" ]; then
        run_self_test
        return 0
    fi
    target="${1:-docs/getting-started-self-check.md}"
    verify_doc "${target}"
    echo "PASS: ${target}"
}

main "$@"
