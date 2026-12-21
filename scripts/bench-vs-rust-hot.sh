#!/usr/bin/env bash
# Pure bash/awk reproducible median-of-11 benchmark harness for benchmarks/vs_rust_hot/.
# Zero Python dependency. Asserts exact stdout parity across Ruchy, Naive, Idiomatic, and Expert Rust.
#
# Usage:
#   RUCHY=./target/release/ruchy bash scripts/bench-vs-rust-hot.sh [--prove]
#   bash scripts/bench-vs-rust-hot.sh --self-test

set -euo pipefail

med11() {
    local bin="$1"
    local i t0 t1 dt out med_ns
    local samples=""
    for i in 1 2 3 4 5 6 7 8 9 10 11; do
        t0=$(date +%s%N) # bashrs disable-line=DET002 (benchmark wall-clock timing)
        out=$("$bin")
        t1=$(date +%s%N) # bashrs disable-line=DET002 (benchmark wall-clock timing)
        dt=$((t1 - t0))
        samples="${samples}${dt}
"
    done
    med_ns=$(printf "%s" "$samples" | grep -E '^[0-9]+$' | sort -n | sed -n '6p')
    awk -v ns="$med_ns" -v out="$out" 'BEGIN { printf "%.3f|%s\n", ns / 1000000.0, out }'
}

self_test() {
    local tmp res ms out
    tmp=$(mktemp -d)
    if [ -z "$tmp" ] || [ "$tmp" = "/" ]; then
        echo "SELF-TEST FAIL: invalid temp dir" >&2
        exit 1
    fi
    trap 'if [ -n "${tmp:-}" ] && [ "$tmp" != "/" ]; then rm -rf "$tmp"; fi' EXIT

    printf '#!/usr/bin/env bash\necho 42\n' > "$tmp/echo42.sh"
    chmod +x "$tmp/echo42.sh"
    res=$(med11 "$tmp/echo42.sh")
    ms=$(printf "%s\n" "$res" | awk -F'|' '{print $1}')
    out=$(printf "%s\n" "$res" | awk -F'|' '{print $2}')
    if [ "$out" != "42" ] || [ -z "$ms" ]; then
        echo "SELF-TEST FAIL: unexpected med11 result ($res)" >&2
        exit 1
    fi
    if [ ! -d "benchmarks/vs_rust_hot" ]; then
        echo "SELF-TEST FAIL: missing benchmarks/vs_rust_hot" >&2
        exit 1
    fi
    echo "SELF-TEST OK: bench-vs-rust-hot assertions passed (pure bash/awk, zero Python)"
}

if [ "${1:-}" = "--self-test" ]; then
    self_test
    exit 0
fi

RUCHY="${RUCHY:-ruchy}"
PROVE_FLAG=""
if [ "${1:-}" = "--prove" ]; then
    PROVE_FLAG="--prove"
fi

TMP=$(mktemp -d)
if [ -z "$TMP" ] || [ "$TMP" = "/" ]; then
    echo "FAIL bench-vs-rust-hot: invalid temp dir" >&2
    exit 1
fi
trap 'if [ -n "${TMP:-}" ] && [ "$TMP" != "/" ]; then rm -rf "$TMP"; fi' EXIT

ARCH=$(uname -m)
RUSTC_VER=$(rustc -V)
echo "{\"arch\":\"$ARCH\",\"rustc\":\"$RUSTC_VER\",\"prove\":\"${PROVE_FLAG:-none}\",\"benchmarks\":["
first=1
for rfile in benchmarks/vs_rust_hot/*.ruchy; do
    [ -f "$rfile" ] || continue
    k=$(basename "$rfile" .ruchy)
    rbin="$TMP/${k}_ruchy"
    if [ -n "$PROVE_FLAG" ]; then
        "$RUCHY" build --prove --native "$rfile" -o "$rbin" >/dev/null
    else
        "$RUCHY" build --native "$rfile" -o "$rbin" >/dev/null
    fi
    rustc -C opt-level=3 -C target-cpu=native "benchmarks/vs_rust_hot/${k}_naive.rs" -o "$TMP/${k}_naive"
    rustc -C opt-level=3 -C target-cpu=native "benchmarks/vs_rust_hot/${k}_idiomatic.rs" -o "$TMP/${k}_idiomatic"
    rustc -C opt-level=3 -C target-cpu=native "benchmarks/vs_rust_hot/${k}_expert.rs" -o "$TMP/${k}_expert"

    rr=$(med11 "$rbin")
    rn=$(med11 "$TMP/${k}_naive")
    ri=$(med11 "$TMP/${k}_idiomatic")
    re=$(med11 "$TMP/${k}_expert")

    r_ms=$(printf "%s\n" "$rr" | awk -F'|' '{print $1}')
    r_out=$(printf "%s\n" "$rr" | awk -F'|' '{print $2}')
    n_ms=$(printf "%s\n" "$rn" | awk -F'|' '{print $1}')
    n_out=$(printf "%s\n" "$rn" | awk -F'|' '{print $2}')
    i_ms=$(printf "%s\n" "$ri" | awk -F'|' '{print $1}')
    i_out=$(printf "%s\n" "$ri" | awk -F'|' '{print $2}')
    e_ms=$(printf "%s\n" "$re" | awk -F'|' '{print $1}')
    e_out=$(printf "%s\n" "$re" | awk -F'|' '{print $2}')

    if [ "$r_out" != "$n_out" ] || [ "$r_out" != "$i_out" ] || [ "$r_out" != "$e_out" ]; then
        echo "FAIL bench-vs-rust-hot: stdout mismatch on $k ($r_out vs $n_out vs $i_out vs $e_out)" >&2
        exit 1
    fi
    sn=$(awk -v n="$n_ms" -v r="$r_ms" 'BEGIN { printf "%.2f", (r > 0 ? n / r : 0) }')
    si=$(awk -v i="$i_ms" -v r="$r_ms" 'BEGIN { printf "%.2f", (r > 0 ? i / r : 0) }')
    if [ "$first" -eq 0 ]; then printf ","; fi
    first=0
    printf '{"id":"%s","stdout":"%s","ruchy_ms":%s,"naive_ms":%s,"idiomatic_ms":%s,"expert_ms":%s,"speedup_vs_naive":%s,"speedup_vs_idiomatic":%s}\n' \
        "$k" "$r_out" "$r_ms" "$n_ms" "$i_ms" "$e_ms" "$sn" "$si"
done
echo "]}"
