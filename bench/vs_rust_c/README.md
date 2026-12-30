# `bench/vs_rust_c/` — 100-Example Ruchy vs. Rust & C Benchmark Suite

`bench/vs_rust_c/` is the dedicated, parity-verified benchmark suite comparing Ruchy against fair, idiomatic Rust and portable C11 baselines across numerical loops, `aprender-*` leaf kernels, and scripting/glue workloads. Existing `examples/vs_rust/` and `bench/r4/FROZEN.sha256` remain untouched.

## 3-Wave Rollout Plan

| Wave | Range | Status | Focus |
|---|---|---|---|
| **Wave 1** | `001`–`040` | Landed | Tight numerical loops (`001`–`022`), `aprender-*` leaf built-ins (`023`–`033`), JSON/file/integer scripting tasks (`034`–`040`) |
| **Wave 2** | `041`–`075` | Planned | Extended linear algebra, signal processing, sparse graph algorithms, multi-stage pipelines |
| **Wave 3** | `076`–`100` | Planned | End-to-end mixed compute + I/O workloads and stress cases |

Every `< 1.0x` speedup against Rust or C is published honestly as a frontier optimization target rather than filtered out.

## Fair Baseline Rules

1. **Safe Idiomatic Rust (`bench.rs`)**:
   - Compiled with `rustc -C opt-level=3` (portable baseline) and `rustc -C opt-level=3 -C target-cpu=native` (native-CPU baseline).
   - Zero `unsafe` blocks, zero `std::arch` / `core::arch` intrinsics, zero `asm!`, zero `include!` / `#[path]` smuggling, and zero third-party crates.
2. **Portable C11 (`bench.c`)**:
   - Compiled with `cc -O3 -std=c11 -lm` (portable baseline) and `cc -O3 -std=c11 -march=native -lm` (native-CPU baseline).
   - Zero architecture-specific SIMD intrinsics headers (`<immintrin.h>`, `<arm_neon.h>`, `<arm_sve.h>`, `<avx512*intrin.h>`, etc.), zero `vector_size` / `__builtin_*` / inline `asm` / `#pragma GCC target`.
3. **Dual Ruchy Execution Mode Reporting (`bench.ruchy`)**:
   - **AOT**: `ruchy build` (and `ruchy build --prove` / `ruchy build --prove --native` when `RUCHY_LEAN` points to Lean 4.37.1).
   - **JIT / Interpreter**: `ruchy run`.
   - Both portable defaults and native-CPU configurations are reported side-by-side.

## Verification Gate (`FALSIFY-ZDEP-009`)

Run the falsification verifier from the repository root:

```bash
bench/vs_rust_c/verify.sh --self-test
bench/vs_rust_c/verify.sh ./target/release/ruchy
```

Set `RUCHY_BUILD_PROVE=1` (with `RUCHY_LEAN` pointing to Lean 4.37.1) to run `ruchy build --prove` during AOT verification; otherwise `verify.sh` runs `ruchy build` for Wave 1 parity checks.

`bench/vs_rust_c/verify.sh` enforces all `FALSIFY-ZDEP-009` invariants:

1. **Anti-Vacuity**: Requires at least 40 unique-prefix triplet directories (`001_*` .. `040_*`), each containing non-empty `bench.ruchy`, `bench.rs`, and `bench.c`.
2. **Zero Baseline Tampering**: Scans all `.rs`, `.c`, and `.h` files in every triplet directory, rejecting `unsafe`, `std::arch` / `core::arch`, `asm!`, `include!` / `#[path]`, SIMD intrinsic headers (quoted or angle-bracketed), macro-indirected `#include`, `vector_size`, `__builtin_*`, inline `asm`, and `#pragma GCC|clang target`.
3. **Anti-Clone Gate**: Strips comments and computes pairwise Jaccard token-set similarity across all `bench.ruchy` files in pure `awk`, failing if any pair reaches `>= 0.85` or if any file is empty.
4. **4-Way Byte-for-Byte Output Parity**: Compiles and executes every triplet via `ruchy run`, `ruchy build` (or `ruchy build --prove`), `rustc -C opt-level=3`, and `cc -O3 -std=c11 -lm`, asserting non-empty, byte-for-byte identical stdout (`cmp -s`) across all four.

## Wave 1 Catalog (`001`–`040`)

- **Tight Numerical Loops (`001`–`022`)**: `001_dot`, `002_axpy`, `003_matvec`, `004_matmul`, `005_stencil_1d`, `006_prefix_sum`, `007_histogram`, `008_conv1d`, `009_gather`, `010_scatter_add`, `011_transpose`, `012_l2_norm`, `013_softmax`, `014_argmax`, `015_saxpy_f32`, `016_ridge_step`, `017_poly_eval`, `018_tridiag_thomas`, `019_jacobi_1d`, `020_bitonic_step`, `021_cumsum_diff`, `022_bilinear_interp`
- **`aprender-*` Leaf Built-ins (`023`–`033`)**: `023_cholesky`, `024_cholesky_solve`, `025_lu_solve`, `026_qr_solve`, `027_fft`, `028_rfft`, `029_spmm`, `030_philox`, `031_threefry`, `032_einsum_matmul`, `033_knn_graph`
- **Glue, JSON, File & Integer Scripting (`034`–`040`)**: `034_json_get_nested`, `035_json_get_array`, `036_file_roundtrip`, `037_file_append_log`, `038_collatz_steps`, `039_sieve_primes`, `040_gcd_lcm_fold`
