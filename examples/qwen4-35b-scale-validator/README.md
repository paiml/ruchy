# qwen4-35b-scale-validator

Standalone, zero-dependency, `#![forbid(unsafe_code)]` pre-registration and
resource-budget validator for Qwen4-35B-A3B (`35B` total / `3B` active MoE)
training runs (Refs #773, #767).

## Capabilities

- **Exact checked-integer byte accounting** (`u64`/`u128`): computes quantized
  weights (`INT4`, `NF4`, `BF16`, `FP16`), LoRA adapters, KV cache, activations,
  optimizer states, and runtime overhead without floating-point rounding or
  unchecked arithmetic.
- **Fail-closed resource envelope**: enforces a configurable memory cap
  (default 40 GiB), a minimum free-disk floor (default 95 GiB), and active-to-total
  parameter ratio bounds in basis points. Rejects overflow, zero/invalid
  dimensions, and out-of-range ratios.
- **5-target CoT mixture validation**: validates exact basis-point allocations
  across `rust`, `ptx`, `asm`, `rattle`, and `lean` (each strictly non-zero,
  sum strictly equal to `10_000` bps).
- **Sealed-split anti-contamination**: validates 64-character lowercase hex
  SHA-256 digests for both training and sealed evaluation splits, rejects
  empty splits or intra-split duplicates, and enforces zero overlap.
- **Canonical RFC 8259 JSON receipt & FIPS 180-4 SHA-256**: renders a
  deterministic, `MAX_RECEIPT_BYTES`-bounded JSON pre-registration receipt with
  C0/DEL/C1/LS/PS/Bidi control neutralization and a domain-separated pure-Rust
  SHA-256 digest.

## Usage

```bash
cargo test
cargo run -- --verify-all
cargo run -- --print-digests
```

## Verification

```bash
ruchy run scripts/verify-qwen4-35b-scale-validator.ruchy -- --self-test
ruchy run scripts/verify-qwen4-35b-scale-validator.ruchy -- --check
```
