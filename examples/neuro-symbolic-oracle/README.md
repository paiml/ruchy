# Neuro-Symbolic Oracle Reward Bridge (`examples/neuro-symbolic-oracle`)

Standalone, zero-dependency, deterministic dual-channel `OracleReward` bridge
uniting Ruchy compiler error-oracle diagnostics and CoT/sealed-eval outcomes
with SHACL `ValidationReport` conformance and severity weights (Refs #773,
#164, #769).

## Purpose

Neuro-symbolic training and evaluation loops combine neural program generation
with symbolic verification. This crate implements a deterministic, fail-closed
reward bridge with exact fixed-point basis-point (`0..=10_000`) arithmetic and
canonical cryptographic receipts:

- **Dual-channel inputs**:
  - **Ruchy channel**: compiler error-oracle diagnostics (`OracleDiagnostic`)
    and CoT/sealed-eval task outcomes (`EvalTaskOutcome`).
  - **SHACL channel**: `ValidationReport` conformance flag and typed
    `ShaclResult` entries (`sh:Info`, `sh:Warning`, `sh:Violation`).
- **Strict input validation (before allocation/append)**:
  - Non-empty ASCII-safe identifiers bounded by `MAX_ID_LEN` (128 bytes) and
    duplicate `task_id` rejection.
  - Rejection of C0 (`0x00..=0x1F`), DEL (`0x7F`), C1 (`0x80..=0x9F`), line and
    paragraph separators (`U+2028`, `U+2029`), and Unicode bidirectional
    formatting characters (`U+061C`, `U+200E`, `U+200F`, `U+202A..=U+202E`,
    `U+2066..=U+2069`).
  - Bounded record counts (`MAX_DIAGNOSTICS`, `MAX_EVAL_TASKS`,
    `MAX_SHACL_RESULTS`) and anti-vacuity (at least one evaluation task).
  - Incremental `MAX_REPORT_BYTES` (65,536 bytes) check before every buffer
    append during JSON serialization.
- **Exact checked-integer basis-point arithmetic (`0..=10_000`)**:
  - Zero floating-point operations (no `NaN`, `Inf`, or signed-zero hazards).
  - Checked arithmetic throughout (`checked_add`, `checked_mul`, `checked_div`).
  - Order-independent scoring and hashing via canonical sorting of inputs.
- **Fail-closed integrity gates**:
  - Any unjudged task (`judged == false`), any contamination flag
    (`contaminated == true`), or any SHACL `Violation` / non-conformance
    (`!conforms`) forces `final_reward_bps = 0` and `verdict = Rejected`.
- **Canonical RFC 8259 JSON receipt + pure-Rust FIPS 180-4 SHA-256**:
  - Domain-separated (`ruchy.neuro-symbolic-oracle.receipt.v1`) SHA-256 digest
    over the canonical JSON payload.
  - Frozen golden fixtures verified by `--verify-all` and printed by
    `--print-digests`.

## Safety & Dependency Guarantees

- Zero third-party dependencies (`Cargo.toml` defines a standalone `[workspace]`
  with no `[dependencies]` or `[dev-dependencies]`).
- `#![forbid(unsafe_code)]` and `#![deny(missing_docs)]` on both `src/lib.rs`
  and `src/main.rs`.

## Usage

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo run -- --verify-all
cargo run -- --print-digests
cargo run -- --help
```

Structural verification (zero Python):

```bash
ruchy run scripts/verify-neuro-symbolic-oracle.ruchy -- --self-test
ruchy run scripts/verify-neuro-symbolic-oracle.ruchy -- --check
```

## Public API

- `DiagnosticSeverity`, `OracleDiagnostic`
- `EvalTaskOutcome`, `RuchyChannelReport`
- `ShaclSeverity`, `ShaclResult`, `ValidationReport`
- `RewardWeights`
- `OracleVerdict`, `RejectionReason`, `OracleReward`
- `OracleError`
- `FixtureDigest`, `golden_digests`, `verify_all`
- `sha256_hex`
