# `lang-next-compiler-demo`

Standalone, zero-dependency Rust demonstration of the ruled `lang-next`
compiler pipeline (`paiml/ruchy#224`, milestone `v5.24.0`).

## Overview

`lang-next-compiler-demo` lowers three human-facing surfaces into a single
deterministic typed intermediate representation (`IntentIr`, schema
`lang-next/v1`) and emits safe, zero-`unsafe` Rust functions annotated with
explicit `pv` contract templates and deterministic pure-Rust SHA-256 lowering
digests:

- `voice` (`SurfaceForm::Voice`): ruled natural-language specifications.
- `yaml` (`SurfaceForm::Yaml`): strict `lang-next/v1` key-value declarations.
- `script` (`SurfaceForm::SimpleScript`): concise contract-annotated function
  expressions.

All three surfaces lower to the same `IntentIr` and pass through one
deterministic Rust emitter. Equivalent semantic intents written in `voice`,
`yaml` (with matching static resource bounds), or `script` produce
**byte-identical Rust source** and **identical SHA-256 digests**. In `yaml`,
`max_loop_iters` and `max_alloc_bytes` are explicit fields of `IntentIr` and
part of the canonical lowering digest.

## Supported Intent Families

| Family | Contract Template | Emitted Signature |
|---|---|---|
| Arithmetic (affine) | `pv.arith.affine_f64` | `pub fn <entry>(value: f64) -> f64` |
| Clamp | `pv.bounds.clamp_f64` | `pub fn <entry>(value: f64) -> f64` |
| Checked sum | `pv.reduce.checked_sum_i64` | `pub fn <entry>(xs: &[i64]) -> Option<i64>` |
| Bounded filter | `pv.seq.filter_above_i64` | `pub fn <entry>(xs: &[i64]) -> Vec<i64>` |
| Threshold predicate | `pv.pred.threshold_f64` | `pub fn <entry>(value: f64) -> bool` |

## Fail-Closed Refusal Taxonomy

Invalid, ambiguous, or unsafe inputs are refused before code generation with
one of the five named refusal codes defined in `docs/specifications/lang-next.md`:

- `AMBIGUOUS_INTENT`: underspecified or unruled intent phrasing.
- `MISSING_CONTRACT`: missing or unrecognized `pv.*` contract template.
- `UNTRUSTED_SIDE_EFFECT`: disallowed IO, shell, network, or deployment action.
- `UNBOUNDED_RESOURCE`: input or output cap exceeded (`MAX_INPUT_BYTES`,
  `MAX_OUTPUT_BYTES`), unbounded loop, or missing/invalid static bounds.
- `SCHEMA_VIOLATION`: invalid schema version, unknown/duplicate field, invalid
  ASCII Rust identifier (including strict/reserved Rust keywords such as
  `async`, `await`, `dyn`, `try`, `gen`), control/Bidi characters, injection
  tokens (`;`, `{`, `}`, `//`, `/*`, `"`, `'`), raw pointers/`unsafe`, or
  non-finite floating-point literals (`NaN`, `inf`, `-inf`).

## CLI Usage

```sh
cargo run -- --verify-all
cargo run -- --emit-rust
cargo run -- --help
```

- `--verify-all` (default): compiles all five intent families across `voice`,
  `yaml`, and `script`, asserts cross-surface byte-identity and identical
  SHA-256 digests, and verifies all five refusal classes fail closed.
- `--emit-rust`: prints the verified safe Rust functions emitted for all
  canonical intents.
- `--help` / `-h`: prints CLI usage.
