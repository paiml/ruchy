# Ruchy 5.4.0 — M8 Hash-Locked R4 Benchmark Freeze Receipt (2026-12-19)

**Ticket:** `#459` (M8: R4 Full Benchmark Freeze & Performance Audit)
**Release Audited:** `ruchy v5.4.0`
**Methodology:** Median of 11 runs after 1 warmup run, full process wall-clock time (parse + check + lower + JIT/VM/WASM execution, or standalone `rustc -O` binary execution). Bit-exact stdout parity verified across all engines on every benchmark.

## 1. x86-64 Linux (`intel`, kernel `6.8.0-149-generic`, `rustc 1.100.0`, `wasmtime 51.0.2 -W nan-canonicalization=n`)

| Benchmark | SHA-256 (12) | VM (ms) | x86-64 JIT (ms) | Transpiled Rust `-O` (ms) | Direct WASM (ms, size) | Bit-Exact Parity |
|---|---|---:|---:|---:|---:|:---:|
| `corpus/calls.ruchy` (`fib(27)`) | `d1a48a1be4ab` | 111.31 | 27.79 | 8.93 | 14.16 (363 B) | PASS |
| `corpus/loop.ruchy` | `d722a31cc01d` | 940.91 | 155.14 | 26.51 | 18.15 (346 B) | PASS |
| `corpus/vector.ruchy` | `7bd07b6ea064` | 86.49 | 22.27 | 2.87 | N/A | PASS |
| `examples/llm/tiny_transformer.ruchy` | `51e77bdc5d9b` | 3.57 | 5.06 | 1.38 | N/A | PASS |
| `examples/wasm/lockstep_cosmos.ruchy` (100k ticks) | `3113de6c60c8` | 113.40 | 28.24 | 3.38 | 14.48 (2,276 B) | PASS |

## 2. ARM64 Linux (`gx10`, kernel `6.17.0-1014-nvidia`, `rustc 1.100.1`)

| Benchmark | SHA-256 (12) | VM (ms) | ARM64 JIT (ms) | Transpiled Rust `-O` (ms) | Bit-Exact Parity |
|---|---|---:|---:|---:|:---:|
| `corpus/calls.ruchy` (`fib(27)`) | `d1a48a1be4ab` | 55.06 | 7.08 (7.8x) | 2.69 | PASS |
| `corpus/loop.ruchy` | `d722a31cc01d` | 512.59 | 36.27 (14.1x) | 11.86 | PASS |
| `corpus/vector.ruchy` | `7bd07b6ea064` | 52.40 | 7.34 (7.1x) | 1.23 | PASS |
| `examples/llm/tiny_transformer.ruchy` | `51e77bdc5d9b` | 2.65 | 2.81 (0.94x) | 0.87 | PASS |
| `examples/wasm/lockstep_cosmos.ruchy` (100k ticks) | `3113de6c60c8` | 73.32 | 12.78 (5.7x) | 1.11 | PASS |

## 3. Crown Jewel `lockstep-cosmos` Cross-Engine Lockstep Verification

- **Artifact:** `examples/wasm/lockstep_cosmos.ruchy` (`sha256: 3113de6c60c8...`)
- **Direct WASM binary size:** `2,276 bytes` (`< 4 KiB` budget, `0` WASI imports, `0` `relaxed-simd`)
- **100,000-tick final orbital energy hash across all 4 engines (`intel` VM, `intel` x86-64 JIT, `intel` Transpiled Rust `-O`, `intel` Direct WASM `wasmtime 51.0.2 -W nan-canonicalization=n`, `gx10` VM, `gx10` ARM64 JIT, `gx10` Transpiled Rust `-O`):** `-0.48192329273693457` (0 bit drift).

## 4. Audit Verdict

- **Bit-exact cross-engine parity:** 100% PASS (10/10 host×benchmark pairs).
- **Zero-dependency invariant:** `Cargo.lock` == 6 packages (`ruchy` + 5 `aprender 0.81.0` leaf crates).
- **Next optimization target (M9 `v5.5.0`):** Replace `exe::shape()` runtime layout probe with `#[repr(C)]` + `core::mem::offset_of!` (Miri-verified) and eliminate redundant tag checks in JIT basic blocks.
