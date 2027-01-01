<div align="center">

<img src=".github/ruchy-hero.svg" alt="ruchy" width="800">

<h1>Ruchy 5.0</h1>

[![CI](https://github.com/paiml/ruchy/actions/workflows/ci.yml/badge.svg)](https://github.com/paiml/ruchy/actions/workflows/ci.yml)
[![Crates.io](https://img.shields.io/crates/v/ruchy.svg)](https://crates.io/crates/ruchy)
[![Documentation](https://docs.rs/ruchy/badge.svg)](https://docs.rs/ruchy)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-yellow.svg)](LICENSE)

</div>

Ruchy 5.0 is a terse, provable scripting language and native compiler (`v5.23.0`) with `aprender 0.82.0` built in and **zero third-party crates** (`Cargo.lock == 6`). Write in **terse `.ruchy`, structured `.yaml`, or controlled English (`.en` / `.voice` text)** — all lower to one typed IR targeting a VM, x86-64/ARM64 JIT, Direct WASM, and Lean 4.37.1-verified Rust.

> **Breaking change from 4.x and `5.0.0-beta.*`:** Ruchy `5.0` is a rewrite specified in [`docs/specifications/ruchy-5.0-diet.md`](docs/specifications/ruchy-5.0-diet.md). Cargo matches `^5.0.0-beta.3` to `5.0.0`, so legacy users must pin `=5.0.0-beta.3` or `4.2.1`.

## Quick start

```bash
ruchy run corpus/calls.ruchy
ruchy run corpus/calls.yaml
ruchy check corpus/loop.ruchy
ruchy prove corpus/vector.ruchy
ruchy transpile corpus/float.ruchy
```

## YAML & Surface Skins

YAML is a first-class input skin (`corpus/calls.yaml`) lowering to byte-identical typed IR as `.ruchy`, `.en`, and `.voice` (`.voice` is plain text from speech-to-text, not audio):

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

`ruchy run corpus/calls.yaml` prints `196418`, identical to `corpus/calls.ruchy`.

## Examples

Every fenced block below is diffed verbatim against `corpus/` in CI (`tests/readme_contract.rs`) and verified with `check`, `run`, `prove`, `transpile --out`, and `rustc`:

```ruchy
def fib (n : Int) : Int := if n < 2 then n else fib (n - 1) + fib (n - 2)
def main : Int := fib 27
```

```ruchy
def main : Int :=
  let mut acc := 0
  for i in 0..5000000 do
    acc := acc + i * 3 - i / 7 + i % 5
  acc
```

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

## Commands

| Command | Description |
|---------|-------------|
| `ruchy run <file>` | Run `.ruchy`, `.yaml`, `.en`, or `.voice` via JIT or VM (`--engine vm\|jit`, `--policy`) |
| `ruchy check <file>` | Type, taint (`secret`), totality, and contract check |
| `ruchy ir <file>` | Print canonical typed IR |
| `ruchy prove <file>` | Discharge arithmetic/bounds obligations via Lean 4.37.1 (`RUCHY_LEAN`) |
| `ruchy transpile <file>` | Emit std-only Rust (+ `.lean` and `pv` `.contract.yaml` with `--out`; 124 built-ins) |
| `ruchy build <file>` | Compile standalone native binary via `rustc` (`--prove`, `--strict`, `--size`, `--native`) |
| `ruchy replace <file.ruchy>:<def> <file.rs>:<fn>` | Replace a function of any Rust file with a faster one from Ruchy (`--report`, `--check`, `--avx2`, `--asm`, `--ptx`) |
| `ruchy judge <program> <recipe>` | Prove with Lean that a faster version gives the same for every input, then time both |
| `ruchy bake <file>` | Bake & SHA-256 verify `< 4 KiB` Direct WASM or offline HTML5 Canvas (`--html`) |
| `ruchy wasm <file>` | Emit Direct WASM (`--direct`) or WASI module (`RUCHY_WASM_RUNTIME`) |
| `ruchy bench <file>` | Median-of-11 VM vs JIT (and `--rust`) benchmark with parity check |
| `ruchy test <file>` | Run `test_*` functions in fresh interpreter states |
| `ruchy serve <file>` | Serve `tool` functions over MCP (stdio or loopback HTTP) |
| `ruchy lm <flag>` | Experimental embedded deterministic Transformer LM (`--pretrain`, `--self-play --emit-dir`) |
| `ruchy policy <flag>` | Self-improving `.apr` LinUCB/EXP3 policy (`--train`, `--eval`, `--promote`, `--fuzz`) |

## Architecture & Verification

Design principles inspired by [Rattle](https://github.com/anthropics/rattle) and enforced by [`contracts/readme-shape.shacl.ttl`](contracts/readme-shape.shacl.ttl):

- **Interpreter as specification:** VM, x86-64/ARM64 JIT, Direct WASM, and transpiled Rust must match stdout, status, and faults.
- **No claim weakening:** Checks are elided only when Lean 4.37.1 proves them (with `debug_assert!` defense-in-depth); `sites::check` and `oblige::secret` gate all emit paths.
- **Zero third-party crates:** an installed `ruchy` has no dependencies; `Cargo.lock` holds strictly `ruchy` plus the 5 `aprender 0.82.0` leaf crates its tests compare with (`tests/suite/deps.rs`); no file in `src/` is over `2,000` lines.
- **Deterministic zero-`libm` math:** 124 transpiled built-ins with 0-ULP 4-way parity verified across x86-64 and ARM64 (`fma_f32` is Rust's own `mul_add`).
- **Pure-YAML WASM & HTML bake:** 1,021 YAML modules (168 kinds) and 7,000 Direct WASM programs below 4 KiB (1,113 kinds) in `examples/`. Those of one kind differ only in numbers and stand in `variants.txt`.

## Benchmarks & Self-Play

- **Faster functions in your own Rust:** [`examples/replace`](examples/replace) is a crate without any dependency, two of whose functions `ruchy replace` wrote.
- **AVX2 where the processor has it:** `--avx2` compiles the same safe Rust a second time and asks at run time. A text's numbers were added twice as fast as by the best body without.
- **Also PTX and machine code:** `--ptx` writes GPU kernels; `--asm` writes code Lean proves to the byte, for two functions so far. Its gain is the proof: Rust built for AVX2 is about as fast.
- **60 balanced Rust comparisons:** 240 files (`examples/vs_rust/`, Jaccard `< 0.85`) sealed in [`docs/benchmarks/vs-rust-table.md`](docs/benchmarks/vs-rust-table.md) (`--size` ELF `276–304 KiB` vs default unstripped `rustc -O` `4.4 MiB`).
- **10 dual-host hot-loop kernels:** 40 sealed sources in [`docs/benchmarks/vs-rust-speedup.json`](docs/benchmarks/vs-rust-speedup.json) (`scripts/bench-vs-rust-hot.sh`, including both `--prove` wins and unproved/Expert losses).
- **Self-play LM (experimental):** the committed scorecard solves 0/300 sealed tasks, trained and control alike: [`docs/benchmarks/self-play-scorecard.json`](docs/benchmarks/self-play-scorecard.json).
- **Against the best safe Rust by the rules of `bench/r4` (arm64):** 1.008 times as fast. That meets the `std` target (0.996), not the `aprender` one (1.02). The rules exclude one faster method for `parse`.

## Documentation

- Threat model & TCB: [`THREAT_MODEL.md`](THREAT_MODEL.md)
- Verified tutorials (1–11): [`docs/tutorials/README.md`](docs/tutorials/README.md)
- SHACL README contract: [`contracts/readme-shape.shacl.ttl`](contracts/readme-shape.shacl.ttl) (`scripts/verify-readme-shacl.ruchy`)
- Core books: [`ruchy-book`](https://github.com/paiml/ruchy-book), [`ruchy-cookbook`](https://github.com/paiml/ruchy-cookbook)
- CLI & Rosetta books: [`ruchy-cli-tools-book`](https://github.com/paiml/ruchy-cli-tools-book), [`rosetta-ruchy`](https://github.com/paiml/rosetta-ruchy)
