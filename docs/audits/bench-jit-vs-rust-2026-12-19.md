# Benchmark Receipt — JIT vs Transpiled Rust (`rustc -O`), Median of 11

- **Date:** 2026-12-19
- **Commit:** `0d9c5ef608a51b10b95e88b880050ac6d05cc6b9`
- **Host:** `intel` (`Linux-6.8.0-149-generic-x86_64-with-glibc2.35`, `Intel(R) Xeon(R) W-3245 CPU @ 3.20GHz`)
- **Load average:** `24.96 31.39 34.21 16/2308 1673125`
- **Compiler:** `rustc 1.100.0 (0ef1bc386 2026-11-09)`
- **Method:** 1 warmup + 11 runs per measurement, full process wall-clock (JIT includes parse + check + lower + codegen + execute; Rust is pre-compiled `rustc -O` binary).
- **Issue:** `#469`

| Program | `ruchy run` (JIT, median of 11) | Transpiled Rust (`rustc -O`, median of 11) | Ratio (JIT / Rust) |
|---|---:|---:|---:|
| `corpus/calls.ruchy (fib 27)` | 24.36 ms | 6.25 ms | 3.90x |
| `corpus/loop.ruchy (5M iter)` | 192.79 ms | 14.45 ms | 13.34x |
| `corpus/vector.ruchy (500x1000)` | 15.99 ms | 1.88 ms | 8.50x |

> **Note:** Transpiled Rust (`ruchy transpile` + `rustc -O`) is the ahead-of-time native target; `ruchy run` trades AOT compile time for instant edit-to-result iteration (R3) via the single-pass template JIT. Tracked baseline for the v5.x R4/M8 freeze.
