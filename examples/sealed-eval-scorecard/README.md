# Sealed Final Evaluation Scorecard (`examples/sealed-eval-scorecard`)

Standalone, zero-dependency, deterministic once-only sealed final evaluation
scorecard engine for Ruchy (Refs #767).

## Purpose

A sealed final evaluation must be evaluated once under strict integrity gates
and produce bit-for-bit reproducible summary metrics, reports, and a canonical
cryptographic receipt digest.

This crate implements:

- **Integrity gates** enforced in `SealedScorecard::compute`:
  - **Anti-vacuity**: rejects empty task suites.
  - **Zero-unjudged gate**: rejects any task with `judged == false` (`unjudged > 0`).
  - **Anti-contamination gate**: rejects any `task_id` present in `train_task_ids`
    (cross-split leakage) and validates all training IDs.
  - **Uniqueness & hygiene**: rejects duplicate `task_id` values, empty/overlong
    IDs, whitespace, C0/DEL/C1 control characters, line/paragraph separators,
    and Unicode bidirectional formatting characters.
  - **Positive finite speedups**: rejects `NaN`, infinities, zero, and negative
    speedups, as well as negative or non-finite `tie_eps`.
- **Order-independent deterministic metrics**:
  - `pass@1`: fraction of tasks with `try0_speedup >= 1.05`.
  - `faster_105` / `faster_115`: counts of tasks with `best_of_8_speedup >= 1.05`
    and `>= 1.15`.
  - **Overflow/underflow-safe log-space geometric means**:
    - `geomean_all`: geometric mean of `best_of_8_speedup` across all tasks.
    - `geomean_trainable`: `Option<f64>` geometric mean of `best_of_8_speedup`
      over `trainable == true` tasks (`None` when zero tasks are trainable).
    - `mean8_gm`: geometric mean of `mean8_speedup` across all tasks.
  - **Head-to-head `(wins, losses, ties)`**: `h2h_vs_baseline` and
    `h2h_vs_search` comparing `best_of_8_speedup` against `baseline_speedup` and
    `search_speedup` using deterministic tolerance `tie_eps` (default `1e-9`).
- **Canonical streaming SHA-256 receipt digest**:
  - Pure-Rust FIPS 180-4 SHA-256 over a domain-separated, length-prefixed,
    `task_id`-sorted stream of canonical IEEE-754 task rows and `tie_eps`.
- **Bounded deterministic renderers**:
  - `render_json` (RFC 8259) and `render_markdown` (CommonMark) with full
    C0/DEL/C1/LS/PS/Bidi escaping and incremental `MAX_REPORT_BYTES` enforcement
    checked before every append.

## Safety & Dependency Guarantees

- Zero third-party dependencies (`Cargo.toml` defines a standalone `[workspace]`
  with no `[dependencies]` or `[dev-dependencies]`).
- `#![forbid(unsafe_code)]` and `#![deny(missing_docs)]` on both `src/lib.rs`
  and `src/main.rs`.

## Usage

```bash
cargo test
cargo run -- --verify-all
cargo run -- --json
cargo run -- --markdown
cargo run -- --help
```

Structural verification (zero Python; ignores a non-symlink `target/` directory or use an external `CARGO_TARGET_DIR`):

```bash
ruchy run scripts/verify-sealed-eval-scorecard.ruchy -- --self-test
ruchy run scripts/verify-sealed-eval-scorecard.ruchy -- --check
```

## Public API

- `TaskScore`
- `HeadToHead`
- `SealedScorecard` (`compute`, `render_json`, `render_markdown`)
- `ScorecardError`
- `verify_all`
