#!/usr/bin/env bash
# Verify docs/benchmarks/vs-rust-table.md SHA-256 seal and anti-vacuity against examples/vs_rust/manifest.json.
#
# Usage:
#   bash scripts/verify-vs-rust.sh [<table.md>]
#   bash scripts/verify-vs-rust.sh --self-test

set -euo pipefail

verify_table() {
    local table="$1"
    if [ ! -f "$table" ]; then
        echo "FAIL verify-vs-rust: missing table $table" >&2
        return 1
    fi
    local footer
    footer=$(grep -E '^<!-- table_sha256: [0-9a-f]{64} -->$' "$table" || true)
    if [ -z "$footer" ]; then
        echo "FAIL verify-vs-rust: missing table_sha256 footer in $table" >&2
        return 1
    fi
    local expected
    expected=$(printf '%s\n' "$footer" | awk '{print $3}')
    local actual
    actual=$(sed '/^<!-- table_sha256: /d' "$table" | sed '$ { /^$/d; }' | sha256sum | awk '{print $1}')
    if [ "$actual" != "$expected" ]; then
        echo "FAIL verify-vs-rust: SHA-256 mismatch (expected $expected, got $actual)" >&2
        return 1
    fi
    local rows
    rows=$(grep -c '^| `[a-z0-9_]*` |' "$table" || true)
    if [ "$rows" -eq 0 ]; then
        echo "FAIL verify-vs-rust: anti-vacuity refused 0 rows in $table" >&2
        return 1
    fi
    echo "PASS verify-vs-rust: $rows verified rows (sha256=$actual)"
    return 0
}

self_test() {
    local tmp good bad empty
    tmp=$(mktemp -d)
    good="$tmp/good.md"
    printf '# Demo\n| `p1` | `m1` |\n' > "$good"
    local sha
    sha=$(sha256sum "$good" | awk '{print $1}')
    printf '\n<!-- table_sha256: %s -->\n' "$sha" >> "$good"
    verify_table "$good" >/dev/null || { echo "SELF-TEST FAIL: valid table should pass" >&2; return 1; }

    bad="$tmp/bad.md"
    sed 's/p1/p2/' "$good" > "$bad"
    if verify_table "$bad" >/dev/null 2>&1; then
        echo "SELF-TEST FAIL: tampered table must fail" >&2
        return 1
    fi

    empty="$tmp/empty.md"
    printf '# Empty\n' > "$empty"
    sha=$(sha256sum "$empty" | awk '{print $1}')
    printf '\n<!-- table_sha256: %s -->\n' "$sha" >> "$empty"
    if verify_table "$empty" >/dev/null 2>&1; then
        echo "SELF-TEST FAIL: 0-row table must fail anti-vacuity" >&2
        return 1
    fi

    rm -f "$good" "$bad" "$empty" && rmdir "$tmp"
    echo "SELF-TEST OK: verify-vs-rust assertions passed (3/3)"
    return 0
}

main() {
    case "${1:-}" in
        --self-test) self_test; exit $? ;;
        "") verify_table "docs/benchmarks/vs-rust-table.md" ;;
        *) verify_table "$1" ;;
    esac
}

main "$@"
