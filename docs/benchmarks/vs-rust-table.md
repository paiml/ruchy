# Ruchy vs Generic Rust — Verified Single-Source-of-Truth Table

- **Distinct Mechanisms Verified:** `10` (`10` curated pairs, token-similarity anti-clone gated `< 0.85`)
- **Toolchain:** `rustc 1.100.0 (0ef1bc386 2026-11-09)`
- **Matched `--size` Flags:** `-C opt-level=z -C panic=abort -C lto=fat -C codegen-units=1 -C strip=symbols`
- **Out-of-Box Naive Flags:** `-C opt-level=3`

| Pair | Mechanism | Safety Tag | Ruchy Direct WASM | Ruchy `--size` ELF | Naive Rust (`-O`) | Idiomatic Rust (`--size`) | Expert `unsafe` (`--size`) | Ruchy `panic_bounds_check` |
|---|---|---|---:|---:|---:|---:|---:|---:|
| `gather_sum` | `indirect_gather_bounds` | `PROVED-ELIDED` | 877 B | 287,488 B | 4,493,008 B | 283,328 B | 283,328 B | 0 |
| `stencil_2d_row` | `runtime_stride_2d_stencil` | `PROVED-ELIDED` | 1054 B | 304,896 B | 4,519,552 B | 303,440 B | 303,424 B | 0 |
| `safe_ratio_sum` | `checked_div_nonzero` | `PROVED-ELIDED` | 598 B | 286,912 B | 4,493,032 B | 283,120 B | 283,120 B | 0 |
| `total_triangular` | `total_termination` | `PROVED-ELIDED` | 431 B | 308,760 B | 4,492,488 B | 282,784 B | 282,784 B | 0 |
| `secret_constant_mask` | `secret_taint_nonleak` | `PROVED-ELIDED` | N/A | 283,048 B | 4,493,056 B | 283,120 B | 283,120 B | 0 |
| `ballistic_sim_size` | `zero_wasi_direct_wasm_size` | `PROVED-ELIDED` | 582 B | 304,496 B | 4,519,576 B | 303,232 B | 303,232 B | 0 |
| `det_gelu_silu_parity` | `det_math_libm_parity` | `PROVED-ELIDED` | 1024 B | 304,448 B | 4,519,752 B | 303,400 B | 303,400 B | 0 |
| `cholesky_spd_2x2` | `aprender_cholesky_builtin` | `CHECKED-FAULT` | N/A | 310,416 B | 4,519,568 B | 303,232 B | 303,232 B | 2 |
| `yaml_swiglu_gate` | `pure_yaml_provable_kernel` | `PROVED-ELIDED` | 752 B | 304,448 B | 4,519,568 B | 303,232 B | 303,232 B | 0 |
| `yaml_paddle_bounce` | `pure_yaml_provable_game` | `PROVED-ELIDED` | 429 B | 304,448 B | 4,519,576 B | 303,232 B | 303,232 B | 0 |

<!-- table_sha256: e7ef71f3515fe5c447c83800ac725f126bd16b6f86e8936f1d2c4f804287ac04 -->
