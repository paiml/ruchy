#!/usr/bin/env bash
# Verify docs/benchmarks/vs-rust-speedup.json source SHA-256 seals, host parity, and anti-vacuity.
#
# Usage:
#   bash scripts/verify-vs-rust-speedup.sh [<receipt.json>]
#   bash scripts/verify-vs-rust-speedup.sh --self-test

set -euo pipefail

verify_receipt() {
    local receipt="$1"
    local checked=0
    local entry path expected actual hosts
    if [ ! -f "$receipt" ]; then
        echo "FAIL verify-vs-rust-speedup: missing receipt $receipt" >&2
        return 1
    fi

    while IFS= read -r entry; do
        [ -z "$entry" ] && continue
        path=$(printf "%s\n" "$entry" | awk -F'|' '{print $1}')
        expected=$(printf "%s\n" "$entry" | awk -F'|' '{print $2}')
        if [ ! -f "$path" ]; then
            echo "FAIL verify-vs-rust-speedup: missing benchmark source $path" >&2
            return 1
        fi
        actual=$(sha256sum "$path" | awk '{print $1}')
        if [ "$actual" != "$expected" ]; then
            echo "FAIL verify-vs-rust-speedup: sha256 mismatch for $path (expected $expected, got $actual)" >&2
            return 1
        fi
        checked=$((checked + 1))
    done < <(awk '
        /"sources_sha256"/ { in_src = 1; next }
        in_src && /\}/ { in_src = 0; next }
        in_src && /:/ {
            gsub(/^[[:space:]]*"/, "", $0)
            split($0, a, /"[[:space:]]*:[[:space:]]*"/)
            if (length(a) >= 2) {
                sub(/".*/, "", a[2])
                print a[1] "|" a[2]
            }
        }
    ' "$receipt")

    if [ "$checked" -eq 0 ]; then
        echo "FAIL verify-vs-rust-speedup: anti-vacuity refused 0 source hashes in $receipt" >&2
        return 1
    fi

    hosts=$(grep -c '"arch":' "$receipt" || true)
    if [ "$hosts" -lt 2 ]; then
        echo "FAIL verify-vs-rust-speedup: expected >= 2 host architectures in $receipt, found $hosts" >&2
        return 1
    fi

    echo "PASS verify-vs-rust-speedup: $checked sealed sources across $hosts architectures ($receipt)"
}

self_test() {
    local tmp
    tmp=$(mktemp -d)
    if [ -z "$tmp" ] || [ "$tmp" = "/" ]; then
        echo "SELF-TEST FAIL: invalid temp dir" >&2
        exit 1
    fi
    trap 'if [ -n "${tmp:-}" ] && [ "$tmp" != "/" ]; then rm -rf "$tmp"; fi' EXIT

    # 1. Missing file must fail
    if verify_receipt "$tmp/nonexistent.json" >/dev/null 2>&1; then
        echo "SELF-TEST FAIL: missing receipt was accepted" >&2
        exit 1
    fi

    # 2. Tampered SHA-256 must fail
    sed 's/[0-9a-f]\{64\}/0000000000000000000000000000000000000000000000000000000000000000/' \
        docs/benchmarks/vs-rust-speedup.json > "$tmp/tampered.json"
    if verify_receipt "$tmp/tampered.json" >/dev/null 2>&1; then
        echo "SELF-TEST FAIL: tampered SHA-256 was accepted" >&2
        exit 1
    fi

    # 3. Vacuous 0-source receipt must fail
    printf '{"schema_version":1,"sources_sha256":{},"hosts":[{"arch":"x86_64"},{"arch":"aarch64"}]}\n' > "$tmp/vacuous.json"
    if verify_receipt "$tmp/vacuous.json" >/dev/null 2>&1; then
        echo "SELF-TEST FAIL: vacuous 0-source receipt was accepted" >&2
        exit 1
    fi

    echo "SELF-TEST OK: verify-vs-rust-speedup assertions passed (3/3)"
}

case "${1:-}" in
    --self-test)
        self_test
        ;;
    "")
        verify_receipt "docs/benchmarks/vs-rust-speedup.json"
        ;;
    *)
        verify_receipt "$1"
        ;;
esac
