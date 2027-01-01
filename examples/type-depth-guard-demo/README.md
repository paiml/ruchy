# `type-depth-guard-demo`

Standalone, zero-dependency, `#![forbid(unsafe_code)]` bounded type-expression
parser and arena-interned structural size/depth guard for Ruchy (`#717`).

## Overview

Type alias chains such as `T_{k+1} = Tuple<T_k, T_k>` can represent
exponentially many structural nodes using only linear syntax size, while cyclic
aliases or deeply nested constructors can trigger non-termination or stack
overflow in naive recursive implementations.

This crate demonstrates a deterministic, 100% iterative parser and
arena-interned alias expansion guard that enforces all structural caps before
allocating or expanding beyond budget:

- **Supported Type Grammar**: `Int`, `Float`, `Bool`, `Str`, `Vec<T>`,
  `Tuple<T1, T2, ...>`, `Fn(A, ...) -> B`, and `type Name = Expr;` alias
  definitions.
- **Iterative Execution**: Both parsing and alias expansion use explicit heap
  work stacks with zero recursion, preventing call-stack overflow on arbitrarily
  deep inputs.
- **Arena Interning**: Parsed type nodes are deduplicated in a deterministic
  `BTreeMap`-backed arena before alias expansion.

## Hard Structural Caps

| Constant | Value | Enforced Guard |
| --- | --- | --- |
| `MAX_INPUT_BYTES` | `16384` | Maximum UTF-8 source length accepted before lexing |
| `MAX_IDENT_BYTES` | `64` | Maximum ASCII identifier length |
| `MAX_ALIASES` | `64` | Maximum number of `type` alias definitions |
| `MAX_TUPLE_ARITY` | `16` | Maximum arity of `Tuple<...>` and `Fn(...)` |
| `MAX_TYPE_DEPTH` | `16` | Maximum structural nesting depth during parse and expansion |
| `MAX_TYPE_NODES` | `256` | Maximum unique interned arena nodes |
| `MAX_ALIAS_EXPANSION_NODES` | `512` | Maximum structural visits during alias expansion |
| `MAX_RECEIPT_BYTES` | `8192` | Maximum canonical RFC 8259 JSON receipt byte length |

## Strict Input Validation

Before tokenization, `validate_source_text` rejects empty/whitespace-only
inputs, oversized inputs, C0 control characters (other than `\t` and `\n`),
DEL (`U+007F`), C1 controls (`U+0080..=U+009F`), Unicode Line/Paragraph
Separators (`U+2028`, `U+2029`), and Unicode Bidi controls (`U+061C`,
`U+200E`, `U+200F`, `U+202A..=U+202E`, `U+2066..=U+2069`). Identifiers must
match ASCII `[A-Za-z_][A-Za-z0-9_]*` and cannot shadow reserved keywords.

## Canonical Receipts & SHA-256 Digests

Each evaluation produces a `GuardReceipt` serialized as compact, canonical
RFC 8259 JSON (capped at `MAX_RECEIPT_BYTES`) and hashed with a pure-Rust
FIPS 180-4 SHA-256 implementation. `verify_all()` validates all 7 frozen golden
scenarios, including exponential blowup refusal, cyclic alias refusal, and deep
nesting refusal.

## CLI Usage

```bash
cargo test
cargo run -- --verify-all
cargo run -- --print-digests
cargo run -- --help
```

Run the zero-Python structural verifier from the repository root:

```bash
ruchy run scripts/verify-type-depth-guard-demo.ruchy -- --self-test
ruchy run scripts/verify-type-depth-guard-demo.ruchy -- --check
```
