#!/usr/bin/env bash
# Zero-Python, self-testing verifier for docs/getting-started-self-check.md.
#
# Usage:
#   scripts/verify-getting-started-3steps.sh --self-test
#   scripts/verify-getting-started-3steps.sh [docs/getting-started-self-check.md]

set -euo pipefail

SELF_TEST_TMP_DIR=""
EXTRACT_TMP_DIR=""
trap 'if [ -n "${SELF_TEST_TMP_DIR:-}" ]; then rm -rf "${SELF_TEST_TMP_DIR}"; fi; if [ -n "${EXTRACT_TMP_DIR:-}" ]; then rm -rf "${EXTRACT_TMP_DIR}"; fi' EXIT

verify_structure_and_extract() {
    doc_path="$1"
    out_dir="$2"

    awk -v out_dir="${out_dir}" '
        function fail(msg) {
            print "ERROR: " msg > "/dev/stderr"
            exit 1
        }
        function flush_block(    path, idx) {
            if (block_nonempty == 0) {
                fail("empty fenced bash block in step " current_step)
            }
            block_count++
            step_blocks[current_step]++
            path = out_dir "/block_" block_count ".sh"
            printf "%s", block_buf > path
            close(path)
            block_buf = ""
            block_nonempty = 0
        }
        BEGIN {
            current_step = 0
            in_fence = 0
            in_bash = 0
            block_count = 0
            block_buf = ""
            block_nonempty = 0
            has_wins_ties_losses = 0
            has_native_wasm = 0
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
                low = tolower(line)
                if (low ~ /win/ && low ~ /tie/ && low ~ /loss/) {
                    has_wins_ties_losses = 1
                }
                if (low ~ /native/ && low ~ /wasm/) {
                    has_native_wasm = 1
                }
                if (low ~ /to_bits/ || low ~ /bit-exact/) {
                    has_bit_exact = 1
                }
                if (line ~ /^## Step 1:/) {
                    if (current_step != 0 || step_seen[1] != 0) {
                        fail("Step 1 heading out of order or duplicated")
                    }
                    step_seen[1] = 1
                    current_step = 1
                } else if (line ~ /^## Step 2:/) {
                    if (current_step != 1 || step_seen[2] != 0) {
                        fail("Step 2 heading out of order or duplicated")
                    }
                    step_seen[2] = 1
                    current_step = 2
                } else if (line ~ /^## Step 3:/) {
                    if (current_step != 2 || step_seen[3] != 0) {
                        fail("Step 3 heading out of order or duplicated")
                    }
                    step_seen[3] = 1
                    current_step = 3
                } else if (line ~ /^```/) {
                    in_fence = 1
                    if (line ~ /^```bash[ \t]*$/) {
                        if (current_step < 1 || current_step > 3) {
                            fail("fenced bash block outside Steps 1..3")
                        }
                        in_bash = 1
                        block_buf = ""
                        block_nonempty = 0
                    } else {
                        in_bash = 0
                    }
                }
            } else {
                if (line ~ /^```[ \t]*$/) {
                    if (in_bash == 1) {
                        flush_block()
                    }
                    in_fence = 0
                    in_bash = 0
                } else if (in_bash == 1) {
                    if (line ~ /[^ \t]/) {
                        block_nonempty = 1
                    }
                    block_buf = block_buf line "\n"
                }
            }
        }
        END {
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
                fail("each of Step 1, Step 2, and Step 3 must contain a non-empty fenced bash block")
            }
            if (has_wins_ties_losses != 1) {
                fail("missing wins/ties/losses honesty disclosure")
            }
            if (has_native_wasm != 1) {
                fail("missing Native vs Browser/WASM timing separation disclosure")
            }
            if (has_bit_exact != 1) {
                fail("missing bit-exact / to_bits verification note")
            }
            printf "%d\n", block_count
        }
    ' "${doc_path}"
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
        rm -rf "${EXTRACT_TMP_DIR}"
        EXTRACT_TMP_DIR=""
        return 1
    fi
    if [ -z "${block_count}" ] || [ "${block_count}" -lt 3 ]; then
        echo "ERROR: expected at least 3 extracted bash blocks, got '${block_count}'" >&2
        rm -rf "${EXTRACT_TMP_DIR}"
        EXTRACT_TMP_DIR=""
        return 1
    fi

    i=1
    while [ "${i}" -le "${block_count}" ]; do
        block_file="${EXTRACT_TMP_DIR}/block_${i}.sh"
        if ! bash -n "${block_file}"; then
            echo "ERROR: invalid shell syntax in bash block ${i}" >&2
            return 1
        fi
        i=$((i + 1))
    done

    rm -rf "${EXTRACT_TMP_DIR}"
    EXTRACT_TMP_DIR=""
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

## Step 3: Inspect the offline HTML/SVG self-check report

```bash
echo "step 3"
```
EOF
}

expect_fail() {
    label="$1"
    path="$2"
    if verify_doc "${path}" >/dev/null 2>&1; then
        echo "SELF-TEST FAIL: ${label} unexpectedly passed" >&2
        return 1
    fi
    return 0
}

expect_pass() {
    label="$1"
    path="$2"
    if ! verify_doc "${path}" >/dev/null 2>&1; then
        echo "SELF-TEST FAIL: ${label} unexpectedly failed" >&2
        return 1
    fi
    return 0
}

run_self_test() {
    SELF_TEST_TMP_DIR="$(mktemp -d)"
    passed=0
    total=8

    # 1. Missing doc file -> fail
    expect_fail "missing doc file" "${SELF_TEST_TMP_DIR}/does-not-exist.md"
    passed=$((passed + 1))

    # 2. Empty doc file (anti-vacuity) -> fail
    : > "${SELF_TEST_TMP_DIR}/empty.md"
    expect_fail "empty doc file" "${SELF_TEST_TMP_DIR}/empty.md"
    passed=$((passed + 1))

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
    passed=$((passed + 1))

    # 4. Empty fenced bash block -> fail
    cat <<'EOF' > "${SELF_TEST_TMP_DIR}/empty-block.md"
# Empty Block
Wins, ties, and losses. Native vs Browser/WASM. Bit-exact to_bits.
## Step 1: One
```bash
   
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
    expect_fail "empty fenced bash block" "${SELF_TEST_TMP_DIR}/empty-block.md"
    passed=$((passed + 1))

    # 5. Unclosed code fence -> fail
    cat <<'EOF' > "${SELF_TEST_TMP_DIR}/unclosed-fence.md"
# Unclosed Fence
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
EOF
    expect_fail "unclosed code fence" "${SELF_TEST_TMP_DIR}/unclosed-fence.md"
    passed=$((passed + 1))

    # 6. Invalid shell syntax inside extracted bash block -> fail
    cat <<'EOF' > "${SELF_TEST_TMP_DIR}/bad-syntax.md"
# Bad Syntax
Wins, ties, and losses. Native vs Browser/WASM. Bit-exact to_bits.
## Step 1: One
```bash
if true; then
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
    expect_fail "invalid shell syntax in bash block" "${SELF_TEST_TMP_DIR}/bad-syntax.md"
    passed=$((passed + 1))

    # 7. Missing Native-vs-WASM disclosure -> fail
    cat <<'EOF' > "${SELF_TEST_TMP_DIR}/missing-disclaimer.md"
# Missing Disclaimer
Wins, ties, and losses. Bit-exact to_bits.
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
    expect_fail "missing Native vs WASM disclosure" "${SELF_TEST_TMP_DIR}/missing-disclaimer.md"
    passed=$((passed + 1))

    # 8. Valid 3-step fixture -> pass
    write_valid_fixture "${SELF_TEST_TMP_DIR}/valid.md"
    expect_pass "valid 3-step fixture" "${SELF_TEST_TMP_DIR}/valid.md"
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
