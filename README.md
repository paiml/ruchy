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
| `ruchy run <file>` | Run a program (`.ruchy`, `.yaml`, `.en`, `.voice`) via JIT/VM |
| `ruchy check <file>` | Type, taint, totality, and contract check |
| `ruchy ir <file>` | Print canonical typed IR |
| `ruchy prove <file>` | List and discharge obligations (Lean 4.15.0 when `RUCHY_LEAN` is set) |
| `ruchy transpile <file>` | Emit std-only Rust (plus Lean + `pv` contract with `--out`). Supports **61 built-ins (100% of all 45 `aprender` scientific built-ins)** including multi-stage `sum`/`map`/`fold` fusion, all `aprender-solve` (Cholesky/LU/QR/BLAS-3 `syrk`/`syr2k`/`trmm`/`symm`/`trsm`), all `aprender-fft`, bit-exact `philox`/`threefry`, all `aprender-sparse` (CSR/SpMM/SpGEMM/masked/kNN), and all `aprender-tensor` (`einsum`/`matmul`/`batch_matmul`/`outer`/`trace`), `zeros`, `fill`, `fin`, `nat`, numeric casts, `print`, and `io`/`secret` primitives (see `THREAT_MODEL.md`) |
| `ruchy bench <file>` | Built-in median-of-11 interpreter vs JIT (plus transpiled `rustc -O` with `--rust`) benchmark with automatic parity verification (`--format json` supported) |
| `ruchy wasm <file>` | Emit a WebAssembly module for `pure` programs (requires `RUCHY_WASM_RUNTIME`, built via `wasm/build.sh`) |
| `ruchy serve <file>` | Serve `tool` functions over MCP (stdio or loopback HTTP) |
| `ruchy test <file>` | Run `test_*` functions in fresh states |

## Documentation and Books

- Threat model & TCB: [`THREAT_MODEL.md`](THREAT_MODEL.md)
- Verified tutorials: [`docs/tutorials/README.md`](docs/tutorials/README.md)
- Books (5.0.0): [`ruchy-book`](https://github.com/paiml/ruchy-book),
  [`ruchy-cookbook`](https://github.com/paiml/ruchy-cookbook),
  [`ruchy-cli-tools-book`](https://github.com/paiml/ruchy-cli-tools-book),
  [`rosetta-ruchy`](https://github.com/paiml/rosetta-ruchy)
