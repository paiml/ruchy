# Getting Started: 3-Step Self-Check Guide

This guide walks through checking a Ruchy program, verifying bit-exact parity
against plain Rust with the `ruchy-self-check` crate, and inspecting the
offline HTML/SVG comparison report.

## Reporting Guarantees

- **Wins, ties, and losses are shown side by side.** Every comparison case is
  labelled honestly as `Win`, `Tie`, or `Loss` together with plain vs emitted
  instruction counts, omitted-checks proofs, vectorization status, and rejected
  candidates.
- **Native vs Browser/WASM timings are labelled apart.** Browser/WASM timings
  reflect sandboxed web runtime execution and do not predict native
  machine-code speed.
- **Bit-exact `to_bits` verification.** Floating-point kernels are checked with
  bit-level equality across `-0.0`, `+0.0`, subnormals, `±Inf`, and canonical
  `NaN`.

## Step 1: Check a Ruchy program

Type-check and verify a small Ruchy module before transpiling or benchmarking:

```bash
cat <<'EOF' > /tmp/ruchy_self_check_hello.ruchy
def sigmoid (x : f64) : f64 := 1.0 / (1.0 + exp_f64 (0.0 - x))
def main : f64 := sigmoid 0.0
EOF
cargo run --quiet -- check /tmp/ruchy_self_check_hello.ruchy
```

## Step 2: Build and verify bit-exact parity against plain Rust

Run the zero-dependency `ruchy-self-check` verification suite to check all
built-in kernels (`RuchyMath`, `ArrayTextLoops`, and `AudioColor`) bit-for-bit
against their plain Rust baselines across `-0.0`, subnormals, `±Inf`, and
canonical `NaN`:

```bash
cargo test -p ruchy-self-check
```

## Step 3: Inspect the offline HTML/SVG self-check report

Generate and inspect the deterministic, offline single-file HTML5 + inline SVG
report (zero `<script>` tags, zero external URLs) and its JSON summary:

```bash
cargo test -p ruchy-self-check -- --nocapture html_and_json_reports_are_deterministic_offline_and_separate_native_from_wasm
```
