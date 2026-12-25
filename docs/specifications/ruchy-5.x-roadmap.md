---
title: Ruchy 5.x Next 10 Milestones Roadmap
version: "5.0.1"
status: active
epic: 451
reviewers:
  - claude-fable-5-2
  - claude-sonnet-5-5
  - roadmap-auditor
  - neon-provability
  - neon-software
  - neon-llms
  - neon-renderfarms
  - neon-wasm-simulation
  - neon-compiler
  - neon-language-designer
  - neon-flagship-proof-strategist
---

# Ruchy 5.x — Next 10 Milestones Roadmap (v6 — 11-Reviewer Quorum-Ratified)

**Baseline:** `paiml/ruchy` `main` at `0d9c5ef60` (`v5.0.0` published on crates.io & GitHub; `src/` = 27,884 LOC; `Cargo.lock` = 6 packages; `cargo llvm-cov` = 97.11% lines / 98.20% functions / 95.96% regions; JIT geomean = 3.84x x86-64, 4.39x arm64; 7/7 corpus contracts pass `pv validate`).

---

## 11-Reviewer Quorum Vote & Consensus

All 11 reviewers contributed high-convergence rulings folded into v6 below.

| Reviewer | Role / Lens | Verdict | Top Findings Folded into v6 |
|---|---|---|---|
| **Lane 1** | `claude-fable-5-2` (Adversarial) | **AMEND** | Move CI & Miri ahead of unsafe/WASM expansion; flip M6 gate to soundness (fact-oracle + must-not-prove); close all 6 `THREAT_MODEL.md` holes; fix SemVer; drop `atol`/`rtol` weakening & in-crate `tls`; defer Darwin `MAP_JIT` & make Books a parallel lane. |
| **Lane 2** | `claude-sonnet-5-5` (Quorum) | **AMEND** | Resolve M2 vs M5 deadlock; add seeded-wrong-theorem canary to Miri; pin CI tool checksums & MCP Inspector transcripts; enforce bit-identical M5; add S3 noninterference differential; audit README claims vs `THREAT_MODEL.md`. |
| **Lane 3** | Roadmap Auditor (`research`) | **AMEND** | Replace unrealistic 8.0x JIT / 99.5% line-cov targets with per-program floors & ≥ 98.0% + mutation bounds; include Decision 23 user Lean proof hooks in M7; scope WASM >10x size to non-prelude programs. |
| **Neon 1** | Provability Architect | **AMEND** | Caught **vacuous `.github/workflows/miri.yml`** (still pointing to deleted 4.x paths, 0 tests run); `#[repr(C)]` + `offset_of!` to eliminate `Rc`/`Vec` layout probe; 1:1 `sites.rs` obligation pairing; `prelude::PRIMS` secret-safety guard; negative canary PR. |
| **Neon 2** | Software Architect | **AMEND** | Proved `tests/suite/deps.rs` parses `Cargo.lock` directly (in-crate `tls` breaks 6-package invariant → isolate to optional `tools/ruchy-tls/` if ever needed); prune 7 dead 4.x workflows; enforce `src/` LOC `< 45k` total / `<= 2k` per file + submodule splits; tarball `< 2 MiB`. |
| **Neon 3** | LLMs Architect | **AMEND** | Caught cross-endpoint API key exfiltration via ambient `declassify authorization`; add endpoint-scoped secret binding + zeroize; fix `mcp_client.rs` chunked/SSE & JSON-RPC `id`; zero-WASI + fuel/memory bounds for LLM CodeAct sandboxing; `--format json` diagnostics & `ruchy grammar` export; LLM inference slice (`softmax`/`rmsnorm`/`silu`/`q4`). |
| **Neon 4** | Renderfarms Architect | **AMEND** | Cross-arch float-determinism matrix (no FMA contraction, canonical NaN); DRAM-streaming (≥ 64 MiB) GB/s + `u32` gather + low-variance (`IQR < 2%`) R4 harness; replace unconditional 1 GiB stack spawn (64 workers in 256 MiB `ulimit -v`); bit-for-bit reproducible `.wasm`/`.rs` (`--remap-path-prefix`, `BTreeMap`-only codegen). |
| **Neon 5** | WASM Simulation Architect | **AMEND** | Deterministic RC/freelist linear-memory allocator + CoW + iterative drop (1M-tick flat memory); `wasm32-unknown-unknown` Simulation Host ABI (`--export init,step`, zero-copy typed arrays, lockstep snapshot/restore, pause/resume fuel); `f32`+`f64` NaN + in-module `fmod`/`fmodf` + ban `relaxed-simd` (tested with `cranelift-nan-canonicalization=false`); native direct-WASM `philox`/`threefry` + explicit on-demand `aprender` WASM linking (no silent interpreter fallback); `gx10` arm64 WASM CI + 5-engine lockstep simulation benchmark. |
| **Neon 6** | Compiler Architect | **AMEND** | Closed missing **"faster to compile"** pillar (`tests/r3.rs` + `≥ 1M` IR ops/s in CI, demand-driven `RUNTIME` + dead-register folding, content-addressed per-function Lean proof cache); full 26-`Op` typed-IR & `Size`/`Fin` verifier enforced after every IR pass; strict `fusion → verify → oblige → vc → sites → emit` ordering + zero-`dyn Fn` `map`/`fold` + direct-`T` leaf fast-path; proof-carrying `core::hint::assert_unchecked` + irregular R4 kernels (CSR SpMV, `Fin n` gather); basic-block JIT `seen` tag-elision (`≥ 60%` fewer tag checks, numeric loops `≥ 8.0x`). |
| **Neon 7** | Language Designer (`~/src/rattle`) | **AMEND** | Borrowed 5 minimal, 3-skin-compatible Rattle ergonomics: optional **named contract clauses** (`requires small: ...`) & stable obligation IDs; **open-goal diagnostics** (`known_facts`, `lean_stub`) + `ruchy prove --only <prefix>`; inline **`prove <expr>`** proof-cut statements; inline loop **`invariant`/`decreases`** (unlocking `while` in `total`); **record type invariants** (`type Range := { ... } invariant lo <= hi`). Explicitly rejected separate `.antt` spec language, borrow checker/prophecies, and unchecked-by-default operators. |
| **Neon 8** | Flagship Proof Strategist | **AMEND** | Defined Ruchy's 2026 equivalent of Rattle's Doom & Linux — the **4-Demo Flagship Proof Portfolio (~490 LOC terse Ruchy)**, with **WASM Simulation (`lockstep-cosmos`)** selected as the **Crown Jewel** *(~110 LOC: 100k-tick `< 4 MiB` 0-WASI lockstep sim with 1 identical SHA-256 across all 5 engines)*, backed by `ruchy-llm`, `proved-solver`, and `airlock-mcp`. |

---

## Flagship Proof Portfolio (Ruchy's Equivalent of Rattle's Doom & Linux)

Rather than cloning Rattle's 1990s x86/OS-kernel lane, Ruchy 5.x proves the **2026 sovereign stack** in **~490 total LOC of terse Ruchy** with zero third-party crates (`Cargo.lock` == 6 packages), anchored by **Deterministic WASM Simulation (`lockstep-cosmos`)** as the Crown Jewel:

| Flagship Demo | Role | Unfair Ruchy Advantage | Milestones | Terse LOC | vs C / Rust |
|---|---|---|---|---:|---|
| **`lockstep-cosmos`** *(Crown Jewel)* | 100k-Tick `< 4 MiB` Deterministic WASM Sim | Native `philox`/`threefry` + `aprender` + canonical `f32`/`f64` IEEE-754 + 0-WASI browser/edge snapshot/restore + fuel pause/resume + **1 identical SHA-256** across all 5 engines | **M5 → M8** | ~110 | ~600–900 (6–8x) |
| **`ruchy-llm`** | Verified Bit-Identical Q4 Transformer + BPE Tokenizer | `aprender` ML slice + `Str` indexing + Lean-4.15.0 zero-check Rust + 5-engine SHA-256 + 0-WASI Browser WASM | **M6 → M7 → M8** | ~190 | ~700–2,000 (4–10x) |
| **`proved-solver`** | Zero-Check CSR SpMV + Preconditioned CG | `Fin n` + record invariants + `core::hint::assert_unchecked` beating idiomatic safe Rust (`Track 2 ≥ 1.05x`) | **M6 → M7 → M8** | ~85 | ~350–500 (4–6x) |
| **`airlock-mcp`** | Non-Interfering MCP Gateway + CodeAct Sandbox | Compile-time S3 secret non-interference + endpoint-scoped binding + 0-WASI sandbox + **byte-identical 3-skin IR** (`.ruchy`/`.yaml`/`.en`) | **M4 → M5 → M10** | ~105 | ~800–1,500 (8–14x) |

---

## Standing Gates (Required on Every Versioned Milestone)

1. **Living `THREAT_MODEL.md` Sync (`CLAUDE.md` Rule 3):** Every milestone PR touching `src/{wasm,rust,vc,oblige,sites,jit,mcp,mcp_http,verify}` must include a reviewed `THREAT_MODEL.md` diff listing claims added, closed, or still open, with updated test counts.
2. **Zero Third-Party Crates (`CLAUDE.md` Rule 1):** `cargo test --test suite deps` passes unchanged with `Cargo.lock` containing exactly **6 packages** (`ruchy` + 5 pinned `aprender-*` leaf crates, which only the tests use).
3. **Diet & Modularity Budget:** no cap on the total of `src/` (retired by the owner on 2026-12-22 for caps on build, compile and run performance), max single `.rs` file `<= 2,000 LOC`, `cargo package` tarball `< 2 MiB`.
4. **Books Compatibility Gate:** All 4 external book repos pass `--self-test` against the release candidate before crates.io publish.

---

## The 10 Milestones (`v5.0.1` → `v5.6.0`)

### M1 (`v5.0.1`) — Patch Publish & Hygiene
* **Scope:**
  * Publish `#449` + `#450` (YAML/Rattle README, new hero SVG, `pv SCHEMA-024` fix, `AGENTS.md`, `[profile.dev]` DWARF hygiene) to crates.io.
  * Reconcile stale `THREAT_MODEL.md` statements (*"before the 5.0.0 release"*, *"no arm64 back end yet"*, *"No check is removed yet"*) and audit README claims against `THREAT_MODEL.md`.
  * Archive/front-matter legacy 4.x `docs/specifications/` & `docs/roadmaps/` without deleting cited evidence, and prune the 7 dead 4.x `.github/workflows/*.yml` files.
  * Audit `Cargo.toml` `include` list so crates.io tarballs stay lean.
* **Exit Gate:** `ruchy 5.0.1` live on crates.io; clean-container `cargo install ruchy@5.0.1 --locked` + `--version`/verb smoke passes; `pmat comply check` exits `0` with no new path exemptions; 7/7 corpus contracts pass `pv validate`; `cargo package` tarball `< 2 MiB`; 0 stale claims in `THREAT_MODEL.md`.

---

### M2 *(CI only — no crate version bump)* — Always-On Proof, WASM, ARM64 & Non-Vacuous Miri CI
* **Scope:**
  * Promote existing `--ignored` gates into required `.github/workflows/ci.yml` `gate` jobs: pinned Lean `4.15.0` (`tests/vc.rs`, `tests/prelude_proofs.rs`), `wasmtime 51.0.2` (`tests/wasm.rs` on **both `x86_64-linux` and `gx10` `aarch64-linux`** using `wasm/runtime.pin`, plus a default 512 KiB stack job that flips to required-pass in M5), pinned `pv validate`, `ruchy transpile --check` on corpus, `tests/suite/secret_flows.rs`, **`tests/r3.rs` (edit-to-result `< cargo`, `hello < 10 ms`) + JIT compile-throughput check (`≥ 1M IR ops/s`)**, bounded Rust/WASM fuzzing, and `gx10` aarch64 JIT parity.
  * **Fix vacuous `.github/workflows/miri.yml`:** retarget from deleted 4.x `arena.rs`/`bytecode::vm` to 5.0 `src/jit/exe.rs` and Lean-proven `src/rust.rs` outputs with an anti-vacuity assertion (`executed_tests > 0`) and a **seeded-wrong-theorem canary** (intentional off-by-one in `vc.rs` that Miri/ASan must catch).
  * Pin tool checksums (Lean, `wasmtime`, `pv`) on amd64 and arm64; add CI line check (`<= 2k` per file).
* **Exit Gate:** green on its own pull request, and required from then on (no waiting for a number of green nights: owner ruling, 2026-12-24); negative canary PRs (introducing `sorry`, tampering a `.pv` contract, dropping a check, or running 0 Miri tests) fail `gate`; `executed_tests > 0` verified in Miri logs.

---

### M3 (`v5.0.2`) — Threat-Model Hole Closure & Soundness Tooling
* **Scope:**
  * **Close Emitted-Rust 1 GiB Stack Hole (`THREAT_MODEL.md` L67):** Replace unconditional `stack_size(1 << 30)` thread spawn in `src/rust.rs` with static per-function frame-budget accounting (or bounded heap-frame spill) so `MAX_CALL_DEPTH` / `MAX_STACK_REGISTERS` always exit status `3` with named `Fault` text before OS stack exhaustion.
  * **Close Hand-Made IR Verifier Hole (`THREAT_MODEL.md` L72):** Upgrade `src/verify.rs` into a full proof-carrying typed-IR verifier checking operand/result types across all 26 `Op` variants plus `Vec T n` / `Fin n` size-parameter scopes; enforce `Module::verify()` as a mandatory gate **after every IR pass** before `oblige`/`vc`/`rust`.
  * **Track Upstream `aprender` Defects (`THREAT_MODEL.md` L71):** File upstream `paiml/aprender` issues with minimal reproducers for every guarded panic defect and cite ticket IDs in `src/{aprender,fft,rand,tensor,sparse}.rs` and `THREAT_MODEL.md`.
  * **In-Tree Fuzzers (zero third-party crates, Rule 1 compliant):** Add in-tree fuzz harnesses for front-end, YAML/English skins, `json.rs`, `mcp.rs`, and `mcp_http.rs` with a kept regression corpus.
  * **S3 Noninterference & Mutation Bounds:** Add ≥ 20 paired-run S3 noninterference differential tests (`s1 != s2` produce identical stdout/status/fault/tool-trace) + compile-time guard on `prelude::PRIMS`; enforce mutation-survival bound on `vc.rs`, `total.rs`, `sites.rs`, `code.rs`, and `rust.rs` unsafe emitter.
* **Exit Gate:** Worst-case `MAX_STACK_REGISTERS × MAX_CALL_DEPTH` emitted-Rust stress test exits status `3` with named `Fault` (never SIGSEGV/abort); 64 concurrent transpiled workers succeed under `ulimit -v 262144` (256 MiB); ≥ 30 negative hand-crafted IR tests (all 26 `Op` variants, mismatched `Call` signatures, forged `Fin n`/`Vec T n` scopes) rejected by `Module::verify()` before `vc`/`rust`; all `aprender` workarounds cite upstream issue IDs; ≥ 10⁷ fuzzer inputs across targets with 0 panics; ≥ 20 S3 noninterference tests green; `cargo llvm-cov` ≥ 98.0% lines per target, `analyze_vacuous_tests == 0`, and 0 surviving mutants on targeted safety checks.

---

### M4 (`v5.1.0`) — `Str` Byte Indexing, Compile-Time Acceleration & LLM Diagnostics
* **Scope:**
  * Add `Str` byte indexing with full 4-engine parity (interpreter, x86-64/arm64 JIT, WASM, transpiled Rust) and bounds obligations in `src/vc.rs` / `ruchy prove`.
  * **Faster-to-Compile Pipeline (`src/rust.rs`, `src/cli.rs`, `src/vc.rs`):**
    1. Demand-driven `RUNTIME` emission (emit `read_file`/`write_file`/`secret_env`/`matches`/`zeros`/`fill`/`zip`/`each` only when referenced) + trivial copy-propagation / dead-register folding before Rust emission.
    2. Content-addressed per-function Lean proof cache keyed by `(Func::dump() SHA-256, LEAN_VERSION)` so editing one function never re-proves unchanged functions.
  * **LLM Codegen & Proof Ergonomics (borrowed from Rattle):**
    1. Optional **named contract clauses** (`requires small: n < 100` / `ensures sum: result == a + b`, plus YAML map & English `requiring small that ...`) generating stable obligation IDs (`f_ensures_sum`) instead of brittle positional `f#0` indices.
    2. `ruchy check --format json` and `ruchy prove --format json` (with `{goal_id, span, known_facts, conclusion, lean_stub}` on open goals) + **`ruchy prove --only <fn_prefix>`** (skipping unrelated functions), plus `ruchy grammar --yaml|--english` exporting machine-readable JSON Schema / GBNF for constrained decoding.
  * Add a YAML 1.2 subset-conformance test suite verifying every accepted `.yaml` has identical semantics under standard YAML parsing.
  * **Bit-for-Bit Reproducible Emission:** Normalize embedded source paths (`--remap-path-prefix` / basename) and enforce `BTreeMap`-only iteration in codegen (`src/rust.rs`, `src/wasm.rs`).
* **Exit Gate:** `Str` byte indexing passes parity & `prove` obligations across all 4 engines; emitted Rust for `def main : Int := 0` is `< 80` LOC and `rustc -O` compile time drops `≥ 20%` on `corpus/`; editing one function in a multi-function file or running `ruchy prove --only foo --format json` triggers `0` Lean invocations for unchanged/non-matching functions (verified with the fake-Lean canary in `tests/r3.rs`); inserting an unrelated clause above a named `ensures foo:` leaves its theorem ID unchanged; `--format json` validates against checked-in JSON Schema on 100% of `tests/suite/check.rs` & `tests/vc.rs` fixtures (with non-empty `known_facts` and `lean 4.15.0`-parseable `lean_stub` on all failing goals); exported grammars accept 100% of `corpus/*.{yaml,en}` and reject 100% of negative fixtures; transpiling corpus from two different absolute directory paths on x86-64 and arm64 yields identical SHA-256 hashes.

---

### M5 (`v5.2.0`) — Direct IR-to-WASM Simulation & Sandbox Emitter
* **Scope:**
  * Decompose `src/wasm.rs` → `src/wasm/{mod,emit,types}.rs` and implement direct typed-IR-to-WASM codegen, closing the 512 KiB `wasmtime` host-stack trap hole (`THREAT_MODEL.md`).
  * **Linear-Memory RC/Freelist Allocator, CoW & Iterative Drop:** Implement a deterministic, zero-dependency freelist + 32-bit refcounted linear-memory allocator with in-place CoW `SetIndex`/`SetField` (`rc == 1`) and bounded-stack iterative worklist drop; surface page-cap exhaustion as `Fault::Memory` (status `3`), never an opaque WASM trap.
  * **`wasm32-unknown-unknown` Simulation Host ABI & LLM CodeAct Sandbox:** Emit **0 WASI imports** (not even `fd_write` when `print` is unused) for pure modules; support `--export init,step` with flat scalar / linear-memory-handle ABI and exported `memory` for zero-copy JS (`Float64Array`/`Uint8Array`) & Rust views; enforce complete state containment in linear memory + WASM globals (for lockstep snapshot/restore); support deterministic fuel/step-budget pause & resume (`Ok` / `Paused` / `Fault(code)`) aligned with `MAX_CALL_DEPTH`/`MAX_STACK_REGISTERS`.
  * **Complete IEEE-754 Determinism:** Canonicalize **both** `f64` (`0x7ff8_0000_0000_0000`) and `f32` (`0x7fc0_0000`), emit in-module bit-exact `fmod`/`fmodf` for `BinOp::Rem`, statically ban all WASM `relaxed-simd` opcodes (`0xfd 0x100..=0x113`), and prove determinism under `wasmtime` with `cranelift-nan-canonicalization=false`.
  * **Native `philox`/`threefry` & Loud Refusal:** Emit `philox` (4x32-10) and `threefry` (4x64-20) natively in direct IR→WASM (~1 KiB pure integer ops, 0 WASI imports); **refuse loudly** at compile time on unlinked `aprender` prelude constructs (zero silent embedded-interpreter fallback).
  * Use differential testing between direct IR→WASM and the interpreter as an independent check on `src/code.rs`.
* **Exit Gate:**
  * Adversarial depth/register suite — including the **999-term sum inside 60 `if`s** repro — fires `MAX_CALL_DEPTH`/`MAX_STACK_REGISTERS` (status `3`) before any host-stack trap at default 512 KiB `wasmtime 51.0.2` stack.
  * 1,000,000-tick stateful simulation loop (`SetIndex`/`SetField`/`Variant`) completes under a **4 MiB** linear-memory cap with flat post-warmup `memory.size`, 0 leaked bytes on teardown, and oversized allocation returns `Fault::Memory` (status `3`).
  * `ruchy wasm --target wasm32-unknown-unknown` emits **0 WASI imports**, instantiates in bare `wasmtime` (no WASI) & JS `WebAssembly.instantiate`, passes **lockstep snapshot/restore** (ticks `0..500` snapshot → restore fresh instance → `500..1000` bit-identical memory SHA-256), and fuel-stepped execution (`1,000` steps/call) is bit-identical to unbudgeted execution.
  * All 2,222 float-edge pairs (including `f32`/`f64` `BinOp::Rem` on subnormals/±0/±inf/signed NaNs) are bit-identical (`to_bits()`) across interpreter, x86-64 WASM, and `gx10` arm64 WASM with `cranelift-nan-canonicalization=false`; static check confirms 0 `relaxed-simd` opcodes.
  * Direct-WASM `philox`/`threefry` passes all known-answer vectors + 100k counter sweep (`< 16 KiB`, 0 WASI imports); unlinked `aprender` calls fail with a named compile error; non-prelude pure `.wasm` size ≥ 10x smaller vs v5.0.0 baseline; bit-for-bit reproducible `.wasm` SHA-256 across hosts/paths; new `THREAT_MODEL.md` Trusted entry added.

---

### M6 (`v5.3.0`) — Full `aprender` Transpiler, Bit-Identical Fusion & Inference Slice
* **Scope:**
  * Decompose `src/rust.rs` → `src/rust/{mod,emit,fusion,aprender}.rs` and emit all `aprender 0.81.0` prelude primitives (`cholesky`, `lu`, `qr`, `fft`, `tensor`, `sparse`, `philox`, `threefry`) plus fused slice loops with `// PROOF: <id>`.
  * **Strict Pass Ordering & Zero-Overhead Codegen:** Enforce **IR transforms (`src/rust/fusion.rs`) → `Module::verify()` → `oblige` → `vc` → `sites` → `rust::emit_proven`** (proofs always target post-optimization IR). Fuse chained `zip`/`each` only for non-faulting floats or proven-non-faulting ints while preserving upfront length-mismatch checks; defunctionalize/specialize `map`/`fold` for known `FnRef`/`Closure` (zero `Rc<dyn Fn>`); emit `#[inline]` direct-`T` (non-`Result`, no `rt.enter`/`depth`/`regs` traffic) fast-path for proven-fault-free leaf functions.
  * **Strict Determinism (No Claim Weakening):** Pure Ruchy IR & fused slice loops MUST remain **bit-identical** to the interpreter across x86-64 and arm64 (forbid FMA contraction and float reassociation) and preserve exact fault order/identity. `philox`/`threefry` MUST be bit-identical across x86-64, arm64, and WASM. Any unavoidable `aprender` numerical ULP exception must be explicitly named and justified per primitive in `THREAT_MODEL.md`.
  * **LLM Inference Slice (zero third-party crates):** Add contract-verified `softmax`, `rmsnorm`, `silu`, and `i8`/`q4` dot/matvec with explicit shape & finiteness preconditions + `corpus/attention.ruchy`.
  * **On-Demand Static WASM Linking for `aprender`:** Provide explicit static WASM linking of the 5 dependency-free `aprender-*` leaf crates compiled for `wasm32-unknown-unknown` (no WASI, no embedded interpreter), keeping loud compile-time refusal for unlinked calls.
  * Run every prelude precondition-violation test against both interpreter and transpiled Rust.
* **Exit Gate:** `corpus/cholesky.ruchy`, `corpus/attention.ruchy`, and 100% of prelude tests transpile, compile cleanly with `rustc -O`, and match interpreter bit-identically (or within documented per-primitive `THREAT_MODEL.md` ULP exceptions); emitted Rust for known-function `map`/`fold` contains `0` `dyn Fn` calls and fused pipelines allocate `0` intermediate `Rc<Vec<T>>`s with 100% fault-order parity; `gx10` aarch64 check confirms `0` FMA-contraction divergence across 2,222 float edges; M6 statically linked `corpus/cholesky.ruchy` runs on `wasm32-unknown-unknown` at default 512 KiB stack matching interpreter; 100% of prelude precondition-violation tests return named `Fault`/`Err` (0 panics) in transpiled Rust; `cargo +nightly miri run` and ASan/UBSan report 0 findings on all emitted `unsafe` fused-slice outputs (`executed_unsafe > 0`).

---

### M7 (`v5.4.0`) — Sound Loop-Invariant Inference & Decision 23 Proofs (`--strict`)
* **Scope:**
  * Upgrade `src/vc.rs` with automatic loop-invariant/range inference (Decision 8), built-in precondition/contract (`requires`/`ensures`) proving, and Decision 23 user-supplied Lean proof hooks — with **zero contract weakening** and **zero added `requires`**.
  * **Rattle-Inspired Proof Surface Syntax (all 3 skins: `.ruchy`, `.yaml`, `.en`):**
    1. **Inline proof-cut statement (`prove <expr>`):** Evaluated as a runtime `Fault::Contract` check in interpreter/JIT/WASM and elided in `src/rust.rs` *only* when Lean proves it (1:1 paired in `src/sites.rs`), feeding intermediate facts to downstream obligations without altering public contracts.
    2. **Inline loop `invariant <expr>` & `decreases <expr>` on `for`/`while`:** Plain Ruchy expressions checked dynamically by the interpreter (powering the Dynamic Fact-Oracle) and proved inductively by Lean (`init`, `preserved`, `measure >= 0`, `measure' < measure`), unlocking `while` loops in `total` functions.
    3. **Record type invariants (`type Range := { lo : Int, hi : Int } invariant lo <= hi`):** Checked on construction and `SetField` across all 4 engines, proved and elided in `src/vc.rs`/`src/rust.rs` (fulfilling Decision 23 "facts in types" without repeating `requires` on every callee).
  * Close the count-only gap in `src/sites.rs` with 1:1 site-to-obligation pairing; ban `native_decide` and keep the fixed Lean axiom allowlist.
  * **Proof-Carrying LLVM Hints (`assert_unchecked`):** Emit `/* PROOF: <id> */ unsafe { core::hint::assert_unchecked(h_a.len() == h_b.len()); }` for Lean-proven equal-length `held` slices (1:1 verified in `src/sites.rs`, zero unbacked hints) to unlock LLVM SLP/loop auto-vectorization.
  * **Soundness-First Safeguards (Proving Nothing False):**
    1. **Dynamic Fact-Oracle:** Debug-transpile / interpreter instrumentation asserting every fact emitted by `vc.rs` (branch guards, loop bounds, inferred invariants, `Vec`/`Fin` lengths) holds dynamically at runtime.
    2. **Adversarial False-Contract & Meaning-Gap Refusal Suite:** Negative tests Lean/checker *must* refuse (off-by-one invariants, accumulator overflow, bound mutated in body, `break`, replaced vector, `Int`-vs-`Nat` coercion traps, `Fin` length forgery), with a mutation check proving weakening an invariant turns tests red.
    3. Inductive steps of inferred invariants must be proved by Lean, never trusted facts.
* **Exit Gate:** 0 fact-oracle violations over ≥ 2,000 `tests/fuzz.rs` seeds; 100% of ≥ 25 adversarial false-contract/meaning-gap tests refused (including false `prove`, off-by-one loop `invariant`, non-decreasing `decreases`, and violated record `invariant`); a `total` function with a `while` + `invariant` + `decreases` passes `ruchy prove --strict`, a true `prove` cut discharges ≥ 2 downstream obligations with `0` runtime checks in `emit_proven`, and a callee taking a `Range` proves `r.lo <= r.hi` with `0` added `requires`; `git diff corpus/` confirms 0 added `requires` or weakened `ensures`; all frozen benchmark programs pass `ruchy prove --strict` with 0 fallen-back obligations under Lean 4.15.0; every emitted `assert_unchecked` is 1:1 paired in `sites.rs` and LLVM `-C remark=loop-vectorize` confirms auto-vectorization on `dot`, `stencil`, and fused pipelines; 0 Miri/ASan/UBSan findings on every newly proven `unsafe` site.

---

### M8 *(Audit Tag — no crate bump unless harness fixes land as `v5.4.1`)* — R4 Full Benchmark Freeze & Two-Reviewer Sign-Off
* **Scope:**
  * **Freeze benchmark list by SHA-256 *before* measuring** (preventing post-hoc tuning): numeric kernels, `u32`-index & `Fin n` gather, **CSR SpMV** (irregular access where safe Rust cannot elide checks), ≥ 64 MiB DRAM-streaming bandwidth kernels, string-parser (`Str` byte indexing), fused vector pipeline, `aprender` pipeline, `corpus/attention.ruchy`, and a **100,000-tick WASM Deterministic Simulation Benchmark** (`corpus/sim_montecarlo.ruchy` / `corpus/sim_nbody.ruchy` using `philox`/`threefry` + `Vec f64` updates), plus Track 2 references.
  * Separate kernel timing from process startup; define a written statistical measurement protocol (quiet host `load < 1.0`, pinned CPU core, fixed governor, 10 runs, relative IQR `< 2%`).
  * Obtain two non-author sign-offs recorded as git receipts at the frozen head SHA.
* **Exit Gate:** Frozen R4 set (hash-locked before runs) passes on quiet, pinned x86-64 and `gx10` with relative IQR `< 2%` on every benchmark; Track 1 geomean `≥ 1.00x` (floor `≥ 0.97x`), Track 2 geomean `≥ 1.05x` on irregular/pipeline kernels (`≥ 1.02x` overall), and DRAM-streaming memory-bandwidth parity `≥ 0.97x` GB/s; frozen 100k-tick simulation benchmark runs under ≤ 4 MiB linear memory with `≥ 10x` speedup over v5.0.0 embedded-interpreter WASM and produces **one identical SHA-256 final-state hash** across all 5 engines (interpreter, x86-64 JIT, arm64 JIT, x86-64 WASM, arm64 WASM); two non-author review receipts committed in git.

---

### M9 (`v5.5.0`) — `#[repr(C)]` Aggregate ABI & Native JIT for Records/Variants/Closures (Linux)
* **Scope:**
  * **Close `Rc`/`Vec` Layout-Probe Hole (`THREAT_MODEL.md` L70) FIRST:** Delete `src/jit/exe.rs::shape()` heuristic probing; replace JIT-visible aggregates (`Agg`, `Variant`, `FnVal` in `src/value.rs`) with an explicit zero-dependency `#[repr(C)]` refcounted buffer header whose offsets are statically verified via `core::mem::offset_of!`, and run all CoW/drop operations (including iterative deep-tree drop) under Miri.
  * Decompose `src/jit.rs` → `src/jit/{mod,x64,a64,exe}.rs`, compile records, variants, `match`, and closures natively on x86-64 Linux and arm64 Linux (`gx10`), and **extend `seen` tag-elision across straight-line basic blocks** + keep loop-carried scalar registers live across `For` inner bodies with exact frame writeback on side-exit (preserving single-pass compile speed). *(Darwin `MAP_JIT` deferred to a dedicated post-5.6 platform milestone due to W^X `unsafe` surface.)*
  * Extend `tests/fuzz.rs` generator to emit `Str`, records, variants, and function values as parameters and results; add per-template differential tests and obtain a **signed non-author human review of the JIT templates** (`THREAT_MODEL.md` L59/L89).
* **Exit Gate:** `exe::shape()` deleted and `offset_of!` assertions + Miri CoW/drop tests green (0 UB); static codegen test confirms `≥ 60%` fewer redundant tag-check instructions in `loop`/`float`/`dot` inner blocks; JIT geomean `≥ 5.5x` (numeric-loop subset `≥ 8.0x`) on quiet x86-64 and `gx10`, with **no corpus program `< 1.0x`** and **no non-prelude corpus program `< 3.0x`** (R5 startup `< 10 ms` and `≥ 1M` IR ops/s preserved); extended `tests/fuzz.rs` 100% OSR/deopt parity across interpreter and both JITs; signed non-author JIT template review recorded in PR; `THREAT_MODEL.md` layout-probe hole marked closed.

---

### M10 (`v5.6.0`) — Hardened MCP Streamable HTTP & Agent Security
* **Scope:**
  * **Close MCP Security & DoS Holes FIRST (before adding long-lived SSE/sessions):**
    1. Replace ambient `declassify authorization` with **endpoint-scoped secret binding** (bound to a specific declared `tool` target) + zeroize token buffers on drop (no stderr token leak).
    2. Add configurable **per-call tool execution deadlines** (`--timeout-ms` / `--max-steps` / `--max-heap-bytes` uniform across `run`, `wasm`, `serve`), MCP `notifications/cancelled`, panicked worker thread respawn, and pre-auth connection cap.
    3. Upgrade `src/mcp_client.rs` to strictly validate JSON-RPC `id`/`jsonrpc` and decode `Transfer-Encoding: chunked` and `text/event-stream` SSE responses; test server-to-tool forwarding explicitly (or refuse cleanly).
  * Complete MCP Streamable HTTP (`GET` SSE streams, session lifecycle, `initialize`, `MCP-Protocol-Version`, tool `annotations`: `readOnlyHint`/`destructiveHint`/`idempotentHint`).
  * **No in-crate `tls`:** Root `ruchy` remains loopback-only and 100% std-only (`Cargo.lock` == 6 packages forever). Optional TLS is deferred to a workspace-excluded `tools/ruchy-tls/` companion proxy if requested.
* **Exit Gate:** `tests/suite/secret_flows.rs` proves a `secret Str` bound to Tool A is compile-time rejected and never transmitted to Tool B; 16 concurrent infinite-loop tool calls terminate within `2 × call_deadline` and subsequent valid calls return `200 OK`; pre-auth connection flood cannot starve authenticated callers; `src/mcp_client.rs` passes chunked JSON, SSE frame, and mismatched-`id` (`Err`) tests; pinned MCP Inspector conformance suite & recorded Claude Code transcript replay pass in CI; `cargo test --test suite deps` passes with 6 packages in `Cargo.lock`.

---

## Continuous Parallel Lane (Unversioned — Gated into Every `v5.x` Release)

* **5.x Book & Tutorial Ecosystem:** Expand `ruchy-book` (20+ chapters), `ruchy-cookbook` (50+ recipes), `ruchy-cli-tools-book` (real Unix + MCP tools), and `rosetta-ruchy` (25+ verified algorithms).
* **Gate:** Every `v5.x` release candidate triggers `--self-test` + live `ruchy` CI across all 4 repos before crates.io publish.

## Explicitly Deferred Beyond This Horizon

1. **Darwin `MAP_JIT` (`mini`):** Dedicated platform milestone with its own W^X / `pthread_jit_write_protect` `unsafe` audit and `THREAT_MODEL.md` entry.
2. **Optional TLS (`tools/ruchy-tls/`):** Workspace-excluded companion proxy with its own `Cargo.lock` (only if remote non-loopback MCP is requested, preserving root `Cargo.lock` == 6 packages).
3. **Independent Second Front-End Reader (Decision 24):** Separate verification project after v5.6.0.

## Explicitly Do NOT Borrow from Rattle (Guardrails)

1. **No separate spec/proof language (`*.antt`) or `ghost { from .. use .. }` imports:** Contracts stay executable Ruchy expressions across `.ruchy`, `.yaml`, and `.en` (Rule 2: interpreter is spec); Lean 4 remains a build-time backend + minimal Decision 23 escape hatch.
2. **No linear-by-default types, borrow checker (`&`/`&mut`/`&pin mut`), or reference prophecies (`.now`/`.old`/`.new`):** Value semantics + deterministic CoW (`rc == 1` in-place mutation) keeps Ruchy terse and alias-free.
3. **No unchecked-by-default operators (`a + b`/`a[i]` UB if unproved), multi-dialect flags, or `proved = False`:** Single-dialect `Checked` (runtime fault) → `Proven` (Lean-verified elision) upholds Rules 2 & 3 unconditionally.
