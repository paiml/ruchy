# Compiler Error Oracle Demo

Standalone, zero-dependency pure-Rust reference implementation of the
deterministic compiler diagnostic classifier and fix-hint recommender for
Ruchy 5.0 (issue `#164`).

## Components

1. **8 Concrete Diagnostic Classes (`DiagnosticClass`)**:
   - `ParseSyntax`
   - `TypeMismatch`
   - `EffectViolation`
   - `VerificationObligation`
   - `BorrowOwnership`
   - `UndefinedSymbol`
   - `ArityMismatch`
   - `NonExhaustiveMatch`

   Each class maps to a stable machine-readable label and an actionable fix
   hint for compiler users.

2. **Deterministic Linear-Time Feature Extractor (`extract_features`)**:
   - Single-pass `O(n)` lexical, bigram, diagnostic-code, and structural
     feature extraction into a fixed `[f32; NUM_FEATURES]` vector.
   - Rejects empty or whitespace-only messages, inputs exceeding
     `MAX_INPUT_BYTES`, C0/DEL/C1 control characters, Unicode line/paragraph
     separators, invisible format characters, and Unicode Bidi controls.

3. **Pure-Rust CART Decision Tree and Forest Ensemble (`ErrorOracleForest`)**:
   - Enforces `MAX_NODES_PER_TREE` strictly before creating child nodes.
   - Applies lower-endpoint clamping (`if threshold >= next_val { threshold = val; }`)
     for 1-ULP `f32` midpoints so split predicates always partition cleanly.
   - Uses deterministic SplitMix64 seeding and total tie-breaking across
     splits, leaf majorities, and ensemble votes.

4. **Stratified `k`-Fold Cross-Validation (`evaluate_kfold`)**:
   - Validates all input samples before partitioning or filtering.
   - Assigns folds via per-class round-robin without resetting the fold cursor
     across classes, keeping fold sizes balanced while preserving class ratios.

5. **Bounded RFC 8259 JSON Advice Renderer (`render_advice_json`, `render_cv_report_json`)**:
   - Escapes JSON syntax characters plus C0, DEL, C1, `U+2028`, `U+2029`, and
     Unicode Bidi control code points.
   - Enforces `MAX_REPORT_BYTES` incrementally before every buffer append.

## Usage

```bash
# Run unit tests
cargo test

# Run built-in end-to-end verification (5-fold CV >= 95% accuracy + JSON export)
cargo run -- --verify-all

# Emit the verified RFC 8259 JSON summary report
cargo run -- --json
```

## Static Verifier

```bash
ruchy run scripts/verify-error-oracle-demo.ruchy -- --self-test
ruchy run scripts/verify-error-oracle-demo.ruchy -- --check
```
