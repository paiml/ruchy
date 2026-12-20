# Ruchy Generated Rust vs Hand-Written Rust (`examples/vs_rust/`)

- **Host:** `Linux x86_64` | **Compiler:** `rustc 1.100.0 (0ef1bc386 2026-11-09)`
- **Pairs:** `16` | **Distinct Mechanisms Verified:** `12` (12/12 closed taxonomy)
- **Anti-Clone Gate:** Jaccard token similarity `< 0.85` (verified by `tests/vs_rust_gate.rs`)

| Pair ID | Mechanism | Safety | Ruchy `--size` ELF | Naive `rustc -O` | Idiomatic `rustc -O` | Expert `rustc -O` | Direct WASM | Ruchy `panic_bounds_check` |
|---|---|---|---|---|---|---|---|---|
| `gather_sum` | `indirect_gather_bounds` | `PROVED-ELIDED` | 280.8 KiB | 4387.7 KiB | 4387.7 KiB | 4387.7 KiB | 877 B | 0 |
| `stencil_2d_row` | `runtime_stride_2d_stencil` | `PROVED-ELIDED` | 297.8 KiB | 4413.6 KiB | 4413.6 KiB | 4413.6 KiB | 1054 B | 0 |
| `safe_ratio_sum` | `checked_div_nonzero` | `PROVED-ELIDED` | 280.2 KiB | 4387.7 KiB | 4387.7 KiB | 4387.7 KiB | 598 B | 0 |
| `total_triangular` | `total_termination` | `PROVED-ELIDED` | 301.5 KiB | 4387.2 KiB | 4387.2 KiB | 4387.2 KiB | 431 B | 0 |
| `secret_constant_mask` | `secret_taint_nonleak` | `PROVED-ELIDED` | 276.4 KiB | 4387.8 KiB | 4387.8 KiB | 4387.8 KiB | N/A (native) | 0 |
| `ballistic_sim_size` | `zero_wasi_direct_wasm_size` | `PROVED-ELIDED` | 297.4 KiB | 4413.6 KiB | 4413.7 KiB | 4413.7 KiB | 582 B | 0 |
| `det_gelu_silu_parity` | `det_math_libm_parity` | `PROVED-ELIDED` | 297.3 KiB | 4413.8 KiB | 4413.8 KiB | 4413.8 KiB | 1024 B | 0 |
| `cholesky_spd_2x2` | `aprender_cholesky_builtin` | `CHECKED-FAULT` | 303.1 KiB | 4413.6 KiB | 4413.7 KiB | 4413.6 KiB | N/A (native) | 0 |
| `yaml_swiglu_gate` | `pure_yaml_provable_kernel` | `PROVED-ELIDED` | 297.3 KiB | 4413.6 KiB | 4413.7 KiB | 4413.6 KiB | 752 B | 0 |
| `yaml_paddle_bounce` | `pure_yaml_provable_game` | `PROVED-ELIDED` | 297.3 KiB | 4413.6 KiB | 4413.7 KiB | 4413.7 KiB | 429 B | 0 |
| `threefry_monte_carlo` | `aprender_threefry_prng` | `PROVED-ELIDED` | 303.7 KiB | 4413.7 KiB | 4413.7 KiB | 4413.7 KiB | N/A (native) | 0 |
| `fft_dc_energy` | `aprender_fft_builtin` | `CHECKED-FAULT` | 302.9 KiB | 4413.6 KiB | 4413.6 KiB | 4413.6 KiB | N/A (native) | 0 |
| `det_rmsnorm_pair` | `det_math_libm_parity` | `PROVED-ELIDED` | 297.4 KiB | 4413.6 KiB | 4413.7 KiB | 4413.6 KiB | 768 B | 0 |
| `yaml_lander_touchdown` | `pure_yaml_provable_game` | `PROVED-ELIDED` | 300.9 KiB | 4413.7 KiB | 4413.7 KiB | 4413.7 KiB | 910 B | 0 |
| `pid_antiwindup_wasm` | `zero_wasi_direct_wasm_size` | `PROVED-ELIDED` | 301.1 KiB | 4413.7 KiB | 4413.7 KiB | 4413.7 KiB | 913 B | 0 |
| `yaml_lora_rank1_residual` | `pure_yaml_provable_kernel` | `PROVED-ELIDED` | 297.4 KiB | 4413.9 KiB | 4413.9 KiB | 4413.9 KiB | 1344 B | 0 |


<!-- table_sha256: 6286c9196eeadf526ab74953cb55f5915eff45f05c533b6627a3c320beb12398 -->
