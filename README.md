<div align="center">

<img src=".github/ruchy-hero.svg" alt="ruchy" width="800">

<h1>Ruchy 5.0</h1>

[![CI](https://github.com/paiml/ruchy/actions/workflows/ci.yml/badge.svg)](https://github.com/paiml/ruchy/actions/workflows/ci.yml)
[![Crates.io](https://img.shields.io/crates/v/ruchy.svg)](https://crates.io/crates/ruchy)
[![Documentation](https://docs.rs/ruchy/badge.svg)](https://docs.rs/ruchy)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-yellow.svg)](LICENSE)

</div>

Ruchy 5.0 is a terse, provable scripting language for the sovereign stack —
built with the goal of being **faster, safer, and quicker to iterate in than
Rust**, compiling to std-only Rust with `aprender` built in and **zero
third-party crates** in the build. Write programs in **terse syntax, YAML, or
controlled English grammar (written `.en` & spoken-style `.voice`)** — all lower to one typed IR driving four execution
engines: a register bytecode interpreter, an in-house template JIT (x86-64 and
arm64 Linux), a WebAssembly emitter, and a Rust transpiler with Lean 4.15.0
obligations and `pv` contracts.

> **Breaking change from 4.x and `5.0.0-beta.*`:** Ruchy `5.0.0` is a complete
> language rewrite specified in
> [`docs/specifications/ruchy-5.0-diet.md`](docs/specifications/ruchy-5.0-diet.md).
> Because Cargo treats `^5.0.0-beta.3` as matching `5.0.0` (and plain
> `cargo install ruchy` installs `5.0.0`), users depending on the old grammar
> must pin `=5.0.0-beta.3` or `4.2.1`. There is no migration tool.

## Quick start

```bash
ruchy run corpus/calls.ruchy
ruchy run corpus/calls.yaml
ruchy check corpus/loop.ruchy
ruchy prove corpus/vector.ruchy
ruchy transpile corpus/float.ruchy
```

## YAML-Based Coding

YAML is a first-class input skin in Ruchy 5.0: declare functions, typed
arguments, contracts, and MCP tools as structured YAML (`corpus/calls.yaml`) and
lower to the **byte-identical typed IR** as terse `.ruchy` (as well as written
`.en` and spoken-style `.voice` plain-text transcripts — `.voice` is text, not audio; pipe speech-to-text output into a `.voice` file):

```yaml
def: fib
args: {n: Int}
returns: Int
body: if n < 2 then n else fib (n - 1) + fib (n - 2)
---
def: main
returns: Int
body: fib 27
```

Run, prove, or transpile YAML directly: `ruchy run corpus/calls.yaml` (prints
`196418`, identical to `corpus/calls.ruchy`).

## Examples (100% Verified by `tests/readme_contract.rs`)

Every fenced code block in this README is dynamically extracted and diffed
verbatim against its file on disk in CI (`tests/readme_contract.rs`), then
verified with `ruchy check`, `ruchy run` (matching `.out`), `ruchy prove`
(listing obligations), `ruchy transpile --out` (emitting std-only `.rs`, Lean
`.lean`, and `pv` `.contract.yaml`), and `rustc` compiling the emitted Rust
(plus gated `pv validate` and Lean `4.15.0` proof checks).

Recursive functions (`corpus/calls.ruchy`):

```ruchy
def fib (n : Int) : Int := if n < 2 then n else fib (n - 1) + fib (n - 2)
def main : Int := fib 27
```

Loops (`corpus/loop.ruchy`):

```ruchy
def main : Int :=
  let mut acc := 0
  for i in 0..5000000 do
    acc := acc + i * 3 - i / 7 + i % 5
  acc
```

Vectors and floating point (`corpus/vector.ruchy`):

```ruchy
def main : f64 :=
  let mut xs := zeros 1000
  let mut acc := 0.0
  for round in 0..500 do
    for i in 0..1000 do
      xs[i] := xs[i] * 0.5 + 1.0
      acc := acc + xs[i]
  acc
```

## Design Principles (Inspired by [Rattle](https://github.com/anthropics/rattle))

- **The interpreter is the specification.** Every back end (JIT, WASM,
  transpiled Rust) is held to one claim: it prints what the interpreter prints
  and ends with the same status and fault.
- **No pass by weakening a claim.** No weaker contract, no stronger `requires`,
  no omitted check without a discharged Lean 4.15.0 proof, and no switch that
  skips a proof.
- **Explicit threat model.** [`THREAT_MODEL.md`](THREAT_MODEL.md) states what a
  proven program guarantees, what is trusted, every known hole, and exact
  test/fuzz counts.

## Commands

| Command | Description |
|---------|-------------|
| `ruchy run <file>` | Run a program (`.ruchy`, `.yaml`, `.en`, `.voice`) via JIT/VM (`--engine vm\|jit`, `--policy <file.apr>`) |
| `ruchy check <file>` | Type, taint, totality, and contract check |
| `ruchy ir <file>` | Print canonical typed IR |
| `ruchy prove <file>` | List and discharge obligations (Lean 4.15.0 when `RUCHY_LEAN` is set) |
| `ruchy transpile <file>` | Emit std-only Rust (plus Lean + `pv` contract with `--out`). Supports **120 built-ins (100% of all `aprender 0.82.0` scientific built-ins + full WebAssembly 1.0 MVP FP hardware set + 7 zero-FMA deterministic transcendentals + `threefry_f64`)** including multi-stage `sum`/`map`/`fold` fusion, all `aprender-solve` (Cholesky/LU/QR/BLAS-3 `syrk`/`syr2k`/`trmm`/`symm`/`trsm`), all `aprender-fft`, bit-exact `philox`/`threefry`/`threefry_f64`, all `aprender-sparse`, all `aprender-tensor`, deterministic `exp_f64`/`ln_f64`/`sin_f64`/`cos_f64`/`tanh_f64`/`atan2_f64`/`pow_f64`/`sqrt_f64`/`abs_f64`/`ceil_f64`/`floor_f64`/`trunc_f64`/`nearest_f64`/`min_f64`/`max_f64`/`copysign_f64`, `zeros`, `fill`, `fin`, `nat`, numeric casts, `print`, and `io`/`secret` primitives (see `THREAT_MODEL.md`) |
| `ruchy bench <file>` | Built-in median-of-11 interpreter vs JIT (plus transpiled `rustc -O` with `--rust`) benchmark with automatic parity verification (`--format json` supported) |
| `ruchy wasm <file>` | Emit a WebAssembly module for `pure` programs (requires `RUCHY_WASM_RUNTIME`, built via `wasm/build.sh`) |
| `ruchy serve <file>` | Serve `tool` functions over MCP (stdio or loopback HTTP) |
| `ruchy test <file>` | Run `test_*` functions in fresh states |
| `ruchy build <file>` | Transpile and compile a standalone native binary via `rustc` (`-o <out>`, `--prove` for Lean 4.15.0 check elimination, `--size`, `--native`, `--asm`) |
| `ruchy bake <file>` | Bake (`--out <dir>` / `--archive <file.tar>` / `--html <out.html>` / `--dir <src> --out <out>`) or tamper-verify (`--verify` / `--verify-dir <out>` / `--stats <out>`) deterministic, content-addressed `< 4 KiB` zero-WASI bundles (`ruchy-sim-bake-v1`) |
| `ruchy lm <flag>` | Embedded deterministic causal Transformer LM (`--init`, `--pretrain`, `--eval`, `--complete`, `--serve-teacher`, and real two-binary stdio JSON-RPC `--self-play` with RLVR oracle & monotonic held-out `.apr` promotion) |
| `ruchy policy <flag>` | Self-test (`--self-test`), emit (`--emit`), SHA-256 verify (`--verify`), ridge-update (`--observe`), select (`--select`), benchmark-train (`--train` / `--train-dir`), JSON-inspect (`--inspect`), Stage-A parity-eval (`--eval`), promotion-diff (`--diff`), atomic promotion gate (`--promote`), or adaptive EXP3 differential fuzzer (`--fuzz <rounds>`) `.apr` Untrusted Hint RL policy bundles |


## Millennial YAML & Septemmillennial Sovereign Ecosystem (`v5.1400.0`, `aprender 0.82.0`)

- **7,000+ Flagship `< 4 KiB` Zero-WASI Simulations (`examples/wasm/`):** Every simulation compiles directly to standalone WebAssembly 1.0 (`< 4,096 B`, zero WASI imports) with **0-ULP bit-exact 4-way parity** across VM, x86-64/ARM64 JIT, Direct WASM (`wasmtime`), and transpiled Rust.
- **1,000+ Pure-YAML Provable Games & ML Kernels (`examples/yaml/`):** Interactive games (`breakout_game.yaml`, `pong_game.yaml`, `lander_game.yaml`, `flappy_game.yaml`, `turret_game.yaml`, `asteroids_game.yaml`, `snake_game.yaml`, `tetris_gravity_game.yaml`, `racer_drift_game.yaml`, `space_invaders_game.yaml`, `pinball_flipper_game.yaml`, ...) and ML inference/fine-tuning kernels (`kernel_rmsnorm.yaml`, `kernel_softmax.yaml`, `kernel_matmul.yaml`, `kernel_attention.yaml`, `kernel_lora_forward.yaml`, `kernel_gelu.yaml`, `kernel_layernorm.yaml`, `kernel_swiglu.yaml`, `kernel_rope.yaml`, `kernel_adamw_step.yaml`, `kernel_flash_online_max.yaml`, `kernel_dpo_loss.yaml`, ...), all `export: true` and batch-baked & tamper-verified via `ruchy bake --dir` / `--verify-dir`.
- **120 Transpiled Built-ins & Zero-`libm`, Zero-FMA Deterministic Math/PRNG Basis:** Complete **18/18** WebAssembly 1.0 MVP floating-point hardware instruction set (`f64` & `f32`) + mixed-precision `f32_to_f64`/`f64_to_f32` + deterministic `exp_f64`, `exp2_f64`, `ln_f64`, `log2_f64`, `log10_f64`, `sin_f64`, `cos_f64`, `tan_f64`, `tanh_f64`, `sinh_f64`, `cosh_f64`, `atan2_f64`, `atan_f64`, `asin_f64`, `acos_f64`, `pow_f64`, `cbrt_f64`, `hypot_f64`/`hypot_f32`, `expm1_f64`, `ln1p_f64`, `erf_f64`, `gelu_f64`, `silu_f64`, `sigmoid_f64`, `softplus_f64`, `sign_f64`, `relu_f64`/`relu_f32`, `clamp_f64`/`clamp_f32`, `lerp_f64`/`lerp_f32`, `smoothstep_f64`/`smoothstep_f32`, `threefry`, and `threefry_f64` verified against Random123 SC'11, SciPy, and NumPy golden vectors (`tests/p3_competitor_golden_vectors.rs`).
- **Closed-Loop Self-Improving `.apr` RL Policy (`src/policy.rs`, `.github/workflows/self-improve-policy.yml`):** Ridge LinUCB (dogfooding `aprender-solve 0.82.0` Cholesky) + Root-Cause-Deduped EXP3 adaptive fuzzer, strictly gated by Stage-A correctness invariants (`ruchy policy --self-test`, `--train`, `--train-dir`, `--inspect`, `--eval`, `--diff`, `--promote`, `--fuzz`, and `ruchy run --policy <file.apr>`).

## Embedded Deterministic LM, Two-Binary Self-Play & Hugging Face Publishing

- **Embedded Causal Transformer LM (`ruchy lm`, `src/lm/`, zero new dependencies):** The `ruchy` binary itself embeds a compact causal Transformer trained with zero-FMA `det_math` (`exp_f64`, `ln_f64`, `sqrt_f64`, `tanh_f64`) and single-threaded reductions. Analytic `backward()` is verified against `f64` central-difference numerical gradients (`< 1e-6` relative error across all 9 parameter tensors) plus 3 planted-bug falsifiers, and produces **byte-identical `.apr` SHA-256 weights across x86-64 (`intel`) and ARM64 (`gx10`)** (`87debb3371b057d0da1b9fb21f31434c6db6d34f172fb97ca3b0c0fea6417c2f` after 16 steps on `corpus/`).
- **Two+ `ruchy` Binaries Teaching Each Other (`ruchy lm --self-play --emit-dir <dir> [--strict]`):** Spawns a second `ruchy` child process (`ruchy lm --serve-teacher <teacher.apr>`) over stdio JSON-RPC, evaluates proposals against an anti-hack RLVR oracle (`R = A * (1 + 0.15 * concise + 0.10 * lean_proved)` bounded in `[1.0, 1.25]`), and emits all **5 artifacts per round** (`.ruchy`, `.rs`, `.lean`, `.rt`, `.contract.yaml`) plus a SHA-256-sealed `triples.jsonl` recording explicit per-artifact trust statuses (`vm-jit-parity`, `proved-elided`/`emitted-checked`, `proved`/`no-obligations`/`emitted-unchecked`, `stub-unchecked`/`stub-checked`, `schema-checked` — see [`THREAT_MODEL.md`](THREAT_MODEL.md)), monotonically promoting `.apr` checkpoints only on strict held-out loss improvement.
- **Periodic Hugging Face Publishing & Mandatory Pre-Release Learning:** `scripts/export-hf-bundle.sh` (with `--self-test`, `--triples <dir>`, and anti-vacuity) packages deterministic, SHA-256-sealed Hugging Face model (`.apr`) + **1,116+ repository source corpus** + 5-tuple self-play dataset (`.jsonl`) bundles with model/dataset cards and `MANIFEST.sha256` (uploading automatically when `HF_TOKEN` and `HF_REPO` are set). `scripts/publish-crates.sh` enforces **AT MOST once/day** deploys (`scripts/deploy-cadence-gate.sh`) and **always runs pre-release teaching/learning (`ruchy lm --self-play --emit-dir` + `ruchy policy --train` + Hugging Face bundle export)** before any crates.io release.
- **Faster, Smaller, Safer Generated Rust (`ruchy build`, `examples/vs_rust/`, & `benchmarks/vs_rust_hot/`):** Reproducible **60 balanced verified pairs (240 files = 5 × 12 mechanisms, Jaccard `< 0.85` anti-clone gated)** against Naive, Idiomatic Safe, and Expert `unsafe` Rust baselines in [`docs/benchmarks/vs-rust-table.md`](docs/benchmarks/vs-rust-table.md) (Direct WASM `429 B–1,706 B`, `--size` ELF `276–304 KiB` [`opt-z, lto=fat, panic=abort, strip=symbols`] vs `4.4 MiB` default unstripped `rustc -O`, `0` panics, `debug_assert!` beside every Lean-proven `get_unchecked`) plus **10 dual-host median-of-11 hot-loop kernels (40 sealed sources)** in [`docs/benchmarks/vs-rust-speedup.json`](docs/benchmarks/vs-rust-speedup.json) (reproducible via `scripts/bench-vs-rust-hot.sh`; `x86_64` `--prove` wins include `lut_mix_hot` 2.07x/1.33x, `conv3_hot` 1.17x/2.83x, `gather_hot` 1.96x/2.25x, `stencil_hot` 1.99x, `sbox_hot` 1.23x/1.19x, `palette_hot` 1.29x/1.58x, `biquad_tap_hot` 3.33x vs Idiomatic; `aarch64` unproved `div_hot` 2.69x vs Naive / 2.67x vs Idiomatic / 3.04x vs Expert — full JSON includes all losses where unproved `aarch64` or Expert `unsafe` Rust is faster) and cross-arch bit-exact 5-artifact self-play receipts in [`docs/benchmarks/cross-arch-self-play-receipt.json`](docs/benchmarks/cross-arch-self-play-receipt.json).

## Documentation and Books

- Threat model & TCB: [`THREAT_MODEL.md`](THREAT_MODEL.md)
- Verified tutorials: [`docs/tutorials/README.md`](docs/tutorials/README.md)
- Books (5.0.0): [`ruchy-book`](https://github.com/paiml/ruchy-book),
  [`ruchy-cookbook`](https://github.com/paiml/ruchy-cookbook),
  [`ruchy-cli-tools-book`](https://github.com/paiml/ruchy-cli-tools-book),
  [`rosetta-ruchy`](https://github.com/paiml/rosetta-ruchy)
