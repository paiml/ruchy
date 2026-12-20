#!/usr/bin/env bash
# Verify docs/benchmarks/vs-rust-speedup.json source SHA-256 seals, distinct host architectures,
# speedup arithmetic consistency, full coverage of benchmarks/vs_rust_hot/, and anti-vacuity.
#
# Usage:
#   bash scripts/verify-vs-rust-speedup.sh [<receipt.json>]
#   bash scripts/verify-vs-rust-speedup.sh --self-test

set -euo pipefail

verify_receipt() {
    local receipt="$1"
    local check_coverage="${2:-1}"
    local checked=0
    local entry path expected actual distinct_arches f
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

    if [ "$check_coverage" -eq 1 ] && [ -d "benchmarks/vs_rust_hot" ]; then
        for f in benchmarks/vs_rust_hot/*.ruchy benchmarks/vs_rust_hot/*.rs; do
            [ -f "$f" ] || continue
            if ! grep -Fq "\"$f\"" "$receipt"; then
                echo "FAIL verify-vs-rust-speedup: unsealed benchmark source $f" >&2
                return 1
            fi
        done
    fi

    distinct_arches=$(awk '
        /"arch"[[:space:]]*:/ {
            s = $0
            sub(/.*"arch"[[:space:]]*:[[:space:]]*"/, "", s)
            sub(/".*/, "", s)
            if (length(s) > 0) print s
        }
    ' "$receipt" | sort -u | wc -l | awk '{print $1}')
    if [ "$distinct_arches" -lt 2 ]; then
        echo "FAIL verify-vs-rust-speedup: expected >= 2 distinct host architectures in $receipt, found $distinct_arches" >&2
        return 1
    fi

    # Layout-independent ratio recomputation (normalize JSON separators to one field per line)
    tr ',{}[]' '\n' < "$receipt" | awk '
        function abs(x) { return x < 0 ? -x : x }
        /"ruchy_ms"/ { sub(/.*:[[:space:]]*/, ""); r = $0 + 0 }
        /"naive_ms"/ { sub(/.*:[[:space:]]*/, ""); n = $0 + 0 }
        /"idiomatic_ms"/ { sub(/.*:[[:space:]]*/, ""); id = $0 + 0 }
        /"speedup_vs_naive"/ {
            sub(/.*:[[:space:]]*/, ""); sn = $0 + 0
            if (r <= 0 || abs((n / r) - sn) > 0.025) {
                printf("FAIL verify-vs-rust-speedup: forged speedup_vs_naive=%.2f (expected %.2f)\n", sn, (r > 0 ? n / r : 0)) > "/dev/stderr"
                exit 1
            }
        }
        /"speedup_vs_idiomatic"/ {
            sub(/.*:[[:space:]]*/, ""); si = $0 + 0
            if (r <= 0 || abs((id / r) - si) > 0.025) {
                printf("FAIL verify-vs-rust-speedup: forged speedup_vs_idiomatic=%.2f (expected %.2f)\n", si, (r > 0 ? id / r : 0)) > "/dev/stderr"
                exit 1
            }
        }
    ' || return 1

    echo "PASS verify-vs-rust-speedup: $checked sealed sources across $distinct_arches distinct architectures ($receipt)"
}

self_test() {
    local tmp
    tmp=$(mktemp -d)
    if [ -z "$tmp" ] || [ "$tmp" = "/" ]; then
        echo "SELF-TEST FAIL: invalid temp dir" >&2
        exit 1
    fi
    trap 'if [ -n "${tmp:-}" ] && [ "$tmp" != "/" ]; then rm -rf "$tmp"; fi' EXIT

    if verify_receipt "$tmp/nonexistent.json" 0 >/dev/null 2>&1; then
        echo "SELF-TEST FAIL: missing receipt was accepted" >&2
        exit 1
    fi

    sed 's/[0-9a-f]\{64\}/0000000000000000000000000000000000000000000000000000000000000000/' \
        docs/benchmarks/vs-rust-speedup.json > "$tmp/tampered.json"
    if verify_receipt "$tmp/tampered.json" 0 >/dev/null 2>&1; then
        echo "SELF-TEST FAIL: tampered SHA-256 was accepted" >&2
        exit 1
    fi

    printf '{"schema_version":1,"sources_sha256":{},"hosts":[{"arch":"x86_64"},{"arch":"aarch64"}]}\n' > "$tmp/vacuous.json"
    if verify_receipt "$tmp/vacuous.json" 0 >/dev/null 2>&1; then
        echo "SELF-TEST FAIL: vacuous 0-source receipt was accepted" >&2
        exit 1
    fi

    sed 's/"arch": "aarch64"/"arch": "x86_64"/' docs/benchmarks/vs-rust-speedup.json > "$tmp/dup_arch.json"
    if verify_receipt "$tmp/dup_arch.json" 0 >/dev/null 2>&1; then
        echo "SELF-TEST FAIL: duplicate architectures were accepted" >&2
        exit 1
    fi

    sed 's/"speedup_vs_naive": 1.96/"speedup_vs_naive": 9.99/' docs/benchmarks/vs-rust-speedup.json > "$tmp/forged_speedup.json"
    if verify_receipt "$tmp/forged_speedup.json" 0 >/dev/null 2>&1; then
        echo "SELF-TEST FAIL: forged speedup ratio was accepted" >&2
        exit 1
    fi

    awk '
        /"hosts"/ { collapse = 1 }
        collapse { printf "%s ", $0; next }
        { print }
        END { if (collapse) print "" }
    ' "$tmp/forged_speedup.json" > "$tmp/forged_oneline.json"
    if verify_receipt "$tmp/forged_oneline.json" 0 >/dev/null 2>&1; then
        echo "SELF-TEST FAIL: collapsed-host forged speedup ratio was accepted" >&2
        exit 1
    fi

    echo "SELF-TEST OK: verify-vs-rust-speedup assertions passed (6/6)"
}

case "${1:-}" in
    --self-test) self_test ;;
    "") verify_receipt "docs/benchmarks/vs-rust-speedup.json" 1 ;;
    *) verify_receipt "$1" 1 ;;
esac
