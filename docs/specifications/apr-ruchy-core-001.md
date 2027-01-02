# APR-RUCHY-CORE-001 — Pointer Specification (v1.4)

> **Canonical Specification:** `paiml/aprender/docs/specifications/apr-ruchy-core-001.md` (v1.4), co-located with `contracts/zero-dep-core-v1.yaml` and `pv`.

This document is a concise index of the `paiml/ruchy` responsibilities defined in **APR-RUCHY-CORE-001 v1.4**. All normative contract definitions, Lean 4 verification theorems, and cross-repository acceptance gates live in the canonical specification in `paiml/aprender`.

## Ruchy's Role in APR-RUCHY-CORE-001

1. **9-Effect `u16` Bitset & Selective `Result`**
   - Effects are represented as a 9-bit `u16` bitset matching `ProvableContractsCore.ZeroDep.RuchyEffect` 1-to-1: `pure`, `read`, `change`, `io`, `exec`, `mcp`, `shacl`, `compute`, and `lm`.
   - `Effects::EXEC` (`exec`, `exec_ok`, `pipe`, `exec_timeout`) is separated from `Effects::IO` (`file`, `stdio`, `args`, `env`, `exit`).
   - Fallible/host effects (`read`, `change`, `io`, `exec`, `mcp`, `lm`) require `Result` returns; deterministic pure-compute and validation effects (`shacl`, `compute`) allow direct-value returns.

2. **Native `total def` Termination & Non-Panicking Lowering**
   - Ruchy's native `total def` syntax enforces an acyclic call graph, bounded `for` loops only, and checked non-panicking lowering when embedded via `ruchy-embed`.

3. **Zero-Dependency Embeddable Host (`crates/ruchy-embed`)**
   - `crates/ruchy-embed` is a `#![forbid(unsafe_code)]`, zero-dependency workspace crate alongside the root `ruchy` crate, guarded by `tests/deps.rs`.
   - Exposes `FromRuchyValue` / `IntoRuchyValue` over `ruchy_embed::Value`, backing `call_total<T>() -> Result<T, UnmeasuredReason>` with zero serialization overhead.

4. **SHACL Validation Integration (`aprender-shacl-core`)**
   - Integrates the zero-dependency `aprender-shacl-core` engine under `effect shacl` and wires `TokenLogitMask` for `ShaclDecodeMask` constrained decoding.

5. **Vectorized Compute & Local LM Dispatch (`aprender-compute-core`)**
   - Prefers `aprender-compute-core`'s zero-dependency, Lean-verified, AXIOM-tagged SIMD/PTX kernels over scalar fallbacks across `ruchy run`, `ruchy build`, `ruchy replace`, and `ruchy judge` (`effect compute`).
   - Preserves existing `ruchy lm` subcommands while dispatching `APR_SECT_BPE_V1` `.apr` models to `aprender-compute-core` and exposing `lm_load_apr` / `lm_generate_verified` behind `effect lm`.
   - Supports hybrid self-play kernel lowering (`lower f N <aprender_kernel>`) backed by a two-stage Lean 4 (`0 sorry`) algebraic equivalence and runtime ULP/max-abs-error proof contract.

6. **100-Example Native Performance Benchmark Suite (`bench/vs_rust_c/`)**
   - Dedicated `001`–`100` benchmark suite in `paiml/ruchy` (leaving `examples/vs_rust/` and `bench/r4/FROZEN.sha256` untouched).
   - Compares both `ruchy build --prove` (AOT) and `ruchy run` (JIT dispatching to `aprender-compute-core`) against safe idiomatic Rust (`-C opt-level=3`) and portable C11 (`-O3`) at both portable defaults and native target flags, rolled out in three waves (`001–040`, `041–075`, `076–100`) under `FALSIFY-ZDEP-009` (anti-clone `Jaccard < 0.85`, output parity, and honest reporting of all `< 1.0x` losses).
