# `replace-definition-search`

Standalone, zero-dependency, `#![forbid(unsafe_code)]` reference harness for
definition-level algebraic rewrite search (`#745`).

## Purpose

When optimizing a numeric definition by replacing its body with an
algebraically equivalent formulation, two invariants must hold simultaneously:

1. **Domain-contract equivalence**: the candidate definition must agree with
   the baseline across normal, short, extreme/overflow, subnormal, `-0.0`,
   `NaN`, and `+/-Inf` inputs under strict cross-zero ordered `i64` ULP and
   relative/absolute tolerance bounds (`EquivalenceSpec`).
2. **Shortest-within-noise selection**: among all equivalent candidates whose
   median latency is within `noise_margin` of the fastest equivalent candidate,
   `select_winner` chooses the candidate with the fewest AST/IR `code_nodes`
   (breaking ties deterministically by lexicographic `name`).

## Numeric Kernel Pairs

This crate implements and cross-checks five classic numeric kernel pairs:

| Kernel | Baseline Definition | Algebraic Alternative | Key Property |
| --- | --- | --- | --- |
| `poly_eval` | `poly_eval_naive` (power sum) | `poly_eval_horner` (Horner's method) | Reduces multiplications from `O(n^2)`/`2n` to `n` |
| `prefix_sum` | `prefix_sum_scalar` (scalar loop) | `prefix_sum_unrolled4` (4-way unrolled) | Pre-mutation length check, exact IEEE-754 order |
| `variance_centered` | `variance_two_pass` (two-pass mean + sum-sq) | `variance_welford` (single-pass Welford) | Single pass with improved numerical stability |
| `l2_norm` | `l2_norm_raw` (raw sum of squares) | `l2_norm_scaled` (max-scaled norm) | Prevents overflow/underflow on extreme magnitudes |
| `exp_approx` | `exp_taylor_naive` (direct Taylor series) | `exp_pade_reduced` (range-reduced `[6/6]` Padé) | Full-range accuracy without negative-argument cancellation |

## Verification

Run the library unit tests and CLI verification harness (`verify_all_definitions`):

```bash
cargo test
cargo run -- --verify-all
cargo run -- --summary
```

Run the zero-Python structural verifier from the repository root:

```bash
ruchy run scripts/verify-replace-definition-search.ruchy -- --self-test
ruchy run scripts/verify-replace-definition-search.ruchy -- --check
```
