# Ruchy Generated Rust vs Hand-Written Rust (`examples/vs_rust/`)

- **Host:** `Linux x86_64` | **Compiler:** `rustc 1.100.0 (0ef1bc386 2026-11-09)`
- **Pairs:** `60` | **Distinct Mechanisms Verified:** `12` (12/12 closed taxonomy)
- **Flags:** Ruchy `--size` uses `-C opt-level=z -C panic=abort -C lto=fat -C codegen-units=1 -C strip=symbols`; baseline Rust columns use default unstripped `rustc -O`.
- **Anti-Clone Gate:** Jaccard token similarity `< 0.85` (verified by `tests/repo/vs_rust_gate.rs`)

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
| `harmonic_div_safe` | `checked_div_nonzero` | `PROVED-ELIDED` | 276.6 KiB | 4387.7 KiB | 4387.8 KiB | 4387.7 KiB | 771 B | 0 |
| `total_fib_iter` | `total_termination` | `PROVED-ELIDED` | 301.8 KiB | 4387.9 KiB | 4387.7 KiB | 4387.7 KiB | 587 B | 0 |
| `bezier_cubic_wasm` | `zero_wasi_direct_wasm_size` | `PROVED-ELIDED` | 297.4 KiB | 4413.6 KiB | 4413.7 KiB | 4413.6 KiB | 580 B | 0 |
| `det_logsumexp_pair` | `det_math_libm_parity` | `PROVED-ELIDED` | 302.2 KiB | 4413.6 KiB | 4413.7 KiB | 4413.7 KiB | 1478 B | 0 |
| `yaml_orbit_symplectic` | `pure_yaml_provable_game` | `PROVED-ELIDED` | 297.4 KiB | 4413.9 KiB | 4413.9 KiB | 4413.9 KiB | 1062 B | 0 |
| `yaml_dpo_preference_loss` | `pure_yaml_provable_kernel` | `PROVED-ELIDED` | 302.1 KiB | 4413.7 KiB | 4413.7 KiB | 4413.7 KiB | 1705 B | 0 |
| `proven_dot4_bounds` | `indirect_gather_bounds` | `PROVED-ELIDED` | 281.7 KiB | 4387.7 KiB | 4387.8 KiB | 4387.8 KiB | N/A (native) | 0 |
| `bilinear_2x2_patch` | `runtime_stride_2d_stencil` | `PROVED-ELIDED` | 281.1 KiB | 4387.7 KiB | 4387.8 KiB | 4387.8 KiB | N/A (native) | 0 |
| `secret_hmac_length_guard` | `secret_taint_nonleak` | `PROVED-ELIDED` | 276.4 KiB | 4387.8 KiB | 4387.2 KiB | 4387.8 KiB | N/A (native) | 0 |
| `cholesky_spd_3x3` | `aprender_cholesky_builtin` | `CHECKED-FAULT` | 303.4 KiB | 4413.6 KiB | 4413.7 KiB | 4413.6 KiB | N/A (native) | 0 |
| `fft_impulse_8pt` | `aprender_fft_builtin` | `CHECKED-FAULT` | 303.2 KiB | 4413.6 KiB | 4413.7 KiB | 4413.6 KiB | N/A (native) | 0 |
| `threefry_uniform_mean` | `aprender_threefry_prng` | `PROVED-ELIDED` | 302.9 KiB | 4413.7 KiB | 4413.7 KiB | 4413.7 KiB | N/A (native) | 0 |
| `weighted_avg_nonzero` | `checked_div_nonzero` | `PROVED-ELIDED` | 276.6 KiB | 4387.8 KiB | 4387.8 KiB | 4387.8 KiB | 763 B | 0 |
| `total_jacobsthal` | `total_termination` | `PROVED-ELIDED` | 301.9 KiB | 4387.9 KiB | 4387.8 KiB | 4387.7 KiB | 587 B | 0 |
| `proven_fir5_tap` | `indirect_gather_bounds` | `PROVED-ELIDED` | 281.2 KiB | 4387.7 KiB | 4387.8 KiB | 4387.7 KiB | N/A (native) | 0 |
| `laplacian_3x3_center` | `runtime_stride_2d_stencil` | `PROVED-ELIDED` | 281.2 KiB | 4387.8 KiB | 4387.8 KiB | 4387.8 KiB | N/A (native) | 0 |
| `smoothstep_shader_wasm` | `zero_wasi_direct_wasm_size` | `PROVED-ELIDED` | 297.4 KiB | 4414.0 KiB | 4414.1 KiB | 4439.2 KiB | 590 B | 0 |
| `det_normal_cdf_erf` | `det_math_libm_parity` | `PROVED-ELIDED` | 297.4 KiB | 4413.6 KiB | 4413.7 KiB | 4413.9 KiB | 1174 B | 0 |
| `yaml_rope_rotary_2d` | `pure_yaml_provable_kernel` | `PROVED-ELIDED` | 301.5 KiB | 4413.7 KiB | 4413.7 KiB | 4413.7 KiB | 1706 B | 0 |
| `yaml_spring_damper_step` | `pure_yaml_provable_game` | `PROVED-ELIDED` | 297.4 KiB | 4413.7 KiB | 4413.7 KiB | 4413.7 KiB | 936 B | 0 |
| `secret_nonce_bucket` | `secret_taint_nonleak` | `PROVED-ELIDED` | 276.6 KiB | 4387.8 KiB | 4387.2 KiB | 4387.2 KiB | N/A (native) | 0 |
| `cholesky_diag_scaled` | `aprender_cholesky_builtin` | `CHECKED-FAULT` | 303.3 KiB | 4412.4 KiB | 4412.4 KiB | 4412.3 KiB | N/A (native) | 0 |
| `fft_nyquist_4pt` | `aprender_fft_builtin` | `CHECKED-FAULT` | 302.9 KiB | 4413.6 KiB | 4413.7 KiB | 4413.6 KiB | N/A (native) | 0 |
| `threefry_variance_4` | `aprender_threefry_prng` | `PROVED-ELIDED` | 302.2 KiB | 4413.7 KiB | 4413.7 KiB | 4413.7 KiB | N/A (native) | 0 |
| `ceil_div_positive` | `checked_div_nonzero` | `PROVED-ELIDED` | 276.5 KiB | 4387.7 KiB | 4387.2 KiB | 4387.2 KiB | 649 B | 0 |
| `total_lucas_seq` | `total_termination` | `PROVED-ELIDED` | 301.8 KiB | 4387.9 KiB | 4387.7 KiB | 4387.7 KiB | 498 B | 0 |
| `cholesky_tridiag_4x4` | `aprender_cholesky_builtin` | `CHECKED-FAULT` | 303.5 KiB | 4412.4 KiB | 4412.4 KiB | 4412.3 KiB | N/A (native) | 0 |
| `fft_dc_8pt` | `aprender_fft_builtin` | `CHECKED-FAULT` | 303.2 KiB | 4412.3 KiB | 4412.3 KiB | 4412.3 KiB | N/A (native) | 0 |
| `threefry_moment_6` | `aprender_threefry_prng` | `PROVED-ELIDED` | 302.4 KiB | 4412.3 KiB | 4412.3 KiB | 4412.3 KiB | N/A (native) | 0 |
| `proven_crc_lut8` | `indirect_gather_bounds` | `PROVED-ELIDED` | 280.6 KiB | 4387.7 KiB | 4387.8 KiB | 4387.7 KiB | N/A (native) | 0 |
| `sobel_3x3_gx` | `runtime_stride_2d_stencil` | `PROVED-ELIDED` | 280.7 KiB | 4387.7 KiB | 4387.7 KiB | 4387.7 KiB | N/A (native) | 0 |
| `secret_hmac_epoch` | `secret_taint_nonleak` | `PROVED-ELIDED` | 276.4 KiB | 4387.7 KiB | 4387.8 KiB | 4387.7 KiB | N/A (native) | 0 |
| `avg_window_stride` | `checked_div_nonzero` | `PROVED-ELIDED` | 276.6 KiB | 4387.7 KiB | 4387.8 KiB | 4387.7 KiB | 580 B | 0 |
| `det_swish_beta_eval` | `det_math_libm_parity` | `PROVED-ELIDED` | 297.4 KiB | 4412.3 KiB | 4412.4 KiB | 4412.3 KiB | 1044 B | 0 |
| `total_pell_number` | `total_termination` | `PROVED-ELIDED` | 301.7 KiB | 4387.7 KiB | 4387.8 KiB | 4387.7 KiB | 495 B | 0 |
| `hsv_luma_wasm` | `zero_wasi_direct_wasm_size` | `PROVED-ELIDED` | 297.4 KiB | 4412.3 KiB | 4412.3 KiB | 4412.3 KiB | 650 B | 0 |
| `yaml_rms_norm_2d` | `pure_yaml_provable_kernel` | `PROVED-ELIDED` | 297.4 KiB | 4412.3 KiB | 4412.3 KiB | 4412.3 KiB | 886 B | 0 |
| `yaml_asteroid_thrust_step` | `pure_yaml_provable_game` | `PROVED-ELIDED` | 301.1 KiB | 4412.4 KiB | 4412.6 KiB | 4412.4 KiB | 1024 B | 0 |
| `cholesky_spd_cond_3x3` | `aprender_cholesky_builtin` | `CHECKED-FAULT` | 303.4 KiB | 4412.4 KiB | 4412.4 KiB | 4412.3 KiB | N/A (native) | 0 |
| `fft_sine_quad_8pt` | `aprender_fft_builtin` | `CHECKED-FAULT` | 303.3 KiB | 4412.3 KiB | 4412.3 KiB | 4412.3 KiB | N/A (native) | 0 |
| `threefry_range_8` | `aprender_threefry_prng` | `PROVED-ELIDED` | 302.4 KiB | 4412.3 KiB | 4412.4 KiB | 4412.3 KiB | N/A (native) | 0 |
| `proven_sbox_sub16` | `indirect_gather_bounds` | `PROVED-ELIDED` | 280.6 KiB | 4387.7 KiB | 4387.8 KiB | 4387.7 KiB | N/A (native) | 0 |
| `blur_box_3x3_sum` | `runtime_stride_2d_stencil` | `PROVED-ELIDED` | 280.7 KiB | 4387.7 KiB | 4387.8 KiB | 4387.7 KiB | N/A (native) | 0 |
| `secret_audit_partition` | `secret_taint_nonleak` | `PROVED-ELIDED` | 276.5 KiB | 4387.8 KiB | 4387.8 KiB | 4387.8 KiB | N/A (native) | 0 |

<!-- table_sha256: e6cebad02ec5dcb8f51e422850c72387d79d762a3d56e1f962ca7cabe4f6cb4b -->
