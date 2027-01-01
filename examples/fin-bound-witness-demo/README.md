# `Fin n` Bound Witness Checker Demo (`#738`)

Standalone zero-dependency reference crate demonstrating deterministic `Fin n`
bound witness verification for Ruchy function signatures.

## Verification Rules

- **Witness Requirement (`verify_signature`)**:
  Every symbolic length variable `n` referenced by any `Fin n` in a parameter or
  return type must be witnessed by at least one top-level `Vec T n` parameter.
  Vectors appearing only in the return type or nested inside another `Vec` do
  not witness inner length variables.
- **Uninhabited Bound Rejection**:
  Static zero bounds (`Fin 0`) are rejected fail-closed everywhere in the
  signature; static non-zero bounds (`Fin k`, `k >= 1`) are self-witnessed.
- **Identifier & Control Character Hardening (`validate_ident`)**:
  Rejects empty identifiers, identifiers exceeding `MAX_IDENT_LEN`, non-ASCII
  or malformed syntax, duplicate parameter names, and C0, DEL, C1, `U+2028`
  (LS), `U+2029` (PS), and Unicode Bidi control characters.
- **Resource Bounds**:
  Enforces `MAX_PARAMS`, `MAX_NESTING_DEPTH`, `MAX_TUPLE_ELEMS`, and
  `MAX_RECEIPT_BYTES` (checked before every append during JSON rendering).
- **Canonical Receipts & Digests**:
  Emits canonical RFC 8259 JSON with sorted keys and witness lists together with
  a pure-Rust FIPS 180-4 SHA-256 hex digest.

## CLI Usage

```bash
cargo run -- --verify-all
cargo run -- --print-digests
cargo run -- --help
```

- `--verify-all` (default when no flag is provided): validates all frozen golden
  accepted scenarios (checking SHA-256 digests) and all adversarial refusal
  cases.
- `--print-digests`: prints each golden scenario's identifier, SHA-256 digest,
  and canonical JSON receipt.
- `--help` / `-h`: prints usage and exits with status `0`.
- Unknown, extra, or non-UTF-8 arguments exit with status `2`.

## Verification

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo run -- --verify-all
cargo run -- --print-digests
ruchy run scripts/verify-fin-bound-witness-demo.ruchy -- --self-test
ruchy run scripts/verify-fin-bound-witness-demo.ruchy -- --check
```
