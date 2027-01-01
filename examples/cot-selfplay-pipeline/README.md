# Structured-CoT Self-Play Pipeline

Standalone, zero-dependency reference implementation of the schema-enforced
structured chain-of-thought (CoT) self-play pipeline for Ruchy 5.0 (issues
`#769` and `#773`).

## Components

1. **Strict 4-slot CoT schema (`CotRollout`)**:
   Every training rollout carries four mandatory structured reasoning slots:
   - `bottleneck`: concrete performance or proof bottleneck diagnosed in the task
   - `stride_or_reuse`: memory stride, cache reuse, or algebraic reuse pattern
   - `why_step`: causal justification linking the bottleneck to the chosen transform
   - `step`: concrete lowering or proof action applied

   Along with `task_id`, `prompt`, `target` (`LowerTarget`: `Rust`, `Ptx`, `Asm`,
   `Rattle`, `Lean`), `speedup_ratio`, `verified`, and `hard_margin`.

   `CotRollout::validate` rejects empty or whitespace-only fields, C0/DEL/C1
   control characters, Unicode Bidi overrides, invisible format characters,
   non-finite or non-positive `speedup_ratio`, oversized fields, and unverified
   rollouts (`verified == false`).

2. **Anti-contamination sealed-split gate (`check_sealed_split`)**:
   - Anti-vacuity: rejects empty training or empty sealed splits.
   - Pre-indexes the sealed split into hash sets and maps in a single linear pass
     (strictly bounded complexity, no quadratic rescans).
   - Rejects any shared `task_id`, normalized prompt SHA-256 hash collision,
     `>= 5`-token normalized n-gram overlap, or `< 5`-token exact normalized
     prompt match.

3. **Deterministic 80/20 SFT mixture builder (`build_sft_mixture`)**:
   - Validates exact on-policy / hard-margin ratio configuration (default 80/20).
   - Validates every candidate rollout before selection.
   - Selects top candidates per pool deterministically by `speedup_ratio` with
     total tie-breaking, producing identical output regardless of input order.

4. **Strict RFC 8259 JSONL exporter (`render_jsonl`)**:
   - Escapes JSON syntax characters plus C0, DEL, C1, `U+2028`, `U+2029`, and
     Bidi control code points.
   - Enforces incremental `MAX_RECORD_BYTES` and `MAX_DATASET_BYTES` budgets
     checked before every buffer append.

## Usage

```bash
# Run unit tests
cargo test

# Run built-in end-to-end verification on the sample dataset
cargo run -- --verify-all

# Emit the verified 80/20 RFC 8259 JSONL sample dataset
cargo run -- --emit-sample
```

## Static Verifier

```bash
ruchy run scripts/verify-cot-selfplay-pipeline.ruchy -- --self-test
ruchy run scripts/verify-cot-selfplay-pipeline.ruchy -- --check
```
