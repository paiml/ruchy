//! Zero-dependency single-source CPU and PTX kernel IR, emitter, and bit-exact
//! reference evaluator for Ruchy (`paiml/ruchy#677`).
//!
//! From one declarative [`KernelSpec`], this crate emits:
//! - std-only `#![forbid(unsafe_code)]` CPU Rust for Scalar (1), NEON (4),
//!   AVX2 (8), and AVX-512 (16) via [`emit_cpu_rust`],
//! - `aprender-gpu` (`trueno_gpu::ptx`) PTX builder Rust source via
//!   [`emit_ptx_builder_rust`] without adding any crate dependency, and
//! - bit-exact `f32` reference evaluation via [`eval_dot`], [`eval_matvec`],
//!   and [`eval_matmul_tile`].

#![forbid(unsafe_code)]

pub mod cpu;
pub mod eval;
pub mod ptx;
pub mod spec;

pub use cpu::emit_cpu_rust;
pub use eval::{eval_dot, eval_matmul_tile, eval_matvec};
pub use ptx::emit_ptx_builder_rust;
pub use spec::{CpuTarget, FmaPolicy, KernelKind, KernelSpec, SpecError, SumOrder};

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn dot_spec(lanes: u32, unroll: u32, sum_order: SumOrder, fma: FmaPolicy) -> KernelSpec {
        KernelSpec {
            name: format!("dot_l{lanes}_u{unroll}"),
            kind: KernelKind::DotF32,
            lanes,
            unroll,
            sum_order,
            fma,
        }
    }

    fn tricky_f32_pair(len: usize) -> (Vec<f32>, Vec<f32>) {
        let palette: &[f32] = &[
            0.0,
            -0.0,
            1.0,
            -1.0,
            0.1,
            -0.3,
            1e-38,                       // subnormal-adjacent
            f32::from_bits(0x0000_0001), // smallest positive subnormal
            f32::from_bits(0x8000_0001), // smallest negative subnormal
            1e7,
            -1e7,
            0.333_333_34,
            -0.666_666_7,
            std::f32::consts::PI,
            -std::f32::consts::E,
            42.125,
            -17.875,
        ];
        let mut a = Vec::with_capacity(len);
        let mut b = Vec::with_capacity(len);
        for i in 0..len {
            a.push(palette[i % palette.len()]);
            b.push(palette[(i * 7 + 3) % palette.len()]);
        }
        (a, b)
    }

    fn compile_and_run_rust(source: &str, tag: &str) -> String {
        let dir =
            std::env::temp_dir().join(format!("ruchy-kernels-test-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let rs = dir.join("prog.rs");
        let bin = dir.join("prog");
        std::fs::write(&rs, source).expect("write generated rust");

        let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
        let compile = Command::new(&rustc)
            .args(["--edition", "2021", "-O"])
            .arg(&rs)
            .arg("-o")
            .arg(&bin)
            .output()
            .expect("invoke rustc");
        assert!(
            compile.status.success(),
            "rustc failed for {tag}:\n{}\n--- SOURCE ---\n{source}",
            String::from_utf8_lossy(&compile.stderr)
        );

        let run = Command::new(&bin).output().expect("run compiled kernel");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            run.status.success(),
            "compiled kernel failed for {tag}: {}",
            String::from_utf8_lossy(&run.stderr)
        );
        String::from_utf8(run.stdout).expect("utf8 stdout")
    }

    #[test]
    fn validation_rejects_invalid_specs() {
        let mut s = dot_spec(8, 2, SumOrder::Tree, FmaPolicy::Fused);
        assert!(s.validate().is_ok());

        s.name = String::new();
        assert_eq!(s.validate(), Err(SpecError::EmptyName));

        s.name = "123bad".to_string();
        assert!(matches!(s.validate(), Err(SpecError::InvalidIdentifier(_))));

        s.name = "match".to_string();
        assert!(matches!(s.validate(), Err(SpecError::InvalidIdentifier(_))));

        s.name = "a".repeat(65);
        assert!(matches!(s.validate(), Err(SpecError::InvalidIdentifier(_))));

        s.name = "ok_name".to_string();
        for bad_lanes in [0, 2, 3, 5, 6, 12, 32] {
            s.lanes = bad_lanes;
            assert_eq!(s.validate(), Err(SpecError::InvalidLanes(bad_lanes)));
        }

        s.lanes = 8;
        for bad_unroll in [0, 3, 5, 16] {
            s.unroll = bad_unroll;
            assert_eq!(s.validate(), Err(SpecError::InvalidUnroll(bad_unroll)));
        }

        s.unroll = 2;
        assert_eq!(
            s.validate_for_cpu(CpuTarget::Neon),
            Err(SpecError::TargetLaneMismatch {
                target: CpuTarget::Neon,
                spec_lanes: 8,
            })
        );

        // Tile validation: zero, oversized, unaligned tile_k, tile_m * tile_n > 4096.
        for (tm, tn, tk) in [
            (0, 8, 8),
            (8, 0, 8),
            (8, 8, 0),
            (129, 8, 8),
            (128, 64, 8),
            (8, 8, 12),
        ] {
            let mm = KernelSpec {
                name: "mm_bad".to_string(),
                kind: KernelKind::MatMulTileF32 {
                    tile_m: tm,
                    tile_n: tn,
                    tile_k: tk,
                },
                lanes: 8,
                unroll: 1,
                sum_order: SumOrder::LaneBlocked,
                fma: FmaPolicy::Fused,
            };
            assert!(
                matches!(mm.validate(), Err(SpecError::InvalidTile { .. })),
                "expected InvalidTile for ({tm},{tn},{tk})"
            );
        }
    }

    #[test]
    fn eval_rejects_dimension_and_kind_mismatches() {
        let dot = dot_spec(4, 1, SumOrder::LaneBlocked, FmaPolicy::Fused);
        assert!(matches!(
            eval_dot(&dot, &[1.0, 2.0], &[1.0]),
            Err(SpecError::DimensionMismatch(_))
        ));
        assert!(matches!(
            eval_matvec(&dot, &[1.0], &[1.0], 1, 1),
            Err(SpecError::DimensionMismatch(_))
        ));
        assert!(matches!(
            eval_matmul_tile(&dot, &[1.0], &[1.0], 1, 1, 1),
            Err(SpecError::DimensionMismatch(_))
        ));

        let mv = KernelSpec {
            name: "mv".to_string(),
            kind: KernelKind::MatVecF32,
            lanes: 4,
            unroll: 1,
            sum_order: SumOrder::Tree,
            fma: FmaPolicy::Separate,
        };
        assert!(matches!(
            eval_matvec(&mv, &[1.0; 5], &[1.0; 3], 2, 3),
            Err(SpecError::DimensionMismatch(_))
        ));
        assert!(matches!(
            eval_matvec(&mv, &[1.0; 6], &[1.0; 2], 2, 3),
            Err(SpecError::DimensionMismatch(_))
        ));
    }

    #[test]
    fn emission_is_deterministic_across_all_targets_and_kinds() {
        for target in CpuTarget::ALL {
            let spec = dot_spec(target.lanes(), 2, SumOrder::Tree, FmaPolicy::Fused);
            let cpu1 = emit_cpu_rust(&spec, target).expect("emit cpu 1");
            let cpu2 = emit_cpu_rust(&spec, target).expect("emit cpu 2");
            assert_eq!(cpu1, cpu2);
            assert!(cpu1.contains("#![forbid(unsafe_code)]"));
            assert!(cpu1.contains(&spec.schedule_signature()));

            let ptx1 = emit_ptx_builder_rust(&spec).expect("emit ptx 1");
            let ptx2 = emit_ptx_builder_rust(&spec).expect("emit ptx 2");
            assert_eq!(ptx1, ptx2);
            assert!(ptx1.contains("PtxKernel::new"));
            assert!(ptx1.contains("k.fma_f32("));
            assert!(ptx1.contains(&spec.schedule_signature()));
        }
    }

    #[test]
    fn ptx_builder_respects_fma_policy_and_all_kernel_kinds() {
        let sep_dot = dot_spec(8, 2, SumOrder::LaneBlocked, FmaPolicy::Separate);
        let ptx_sep = emit_ptx_builder_rust(&sep_dot).expect("ptx separate");
        assert!(ptx_sep.contains("k.mul_f32("));
        assert!(ptx_sep.contains("k.add_f32("));
        assert!(!ptx_sep.contains("k.fma_f32("));

        let mv = KernelSpec {
            name: "mv_avx2".to_string(),
            kind: KernelKind::MatVecF32,
            lanes: 8,
            unroll: 2,
            sum_order: SumOrder::Tree,
            fma: FmaPolicy::Fused,
        };
        let ptx_mv = emit_ptx_builder_rust(&mv).expect("ptx matvec");
        assert!(ptx_mv.contains("PtxKernel::new(\"mv_avx2\")"));
        assert!(ptx_mv.contains(".param(PtxType::U32, \"rows\")"));
        assert!(ptx_mv.contains(".param(PtxType::U32, \"cols\")"));
        assert!(ptx_mv.contains("k.fma_f32("));

        let mm = KernelSpec {
            name: "mm_tile".to_string(),
            kind: KernelKind::MatMulTileF32 {
                tile_m: 16,
                tile_n: 16,
                tile_k: 32,
            },
            lanes: 8,
            unroll: 1,
            sum_order: SumOrder::Tree,
            fma: FmaPolicy::Fused,
        };
        let ptx_mm = emit_ptx_builder_rust(&mm).expect("ptx matmul");
        assert!(ptx_mm.contains("PtxKernel::new(\"mm_tile\")"));
        assert!(ptx_mm.contains("// tile: 16x16x32"));
        assert!(ptx_mm.contains(".param(PtxType::U32, \"k_dim\")"));
        assert!(ptx_mm.contains("k.fma_f32("));
    }

    #[test]
    fn emitted_cpu_dot_matches_reference_evaluator_bit_for_bit_across_all_isas() {
        let mut harness = String::new();
        harness.push_str("#![forbid(unsafe_code)]\n");
        let mut checks = Vec::new();

        for target in CpuTarget::ALL {
            for order in [SumOrder::LaneBlocked, SumOrder::Tree, SumOrder::Pairwise] {
                for fma in [FmaPolicy::Fused, FmaPolicy::Separate] {
                    let unroll = if target.lanes() == 16 { 1 } else { 2 };
                    let name = format!("dot_{}_{}_{}", target.name(), order.name(), fma.name());
                    let spec = KernelSpec {
                        name: name.clone(),
                        kind: KernelKind::DotF32,
                        lanes: target.lanes(),
                        unroll,
                        sum_order: order,
                        fma,
                    };
                    let emitted = emit_cpu_rust(&spec, target).expect("emit dot");
                    // Strip inner crate attribute so all kernels compile in one module.
                    let body = emitted.replace("#![forbid(unsafe_code)]\n", "");
                    harness.push_str(&body);
                    harness.push('\n');

                    // Test tail lengths: 0, 1, lanes-1, lanes, lanes*unroll+3, 73.
                    for &len in &[0usize, 1, 3, 4, 7, 8, 15, 19, 37, 73] {
                        let (a, b) = tricky_f32_pair(len);
                        let expected = eval_dot(&spec, &a, &b).expect("eval_dot").to_bits();
                        checks.push((name.clone(), len, expected));
                    }
                }
            }
        }

        // Also test negative zero & NaN preservation on AVX2 fused/separate.
        let neg_zero_spec = KernelSpec {
            name: "dot_edge_avx2".to_string(),
            kind: KernelKind::DotF32,
            lanes: 8,
            unroll: 1,
            sum_order: SumOrder::Tree,
            fma: FmaPolicy::Fused,
        };
        let edge_code = emit_cpu_rust(&neg_zero_spec, CpuTarget::Avx2)
            .expect("emit edge")
            .replace("#![forbid(unsafe_code)]\n", "");
        harness.push_str(&edge_code);

        let nz_a = vec![-0.0f32; 11];
        let nz_b = vec![0.0f32; 11];
        let nz_bits = eval_dot(&neg_zero_spec, &nz_a, &nz_b)
            .expect("eval neg zero")
            .to_bits();

        let mut nan_a = vec![1.0f32; 10];
        nan_a[9] = f32::NAN;
        let nan_b = vec![2.0f32; 10];
        let nan_res = eval_dot(&neg_zero_spec, &nan_a, &nan_b).expect("eval nan");
        assert!(nan_res.is_nan());

        harness.push_str(
            r#"
fn tricky(len: usize) -> (Vec<f32>, Vec<f32>) {
    let palette: &[f32] = &[
        0.0, -0.0, 1.0, -1.0, 0.1, -0.3, 1e-38,
        f32::from_bits(0x0000_0001), f32::from_bits(0x8000_0001),
        1e7, -1e7, 0.333_333_34, -0.666_666_7,
        std::f32::consts::PI, -std::f32::consts::E, 42.125, -17.875,
    ];
    let mut a = Vec::with_capacity(len);
    let mut b = Vec::with_capacity(len);
    for i in 0..len {
        a.push(palette[i % palette.len()]);
        b.push(palette[(i * 7 + 3) % palette.len()]);
    }
    (a, b)
}
fn main() {
"#,
        );
        for (name, len, expected) in &checks {
            harness.push_str(&format!(
                "    {{ let (a, b) = tricky({len}); let got = {name}(&a, &b).to_bits(); assert_eq!(got, {expected}u32, \"{name} len={len}\"); }}\n"
            ));
        }
        harness.push_str(&format!(
            "    assert_eq!(dot_edge_avx2(&vec![-0.0f32; 11], &vec![0.0f32; 11]).to_bits(), {nz_bits}u32);\n"
        ));
        harness.push_str(
            "    let mut na = vec![1.0f32; 10]; na[9] = f32::NAN; assert!(dot_edge_avx2(&na, &vec![2.0f32; 10]).is_nan());\n",
        );
        harness.push_str("    println!(\"ok\");\n}\n");

        let out = compile_and_run_rust(&harness, "dot-parity");
        assert_eq!(out.trim(), "ok");
    }

    #[test]
    fn emitted_cpu_matvec_and_matmul_tile_match_reference_bit_for_bit() {
        let mv_spec = KernelSpec {
            name: "mv_avx2".to_string(),
            kind: KernelKind::MatVecF32,
            lanes: 8,
            unroll: 2,
            sum_order: SumOrder::Tree,
            fma: FmaPolicy::Fused,
        };
        let mm_spec = KernelSpec {
            name: "mm_neon".to_string(),
            kind: KernelKind::MatMulTileF32 {
                tile_m: 4,
                tile_n: 4,
                tile_k: 8,
            },
            lanes: 4,
            unroll: 1,
            sum_order: SumOrder::LaneBlocked,
            fma: FmaPolicy::Separate,
        };

        let mv_code = emit_cpu_rust(&mv_spec, CpuTarget::Avx2)
            .expect("emit matvec")
            .replace("#![forbid(unsafe_code)]\n", "");
        let mm_code = emit_cpu_rust(&mm_spec, CpuTarget::Neon)
            .expect("emit matmul")
            .replace("#![forbid(unsafe_code)]\n", "");

        let (rows, cols) = (5, 21);
        let (a_mv, _) = tricky_f32_pair(rows * cols);
        let (_, x_mv) = tricky_f32_pair(cols);
        let expected_mv: Vec<u32> = eval_matvec(&mv_spec, &a_mv, &x_mv, rows, cols)
            .expect("eval_matvec")
            .into_iter()
            .map(f32::to_bits)
            .collect();

        let (m, n, k) = (7, 6, 19);
        let (a_mm, _) = tricky_f32_pair(m * k);
        let (_, b_mm) = tricky_f32_pair(k * n);
        let expected_mm: Vec<u32> = eval_matmul_tile(&mm_spec, &a_mm, &b_mm, m, n, k)
            .expect("eval_matmul_tile")
            .into_iter()
            .map(f32::to_bits)
            .collect();

        let mut harness = String::from("#![forbid(unsafe_code)]\n");
        harness.push_str(&mv_code);
        harness.push('\n');
        harness.push_str(&mm_code);
        harness.push_str(
            r#"
fn tricky(len: usize) -> (Vec<f32>, Vec<f32>) {
    let palette: &[f32] = &[
        0.0, -0.0, 1.0, -1.0, 0.1, -0.3, 1e-38,
        f32::from_bits(0x0000_0001), f32::from_bits(0x8000_0001),
        1e7, -1e7, 0.333_333_34, -0.666_666_7,
        std::f32::consts::PI, -std::f32::consts::E, 42.125, -17.875,
    ];
    let mut a = Vec::with_capacity(len);
    let mut b = Vec::with_capacity(len);
    for i in 0..len {
        a.push(palette[i % palette.len()]);
        b.push(palette[(i * 7 + 3) % palette.len()]);
    }
    (a, b)
}
fn main() {
"#,
        );
        harness.push_str(&format!(
            "    let (a_mv, _) = tricky({});\n    let (_, x_mv) = tricky({cols});\n",
            rows * cols
        ));
        harness.push_str(&format!(
            "    let got_mv: Vec<u32> = mv_avx2(&a_mv, &x_mv, {rows}, {cols}).into_iter().map(f32::to_bits).collect();\n"
        ));
        harness.push_str(&format!("    assert_eq!(got_mv, vec!{expected_mv:?});\n"));
        harness.push_str(&format!(
            "    let (a_mm, _) = tricky({});\n    let (_, b_mm) = tricky({});\n",
            m * k,
            k * n
        ));
        harness.push_str(&format!(
            "    let got_mm: Vec<u32> = mm_neon(&a_mm, &b_mm, {m}, {n}, {k}).into_iter().map(f32::to_bits).collect();\n"
        ));
        harness.push_str(&format!("    assert_eq!(got_mm, vec!{expected_mm:?});\n"));
        harness.push_str("    println!(\"ok\");\n}\n");

        let out = compile_and_run_rust(&harness, "mv-mm-parity");
        assert_eq!(out.trim(), "ok");
    }
}
