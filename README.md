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
third-party crates** in the build. One core language and one typed IR drive four
execution engines: a register bytecode interpreter, an in-house template JIT
(x86-64 and arm64 Linux), a WebAssembly emitter, and a Rust transpiler with Lean
4.15.0 obligations and `pv` contracts.

> **Breaking change from 4.x and `5.0.0-beta.*`:** Ruchy `5.0.0` is a complete
> language rewrite specified in
> [`docs/specifications/ruchy-5.0-diet.md`](docs/specifications/ruchy-5.0-diet.md).
> Because Cargo treats `^5.0.0-beta.3` as matching `5.0.0` (and plain
> `cargo install ruchy` installs `5.0.0`), users depending on the old grammar
> must pin `=5.0.0-beta.3` or `4.2.1`. There is no migration tool.

## Quick start

```bash
ruchy run corpus/calls.ruchy
ruchy check corpus/loop.ruchy
ruchy prove corpus/vector.ruchy
ruchy transpile corpus/float.ruchy
```

## Examples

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

Three input skins (`terse`, `yaml`, `en` / `voice`) lower to the same typed IR.

## Commands

| Command | Description |
|---------|-------------|
| `ruchy run <file>` | Run a program (JIT with interpreter fallback) |
| `ruchy check <file>` | Type, taint, totality, and contract check |
| `ruchy ir <file>` | Print canonical typed IR |
| `ruchy prove <file>` | List and discharge obligations (Lean 4.15.0 when `RUCHY_LEAN` is set) |
| `ruchy transpile <file>` | Emit std-only Rust (plus Lean + `pv` contract with `--out`) |
| `ruchy wasm <file>` | Emit a WebAssembly module for `pure` programs |
| `ruchy serve <file>` | Serve `tool` functions over MCP (stdio or loopback HTTP) |
| `ruchy test <file>` | Run `test_*` functions in fresh states |

## Security and Verification

See [`THREAT_MODEL.md`](THREAT_MODEL.md) for what a proven program guarantees,
the trusted computing base, known holes, and measured test/fuzz counts.
