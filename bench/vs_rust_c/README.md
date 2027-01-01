# `bench/vs_rust_c/` — 100-Example Ruchy vs. Rust & C Benchmark Suite

`bench/vs_rust_c/` is the dedicated, parity-verified benchmark suite comparing Ruchy against fair, idiomatic Rust and portable C11 baselines across numerical loops, `aprender-*` leaf kernels, and scripting/glue workloads. Existing `examples/vs_rust/` and `bench/r4/FROZEN.sha256` remain untouched.

## 3-Wave Rollout Plan

| Wave | Range | Status | Focus |
|---|---|---|---|
| **Wave 1** | `001`–`040` | Landed | Tight numerical loops (`001`–`022`), `aprender-*` leaf built-ins (`023`–`033`), JSON/file/integer scripting tasks (`034`–`040`) |
| **Wave 2** | `041`–`075` | Landed | Quantization/low-bit (`041`–`049`), selection/ML/attention/tensor ops (`050`–`060`), linear algebra/signal/numerical/compression/hashing (`061`–`070`), graph/DP/search (`071`–`075`) |
| **Wave 3** | `076`–`100` | Landed | Optimization/statistics/linear algebra (`076`–`085`), signal/approximation/coding/geometry/simulation (`086`–`095`), string/graph/DP algorithms (`096`–`100`) |

Every `< 1.0x` speedup against Rust or C is published honestly as a frontier optimization target rather than filtered out.

## Fair Baseline Rules

1. **Safe Idiomatic Rust (`bench.rs`)**:
   - Compiled with `rustc -C opt-level=3` (portable baseline) and `rustc -C opt-level=3 -C target-cpu=native` (native-CPU baseline).
   - Zero `unsafe` blocks, zero `std::arch` / `core::arch` intrinsics, zero `asm!`, zero `include!` / `#[path]` smuggling, and zero third-party crates.
2. **Portable C11 (`bench.c`)**:
   - Compiled with `cc -O3 -std=c11 -ffp-contract=off -Wall -Wextra -Werror -lm` (portable baseline) and `cc -O3 -std=c11 -ffp-contract=off -march=native -lm` (native-CPU baseline).
   - Zero architecture-specific SIMD intrinsics headers (`<immintrin.h>`, `<arm_neon.h>`, `<arm_sve.h>`, `<avx512*intrin.h>`, etc.), zero `vector_size` / `__builtin_*` / inline `asm` / `#pragma GCC target`.
3. **Dual Ruchy Execution Mode Reporting (`bench.ruchy`)**:
   - **AOT**: `ruchy build` (and `ruchy build --prove` / `ruchy build --prove --native` when `RUCHY_LEAN` points to Lean 4.37.1).
   - **JIT / Interpreter**: `ruchy run`.
   - Both portable defaults and native-CPU configurations are reported side-by-side.

## Verification Gate (`FALSIFY-ZDEP-009`)

Run the falsification verifier from the repository root:

```bash
ruchy run bench/vs_rust_c/verify.ruchy -- --self-test
ruchy run bench/vs_rust_c/verify.ruchy -- ./target/release/ruchy
```

Set `RUCHY_BUILD_PROVE=1` (with `RUCHY_LEAN` pointing to Lean 4.37.1) to run `ruchy build --prove` during AOT verification; otherwise `verify.ruchy` runs `ruchy build` for Wave 1 parity checks.

`bench/vs_rust_c/verify.ruchy` enforces all `FALSIFY-ZDEP-009` invariants:

1. **Anti-Vacuity**: Requires at least 100 unique-prefix triplet directories (`001_*` .. `100_*`), each containing non-empty `bench.ruchy`, `bench.rs`, and `bench.c`.
2. **Zero Baseline Tampering**: Scans all `.rs`, `.c`, and `.h` files in every triplet directory, rejecting `unsafe`, `std::arch` / `core::arch`, `asm!`, `include!` / `#[path]`, SIMD intrinsic headers (quoted or angle-bracketed), macro-indirected `#include`, `vector_size`, `__builtin_*`, inline `asm`, and `#pragma GCC|clang target`.
3. **Anti-Clone Gate**: Strips comments and computes pairwise Jaccard token-set similarity across all `bench.ruchy` files in pure `awk`, failing if any pair reaches `>= 0.85` or if any file is empty.
4. **4-Way Byte-for-Byte Output Parity**: Compiles and executes every triplet via `ruchy run`, `ruchy build` (or `ruchy build --prove`), `rustc -C opt-level=3`, and `cc -O3 -std=c11 -ffp-contract=off -Wall -Wextra -Werror -lm`, asserting non-empty, byte-for-byte identical stdout (`cmp -s`) across all four.

## Wave 1 Catalog (`001`–`040`)

- **Tight Numerical Loops (`001`–`022`)**: `001_dot`, `002_axpy`, `003_matvec`, `004_matmul`, `005_stencil_1d`, `006_prefix_sum`, `007_histogram`, `008_conv1d`, `009_gather`, `010_scatter_add`, `011_transpose`, `012_l2_norm`, `013_softmax`, `014_argmax`, `015_saxpy_f32`, `016_ridge_step`, `017_poly_eval`, `018_tridiag_thomas`, `019_jacobi_1d`, `020_bitonic_step`, `021_cumsum_diff`, `022_bilinear_interp`
- **`aprender-*` Leaf Built-ins (`023`–`033`)**: `023_cholesky`, `024_cholesky_solve`, `025_lu_solve`, `026_qr_solve`, `027_fft`, `028_rfft`, `029_spmm`, `030_philox`, `031_threefry`, `032_einsum_matmul`, `033_knn_graph`
- **Glue, JSON, File & Integer Scripting (`034`–`040`)**: `034_json_get_nested`, `035_json_get_array`, `036_file_roundtrip`, `037_file_append_log`, `038_collatz_steps`, `039_sieve_primes`, `040_gcd_lcm_fold`

## Wave 2 Catalog (`041`–`075`)

- **Quantization & Low-Bit Kernels (`041`–`049`)**: `041_q8_0_quant_dequant`, `042_q4_0_pack_unpack`, `043_q4k_block_dot`, `044_int8_gemv`, `045_fp16_bit_convert`, `046_bf16_round_rne`, `047_per_channel_min_max_clip`, `048_asymmetric_zero_point`, `049_per_group_rms_quant`
- **Selection, ML, Attention & Tensor Ops (`050`–`060`)**: `050_topk_select_f64`, `051_rmsnorm_f64`, `052_layernorm_f64`, `053_rope_2d_rotate`, `054_swiglu_gate`, `055_causal_attn_score`, `056_gelu_tanh_approx`, `057_cross_entropy_loss`, `058_adamw_step`, `059_conv2d_3x3_valid`, `060_maxpool2d_2x2`
- **Linear Algebra, Signal, Numerical, Compression & Hashing (`061`–`070`)**: `061_power_iteration`, `062_gram_schmidt_2d` (8×16 Modified Gram-Schmidt), `063_simpson_integrate`, `064_rk4_oscillator`, `065_fir_filter_1d`, `066_iir_biquad`, `067_rle_encode_decode`, `068_delta_zigzag_varint`, `069_crc32_ieee`, `070_fnv1a_64_hash`
- **Graph, DP & Search (`071`–`075`)**: `071_dijkstra_small`, `072_floyd_warshall`, `073_knapsack_01_dp`, `074_levenshtein_edit_dist`, `075_bsearch_lower_bound`

## Wave 3 Catalog (`076`–`100`)

- **Optimization, Statistics & Linear Algebra (`076`–`085`)**: `076_cg_spd_solve`, `077_jacobi_eigen_3x3`, `078_householder_qr_4x4`, `079_welford_var_skew`, `080_kalman_1d_filter`, `081_nelder_mead_2d`, `082_newton_raphson_poly`, `083_lagrange_interp`, `084_cubic_spline_eval`, `085_svd_2x2_golub`
- **Signal, Approximation, Coding, Geometry & Simulation (`086`–`095`)**: `086_goertzel_dft_bank`, `087_chebyshev_clenshaw`, `088_adler32_checksum`, `089_hamming_74_ecc`, `090_convex_hull_area`, `091_point_in_polygon`, `092_ray_sphere_trace`, `093_verlet_nbody_2d`, `094_heat_2d_stencil`, `095_game_of_life_step`
- **Strings, Graphs & Dynamic Programming (`096`–`100`)**: `096_kmp_prefix_match`, `097_rabin_karp_roll`, `098_toposort_kahn`, `099_mst_prim_dense`, `100_lcs_length_dp`
