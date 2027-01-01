# Self-Check Browser Demo (`self-check-browser-demo`)

Standalone zero-dependency demonstration of side-by-side numeric kernel parity
between plain Rust reference implementations and Ruchy-emitted Rust
implementations (Refs #676, #432).

## Overview

This crate compares six numeric kernels implemented side-by-side in two modules
(`plain_rust` and `ruchy_emitted`):

1. `dot` — inner product of two `f64` slices
2. `sigmoid` — numerically stable logistic sigmoid
3. `lerp` — linear interpolation `a + (b - a) * t`
4. `smoothstep` — cubic Hermite smoothstep on `[edge0, edge1]`
5. `tanh` — hyperbolic tangent
6. `clamp_norm` — L2-norm vector clamping with overflow-safe scaling

Each kernel is evaluated over a deterministic matrix of finite values,
subnormals, signed zeros (`-0.0` and `+0.0`), infinities (`+Inf` and `-Inf`),
and quiet NaN values. Parity is checked using:

- Canonical quiet-NaN normalization (`0x7ff8_0000_0000_0000`)
- Cross-zero ordered `i64` ULP distance
- Explicit signed-zero sign-bit verification (`-0.0` vs `+0.0`)
- Explicit infinity-vs-finite rejection (`f64::MAX` vs `+Inf` is always a mismatch)
- Fail-closed suite validation (empty suites, duplicate kernel names, empty case
  counts, and control/Bidi characters in identifiers are rejected)

## Offline Zero-CDN Reports

The demo generates two deterministic report formats with zero external
dependencies, zero `<script>` tags, and zero external URLs or CDNs:

- **HTML5 + inline SVG** (`--html`): self-contained browser-viewable report with
  an inline SVG bar chart, finite non-negative clamped bar geometry, full
  HTML/SVG entity escaping (`&`, `<`, `>`, `"`, `'`), and control/Bidi
  character stripping.
- **RFC 8259 JSON** (`--json`): machine-readable parity report with full
  C0/DEL/C1/LS/PS/Bidi `\uXXXX` escaping.

Both renderers enforce an incremental `MAX_REPORT_BYTES` cap checked before
every buffer append to prevent unbounded memory growth.

## CLI Usage

```sh
cargo run -- --verify-all   # Default: run all 6 kernel parity suites and print summary
cargo run -- --html         # Print self-contained offline HTML5+SVG report to stdout
cargo run -- --json         # Print RFC 8259 JSON report to stdout
cargo run -- --help         # Print usage information
```

## Verification

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo run -- --verify-all
ruchy run ../../scripts/verify-self-check-browser-demo.ruchy -- --self-test
ruchy run ../../scripts/verify-self-check-browser-demo.ruchy -- --check
```
