# `det-math-reference`

Standalone, zero-dependency, `#![forbid(unsafe_code)]` frozen reference suite
for Ruchy deterministic IEEE-754 math (`#674` and `#441`).

## Why a Frozen Reference Suite?

The interpreter is the specification for Ruchy's JIT, Direct WASM, and
transpiled Rust backends, so checking the interpreter only against itself would
be circular. This crate freezes an independent, pure safe-Rust reference
implementation of the six deterministic math primitives (`sigmoid`, `lerp`,
`smoothstep`, `tanh`, `exp`, and `ln`) together with golden test vectors and
FNV-1a 64-bit digests so regressions or cross-backend drift are caught
immediately.

## IEEE-754 Bit-Level Primitives (`#674` & `#441`)

All bit manipulation uses safe Rust `f64::to_bits` / `f64::from_bits` and total
shift/mask helpers with zero `unsafe` and zero `libm` calls:

- `f64_to_bits(x: f64) -> u64` and `f64_from_bits(bits: u64) -> f64`
- `ieee_sign_bit(x: f64) -> u64` (bit 63)
- `ieee_biased_exponent(x: f64) -> u64` (bits 62..52)
- `ieee_mantissa(x: f64) -> u64` (bits 51..0)
- `shl_u64(val: u64, shift: u32) -> u64` (total; returns `0` when `shift >= 64`)
- `shr_u64(val: u64, shift: u32) -> u64` (total; returns `0` when `shift >= 64`)
- `mask_u64(val: u64, mask: u64) -> u64`

## Frozen Math Primitives

All six functions use only IEEE-754 `+`, `-`, `*`, `/`, `floor`, and safe bit
reinterpretation (no FMA, no platform `libm`):

- `exp(x)` — Cody-Waite range reduction + degree-11 Horner polynomial
- `ln(x)` — subnormal normalization + exponent extraction + odd-series Horner polynomial
- `sigmoid(x)` — `1.0 / (1.0 + exp(0.0 - x))`
- `lerp(a, b, t)` — `a + (b - a) * t`
- `smoothstep(edge0, edge1, x)` — Hermite cubic on IEEE-754 clamped `(x - edge0) / (edge1 - edge0)`
- `tanh(x)` — saturated at `|x| >= 20.0`, small-angle polynomial for `|x| < 1e-4`, `(exp(2x) - 1) / (exp(2x) + 1)` otherwise

## Verification

Run the library unit tests and CLI verification harness (`verify_all`):

```bash
cargo test
cargo run -- --verify-all
cargo run -- --print-digests
```

Run the zero-Python structural verifier from the repository root:

```bash
ruchy run scripts/verify-det-math-reference.ruchy -- --self-test
ruchy run scripts/verify-det-math-reference.ruchy -- --check
```
