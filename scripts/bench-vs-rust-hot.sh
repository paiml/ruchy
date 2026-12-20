#!/usr/bin/env bash
# Reproducible median-of-11 benchmark harness for benchmarks/vs_rust_hot/.
# Runs Ruchy (`ruchy build [--prove] --native`) against Naive, Idiomatic, and Expert Rust
# (`rustc -C opt-level=3 -C target-cpu=native`), asserting exact stdout parity across all 4.
#
# Usage:
#   RUCHY=./target/release/ruchy bash scripts/bench-vs-rust-hot.sh [--prove]

set -euo pipefail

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

python3 - "$RUCHY" "$TMP" "$PROVE_FLAG" <<'PY'
import glob, json, os, platform, statistics, subprocess, sys, time

ruchy, tmp, prove_flag = sys.argv[1], sys.argv[2], sys.argv[3]
rustc_ver = subprocess.check_output(["rustc", "-V"], text=True).strip()

def med11(cmd):
    times = []
    out = None
    for _ in range(11):
        t0 = time.perf_counter()
        p = subprocess.run([cmd], capture_output=True, text=True, check=True)
        t1 = time.perf_counter()
        times.append((t1 - t0) * 1000.0)
        out = p.stdout.strip()
    return round(statistics.median(times), 3), out

results = []
for rfile in sorted(glob.glob("benchmarks/vs_rust_hot/*.ruchy")):
    k = os.path.basename(rfile)[:-6]
    rbin = os.path.join(tmp, f"{k}_ruchy")
    cmd = [ruchy, "build"] + ([prove_flag] if prove_flag else []) + ["--native", rfile, "-o", rbin]
    subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL)
    bins = {}
    for kind in ("naive", "idiomatic", "expert"):
        b = os.path.join(tmp, f"{k}_{kind}")
        subprocess.run(
            ["rustc", "-C", "opt-level=3", "-C", "target-cpu=native", f"benchmarks/vs_rust_hot/{k}_{kind}.rs", "-o", b],
            check=True,
        )
        bins[kind] = b
    r_ms, r_out = med11(rbin)
    n_ms, n_out = med11(bins["naive"])
    i_ms, i_out = med11(bins["idiomatic"])
    e_ms, e_out = med11(bins["expert"])
    if not (r_out == n_out == i_out == e_out):
        raise SystemExit(f"stdout mismatch on {k}: {r_out} vs {n_out} vs {i_out} vs {e_out}")
    results.append({
        "id": k,
        "stdout": r_out,
        "ruchy_ms": r_ms,
        "naive_ms": n_ms,
        "idiomatic_ms": i_ms,
        "expert_ms": e_ms,
        "speedup_vs_naive": round(n_ms / r_ms, 2),
        "speedup_vs_idiomatic": round(i_ms / r_ms, 2),
    })

print(json.dumps({"arch": platform.machine(), "rustc": rustc_ver, "prove": bool(prove_flag), "benchmarks": results}, indent=2))
PY
