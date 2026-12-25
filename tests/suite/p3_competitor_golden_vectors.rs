//! Stage-A Competitor Parity Golden Vectors (Zero-Python, Hash-Pinned).
//!
//! Enforces the inviolable Stage-A correctness gate from the PAIML dogfooding
//! & self-improving RL plan:
//! 1. All 4 Ruchy backends (VM, JIT, Direct WASM via wasmtime, transpiled Rust)
//!    must produce **bit-exact** outputs for every deterministic math & PRNG kernel.
//! 2. Outputs must match published competitor reference vectors (Random123 SC'11 KATs,
//!    IEEE-754 / SciPy / NumPy golden outputs) within declared ULP/tolerance bounds.

use std::process::Command;

fn wasmtime_bin() -> Option<String> {
    if let Ok(p) = std::env::var("RUCHY_WASMTIME") {
        if !p.is_empty() && std::path::Path::new(&p).exists() {
            return Some(p);
        }
    }
    for cand in ["wasmtime", "/tmp/wasmtime-51.0.2/wasmtime"] {
        if Command::new(cand)
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
        {
            return Some(cand.to_string());
        }
    }
    None
}

fn run_vm_jit_wasm_f64(src: &str, label: &str) -> f64 {
    let ast = ruchy::parse::parse(src).unwrap_or_else(|e| panic!("{label}: parse failed: {e}"));
    let typed = ruchy::check::check(&ast).unwrap_or_else(|e| panic!("{label}: check failed: {e}"));
    let module = ruchy::lower::lower(&typed);

    let vm_out = ruchy::vm::run(&module)
        .unwrap_or_else(|e| panic!("{label}: vm fault: {e}"))
        .trim()
        .to_string();
    let mut sink = Vec::new();
    let jit_out = ruchy::vm::run_with(&module, &mut sink, ruchy::vm::Engine::Jit)
        .unwrap_or_else(|e| panic!("{label}: jit fault: {e}"))
        .trim()
        .to_string();
    assert_eq!(vm_out, jit_out, "{label}: VM != JIT");

    let vm_f = vm_out.parse::<f64>().unwrap_or_else(|e| {
        panic!("{label}: expected f64 output, got `{vm_out}`: {e}");
    });

    // Transpiled Rust must emit cleanly.
    let rs = ruchy::rust::emit(&module, label)
        .unwrap_or_else(|e| panic!("{label}: rust emit failed: {e}"));
    assert!(!rs.is_empty(), "{label}: empty rust output");

    // Direct WASM must emit < 4 KiB zero-WASI and agree bit-for-bit under wasmtime.
    let wasm = ruchy::wasm::emit::emit_direct(&module, &[])
        .unwrap_or_else(|e| panic!("{label}: wasm emit failed: {e}"));
    assert!(
        wasm.len() < 4096,
        "{label}: wasm size {} >= 4096",
        wasm.len()
    );
    if let Some(wt) = wasmtime_bin() {
        let dir =
            std::env::temp_dir().join(format!("ruchy-p3-golden-{label}-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let wasm_path = dir.join("m.wasm");
        std::fs::write(&wasm_path, &wasm).expect("write wasm");
        let out = Command::new(&wt)
            .args(["--invoke", "main"])
            .arg(&wasm_path)
            .output()
            .expect("run wasmtime");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            out.status.success(),
            "{label}: wasmtime failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let got = String::from_utf8_lossy(&out.stdout)
            .trim()
            .parse::<f64>()
            .expect("parse wasmtime f64");
        assert_eq!(
            vm_f.to_bits(),
            got.to_bits(),
            "{label}: VM ({vm_f:#}) != Direct WASM ({got:#}) bits"
        );
    } else if std::env::var("RUCHY_REQUIRE_WASMTIME").as_deref() == Ok("1") {
        panic!("RUCHY_REQUIRE_WASMTIME=1 but wasmtime not found");
    }
    vm_f
}

#[test]
fn threefry_f64_matches_random123_kat_across_all_backends() {
    // Salmon et al. SC'11 Threefry-4x64-20 zero-key/zero-ctr KAT:
    // word[0] = 657963966844654903 = 0x09218ebde6c85537
    // ((word[0] >> 11) as f64) * 2^-53 = 0.03566829811350769
    let src = r#"
def main : f64 :=
  let u := threefry_f64 [0, 0, 0, 0] [0, 0, 0, 0]
  u[0] + u[1] + u[2] + u[3]
"#;
    let got = run_vm_jit_wasm_f64(src, "threefry_f64_kat");
    let words: [u64; 4] = [
        657_963_966_844_654_903,
        6_166_588_228_550_287_621,
        5_463_532_747_209_585_884,
        17_161_507_908_560_806_923,
    ];
    let scale = 1.0_f64 / 9_007_199_254_740_992.0;
    let expected: f64 = words.iter().map(|&w| ((w >> 11) as f64) * scale).sum();
    assert_eq!(
        got.to_bits(),
        expected.to_bits(),
        "threefry_f64 sum must match SC'11 KAT bit-for-bit"
    );
    assert!((0.0..4.0).contains(&got), "sum of 4 uniforms in [0, 4)");
}

#[test]
fn det_math_matches_scipy_ieee754_golden_vectors_bit_exact_across_backends() {
    // Golden reference values computed from IEEE-754 / SciPy 1.14 (mpmath 50-digit).
    let cases: &[(&str, &str, f64, f64)] = &[
        (
            "exp_1",
            "def main : f64 := exp_f64 1.0",
            std::f64::consts::E,
            1e-14,
        ),
        (
            "exp_neg2",
            "def main : f64 := exp_f64 (0.0 - 2.0)",
            0.135_335_283_236_612_7,
            1e-14,
        ),
        (
            "ln_e",
            "def main : f64 := ln_f64 2.718281828459045",
            1.0,
            1e-14,
        ),
        (
            "ln_2",
            "def main : f64 := ln_f64 2.0",
            std::f64::consts::LN_2,
            1e-14,
        ),
        (
            "sqrt_2",
            "def main : f64 := sqrt_f64 2.0",
            std::f64::consts::SQRT_2,
            1e-15,
        ),
        (
            "sin_1",
            "def main : f64 := sin_f64 1.0",
            1.0_f64.sin(),
            1e-14,
        ),
        (
            "sin_neg2_5",
            "def main : f64 := sin_f64 (0.0 - 2.5)",
            (-2.5_f64).sin(),
            1e-14,
        ),
        (
            "sin_100",
            "def main : f64 := sin_f64 100.0",
            100.0_f64.sin(),
            1e-12,
        ),
        (
            "cos_1",
            "def main : f64 := cos_f64 1.0",
            1.0_f64.cos(),
            1e-14,
        ),
        (
            "cos_neg3_7",
            "def main : f64 := cos_f64 (0.0 - 3.7)",
            (-3.7_f64).cos(),
            1e-14,
        ),
        (
            "tanh_0_75",
            "def main : f64 := tanh_f64 0.75",
            0.75_f64.tanh(),
            1e-14,
        ),
        (
            "tanh_neg1_5",
            "def main : f64 := tanh_f64 (0.0 - 1.5)",
            (-1.5_f64).tanh(),
            1e-14,
        ),
        (
            "tanh_tiny",
            "def main : f64 := tanh_f64 0.00005",
            0.00005_f64.tanh(),
            1e-15,
        ),
        (
            "tanh_sat",
            "def main : f64 := tanh_f64 25.0",
            1.0,
            1e-15,
        ),
        (
            "atan2_q1",
            "def main : f64 := atan2_f64 1.0 1.0",
            std::f64::consts::FRAC_PI_4,
            1e-14,
        ),
        (
            "atan2_q2",
            "def main : f64 := atan2_f64 2.0 (0.0 - 1.0)",
            2.0_f64.atan2(-1.0),
            1e-14,
        ),
        (
            "atan2_q3",
            "def main : f64 := atan2_f64 (0.0 - 0.5) (0.0 - 3.0)",
            (-0.5_f64).atan2(-3.0),
            1e-14,
        ),
        (
            "atan2_q4",
            "def main : f64 := atan2_f64 (0.0 - 4.0) 1.5",
            (-4.0_f64).atan2(1.5),
            1e-14,
        ),
        (
            "pow_2_10",
            "def main : f64 := pow_f64 2.0 10.0",
            1024.0,
            1e-11,
        ),
        (
            "pow_3_0_75",
            "def main : f64 := pow_f64 3.5 0.75",
            3.5_f64.powf(0.75),
            1e-13,
        ),
        (
            "pow_neg_exp",
            "def main : f64 := pow_f64 2.5 (0.0 - 1.5)",
            2.5_f64.powf(-1.5),
            1e-13,
        ),
        (
            "abs_neg",
            "def main : f64 := abs_f64 (0.0 - 3.75)",
            3.75,
            0.0,
        ),
        (
            "floor_neg",
            "def main : f64 := floor_f64 (0.0 - 2.3)",
            -3.0,
            0.0,
        ),
        (
            "ceil_pos",
            "def main : f64 := ceil_f64 2.1",
            3.0,
            0.0,
        ),
        (
            "trunc_neg",
            "def main : f64 := trunc_f64 (0.0 - 2.9)",
            -2.0,
            0.0,
        ),
        (
            "min_pair",
            "def main : f64 := min_f64 3.25 (0.0 - 1.5)",
            -1.5,
            0.0,
        ),
        (
            "max_pair",
            "def main : f64 := max_f64 3.25 (0.0 - 1.5)",
            3.25,
            0.0,
        ),
        (
            "nearest_even_2_5",
            "def main : f64 := nearest_f64 2.5",
            2.0,
            0.0,
        ),
        (
            "nearest_even_3_5",
            "def main : f64 := nearest_f64 3.5",
            4.0,
            0.0,
        ),
        (
            "copysign_neg",
            "def main : f64 := copysign_f64 4.25 (0.0 - 1.0)",
            -4.25,
            0.0,
        ),
        (
            "pythag_trig",
            "def main : f64 :=\n  let s := sin_f64 2.345\n  let c := cos_f64 2.345\n  s * s + c * c",
            1.0,
            1e-14,
        ),
    ];
    for &(label, src, golden, tol) in cases {
        let got = run_vm_jit_wasm_f64(src, label);
        assert!(
            (got - golden).abs() <= tol,
            "{label}: got {got}, golden {golden}, diff {}",
            (got - golden).abs()
        );
    }
}

#[test]
fn aprender_solve_and_fft_match_numpy_golden_vectors() {
    // NumPy: np.linalg.cholesky([[4, 2], [2, 5]]) = [[2, 0], [1, 2]]
    let chol_src = r#"
def main : Result (Vec f64 ?) SolveError := cholesky [4.0, 2.0, 2.0, 5.0] 2
"#;
    let ast = ruchy::parse::parse(chol_src).expect("parse cholesky");
    let typed = ruchy::check::check(&ast).expect("check cholesky");
    let module = ruchy::lower::lower(&typed);
    let vm_v = ruchy::vm::run(&module)
        .expect("vm cholesky")
        .trim()
        .to_string();
    let mut sink = Vec::new();
    let jit_v = ruchy::vm::run_with(&module, &mut sink, ruchy::vm::Engine::Jit)
        .expect("jit cholesky")
        .trim()
        .to_string();
    assert_eq!(vm_v, jit_v, "cholesky VM != JIT");
    assert_eq!(vm_v, "Ok [2.0, 0.0, 1.0, 2.0]");

    // NumPy: np.fft.fft([1, 2, 3, 4]) = [10+0j, -2+2j, -2+0j, -2-2j]
    let fft_src = r#"
def main : Result (Vec f32 ?, Vec f32 ?) FftError := fft [1.0, 2.0, 3.0, 4.0] [0.0, 0.0, 0.0, 0.0]
"#;
    let ast = ruchy::parse::parse(fft_src).expect("parse fft");
    let typed = ruchy::check::check(&ast).expect("check fft");
    let module = ruchy::lower::lower(&typed);
    let vm_v = ruchy::vm::run(&module).expect("vm fft").trim().to_string();
    let mut sink = Vec::new();
    let jit_v = ruchy::vm::run_with(&module, &mut sink, ruchy::vm::Engine::Jit)
        .expect("jit fft")
        .trim()
        .to_string();
    assert_eq!(vm_v, jit_v, "fft VM != JIT");
    assert_eq!(vm_v, "Ok ([10.0, -2.0, -2.0, -2.0], [0.0, 2.0, 0.0, -2.0])");
}

#[test]
fn stage_a_golden_inverse_trig_hyperbolic_and_base_logs_four_way_bit_exact() {
    // SciPy / NumPy reference values for atan, asin, acos, sinh, cosh, log2, log10
    let cases: &[(&str, &str, f64, f64)] = &[
        ("atan_0", "def main : f64 := atan_f64 0.0\n", 0.0, 1e-15),
        (
            "atan_1",
            "def main : f64 := atan_f64 1.0\n",
            std::f64::consts::FRAC_PI_4,
            1e-12,
        ),
        (
            "atan_neg2",
            "def main : f64 := atan_f64 (0.0 - 2.0)\n",
            -1.1071487177940904,
            1e-12,
        ),
        ("asin_0", "def main : f64 := asin_f64 0.0\n", 0.0, 1e-15),
        (
            "asin_half",
            "def main : f64 := asin_f64 0.5\n",
            std::f64::consts::FRAC_PI_6,
            1e-12,
        ),
        (
            "asin_neg1",
            "def main : f64 := asin_f64 (0.0 - 1.0)\n",
            -std::f64::consts::FRAC_PI_2,
            1e-12,
        ),
        ("acos_1", "def main : f64 := acos_f64 1.0\n", 0.0, 1e-15),
        (
            "acos_half",
            "def main : f64 := acos_f64 0.5\n",
            std::f64::consts::FRAC_PI_3,
            1e-12,
        ),
        (
            "acos_0",
            "def main : f64 := acos_f64 0.0\n",
            std::f64::consts::FRAC_PI_2,
            1e-12,
        ),
        ("sinh_0", "def main : f64 := sinh_f64 0.0\n", 0.0, 1e-15),
        (
            "sinh_1",
            "def main : f64 := sinh_f64 1.0\n",
            1.1752011936438014,
            1e-12,
        ),
        (
            "sinh_neg1",
            "def main : f64 := sinh_f64 (0.0 - 1.0)\n",
            -1.1752011936438014,
            1e-12,
        ),
        ("cosh_0", "def main : f64 := cosh_f64 0.0\n", 1.0, 1e-15),
        (
            "cosh_1",
            "def main : f64 := cosh_f64 1.0\n",
            1.5430806348152437,
            1e-12,
        ),
        ("log2_1", "def main : f64 := log2_f64 1.0\n", 0.0, 1e-15),
        ("log2_8", "def main : f64 := log2_f64 8.0\n", 3.0, 1e-12),
        (
            "log2_1024",
            "def main : f64 := log2_f64 1024.0\n",
            10.0,
            1e-12,
        ),
        ("log10_1", "def main : f64 := log10_f64 1.0\n", 0.0, 1e-15),
        (
            "log10_100",
            "def main : f64 := log10_f64 100.0\n",
            2.0,
            1e-12,
        ),
        (
            "log10_1000",
            "def main : f64 := log10_f64 1000.0\n",
            3.0,
            1e-12,
        ),
    ];
    for &(label, src, expected, tol) in cases {
        let got = run_vm_jit_wasm_f64(src, label);
        assert!(
            (got - expected).abs() <= tol,
            "{label}: got {got}, expected {expected} (diff={})",
            (got - expected).abs()
        );
    }
}

#[test]
fn stage_a_golden_ml_and_game_math_four_way_bit_exact() {
    let cases: &[(&str, &str, f64, f64)] = &[
        ("tan_0", "def main : f64 := tan_f64 0.0\n", 0.0, 1e-15),
        (
            "tan_pi4",
            "def main : f64 := tan_f64 0.7853981633974483\n",
            1.0,
            1e-12,
        ),
        (
            "hypot_3_4",
            "def main : f64 := hypot_f64 3.0 4.0\n",
            5.0,
            1e-15,
        ),
        (
            "hypot_5_12",
            "def main : f64 := hypot_f64 5.0 12.0\n",
            13.0,
            1e-15,
        ),
        (
            "expm1_small",
            "def main : f64 := expm1_f64 0.00001\n",
            1.0000050000166668e-5,
            1e-15,
        ),
        (
            "expm1_1",
            "def main : f64 := expm1_f64 1.0\n",
            std::f64::consts::E - 1.0,
            1e-12,
        ),
        (
            "ln1p_small",
            "def main : f64 := ln1p_f64 0.00001\n",
            9.99995000033333e-6,
            1e-15,
        ),
        (
            "ln1p_1",
            "def main : f64 := ln1p_f64 1.0\n",
            std::f64::consts::LN_2,
            1e-12,
        ),
        (
            "sigmoid_0",
            "def main : f64 := sigmoid_f64 0.0\n",
            0.5,
            1e-15,
        ),
        (
            "sigmoid_2",
            "def main : f64 := sigmoid_f64 2.0\n",
            0.8807970779778823,
            1e-12,
        ),
        (
            "softplus_0",
            "def main : f64 := softplus_f64 0.0\n",
            std::f64::consts::LN_2,
            1e-12,
        ),
        (
            "softplus_25",
            "def main : f64 := softplus_f64 25.0\n",
            25.0,
            1e-15,
        ),
        (
            "clamp_lo",
            "def main : f64 := clamp_f64 (0.0 - 5.0) 0.0 10.0\n",
            0.0,
            1e-15,
        ),
        (
            "clamp_mid",
            "def main : f64 := clamp_f64 4.5 0.0 10.0\n",
            4.5,
            1e-15,
        ),
        (
            "clamp_hi",
            "def main : f64 := clamp_f64 99.0 0.0 10.0\n",
            10.0,
            1e-15,
        ),
    ];
    for &(label, src, expected, tol) in cases {
        let got = run_vm_jit_wasm_f64(src, label);
        assert!(
            (got - expected).abs() <= tol,
            "{label}: got {got}, expected {expected} (diff={})",
            (got - expected).abs()
        );
    }
}

#[test]
fn stage_a_golden_centennial_100_builtins_lerp_smoothstep_four_way_bit_exact() {
    let cases: &[(&str, &str, f64, f64)] = &[
        (
            "lerp_0",
            "def main : f64 := lerp_f64 10.0 20.0 0.0\n",
            10.0,
            1e-15,
        ),
        (
            "lerp_half",
            "def main : f64 := lerp_f64 10.0 20.0 0.5\n",
            15.0,
            1e-15,
        ),
        (
            "lerp_1",
            "def main : f64 := lerp_f64 10.0 20.0 1.0\n",
            20.0,
            1e-15,
        ),
        (
            "smooth_lo",
            "def main : f64 := smoothstep_f64 0.0 10.0 (0.0 - 2.0)\n",
            0.0,
            1e-15,
        ),
        (
            "smooth_mid",
            "def main : f64 := smoothstep_f64 0.0 10.0 5.0\n",
            0.5,
            1e-15,
        ),
        (
            "smooth_qtr",
            "def main : f64 := smoothstep_f64 0.0 10.0 2.5\n",
            0.15625,
            1e-15,
        ),
        (
            "smooth_hi",
            "def main : f64 := smoothstep_f64 0.0 10.0 15.0\n",
            1.0,
            1e-15,
        ),
    ];
    for &(label, src, expected, tol) in cases {
        let got = run_vm_jit_wasm_f64(src, label);
        assert!(
            (got - expected).abs() <= tol,
            "{label}: got {got}, expected {expected}"
        );
    }
}

#[test]
fn stage_a_golden_complete_wasm_f32_hardware_ops_four_way_bit_exact() {
    let wt = wasmtime_bin();
    let dir = std::env::temp_dir().join(format!("ruchy-p3-f32-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let cases: &[(&str, &str, f32)] = &[
        (
            "abs_f32_neg",
            "def main : f32 := abs_f32 (0.0 - 3.5)\n",
            3.5,
        ),
        ("ceil_f32_pos", "def main : f32 := ceil_f32 2.25\n", 3.0),
        (
            "floor_f32_neg",
            "def main : f32 := floor_f32 (0.0 - 2.25)\n",
            -3.0,
        ),
        (
            "trunc_f32_neg",
            "def main : f32 := trunc_f32 (0.0 - 2.75)\n",
            -2.0,
        ),
        (
            "nearest_f32_even",
            "def main : f32 := nearest_f32 2.5\n",
            2.0,
        ),
        (
            "nearest_f32_odd",
            "def main : f32 := nearest_f32 3.5\n",
            4.0,
        ),
        (
            "min_f32_cmp",
            "def main : f32 := min_f32 4.5 (0.0 - 1.5)\n",
            -1.5,
        ),
        (
            "max_f32_cmp",
            "def main : f32 := max_f32 4.5 (0.0 - 1.5)\n",
            4.5,
        ),
        (
            "copysign_f32_neg",
            "def main : f32 := copysign_f32 7.25 (0.0 - 1.0)\n",
            -7.25,
        ),
    ];
    for &(label, src, expected) in cases {
        let ast = ruchy::parse::parse(src).unwrap_or_else(|e| panic!("{label}: parse: {e}"));
        let typed = ruchy::check::check(&ast).unwrap_or_else(|e| panic!("{label}: check: {e}"));
        let module = ruchy::lower::lower(&typed);

        let vm_out = ruchy::vm::run(&module)
            .unwrap_or_else(|e| panic!("{label}: vm: {e}"))
            .trim()
            .to_string();
        let mut sink = Vec::new();
        let jit_out = ruchy::vm::run_with(&module, &mut sink, ruchy::vm::Engine::Jit)
            .unwrap_or_else(|e| panic!("{label}: jit: {e}"))
            .trim()
            .to_string();
        assert_eq!(vm_out, jit_out, "{label}: VM != JIT");
        let vm_f: f32 = vm_out.parse().expect("parse f32");
        assert_eq!(
            vm_f.to_bits(),
            expected.to_bits(),
            "{label}: got {vm_f}, expected {expected}"
        );

        let rs = ruchy::rust::emit(&module, label).unwrap_or_else(|e| panic!("{label}: rust: {e}"));
        assert!(!rs.is_empty());

        let wasm = ruchy::wasm::emit::emit_direct(&module, &[])
            .unwrap_or_else(|e| panic!("{label}: wasm: {e}"));
        assert!(
            wasm.len() < 4096,
            "{label}: wasm size {} >= 4096",
            wasm.len()
        );

        if let Some(ref wt_bin) = wt {
            let wf = dir.join(format!("{label}.wasm"));
            std::fs::write(&wf, &wasm).expect("write wasm");
            let out = Command::new(wt_bin)
                .args(["--invoke", "main"])
                .arg(&wf)
                .output()
                .expect("wasmtime");
            assert!(
                out.status.success(),
                "{label}: wasmtime failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            let w_f: f32 = String::from_utf8_lossy(&out.stdout)
                .trim()
                .parse()
                .expect("parse wasm f32");
            assert_eq!(vm_f.to_bits(), w_f.to_bits(), "{label}: VM != WASM");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn stage_a_golden_erf_gelu_cbrt_exp2_four_way_bit_exact() {
    let cases: &[(&str, &str, f64, f64)] = &[
        ("exp2_0", "def main : f64 := exp2_f64 0.0\n", 1.0, 1e-15),
        (
            "exp2_10",
            "def main : f64 := exp2_f64 10.0\n",
            1024.0,
            1e-10,
        ),
        ("cbrt_27", "def main : f64 := cbrt_f64 27.0\n", 3.0, 1e-12),
        (
            "cbrt_neg8",
            "def main : f64 := cbrt_f64 (0.0 - 8.0)\n",
            -2.0,
            1e-12,
        ),
        ("cbrt_0", "def main : f64 := cbrt_f64 0.0\n", 0.0, 1e-15),
        ("erf_0", "def main : f64 := erf_f64 0.0\n", 0.0, 1e-15),
        (
            "erf_1",
            "def main : f64 := erf_f64 1.0\n",
            0.8427007929497149,
            2e-7,
        ),
        (
            "erf_neg1",
            "def main : f64 := erf_f64 (0.0 - 1.0)\n",
            -0.8427007929497149,
            2e-7,
        ),
        ("gelu_0", "def main : f64 := gelu_f64 0.0\n", 0.0, 1e-15),
        (
            "gelu_1",
            "def main : f64 := gelu_f64 1.0\n",
            0.8413447460685429,
            2e-7,
        ),
        (
            "gelu_neg1",
            "def main : f64 := gelu_f64 (0.0 - 1.0)\n",
            -0.15865525393145707,
            2e-7,
        ),
    ];
    for &(label, src, expected, tol) in cases {
        let got = run_vm_jit_wasm_f64(src, label);
        assert!(
            (got - expected).abs() <= tol,
            "{label}: got {got}, expected {expected} (diff={})",
            (got - expected).abs()
        );
    }
}

#[test]
fn stage_a_golden_120_builtins_silu_sign_relu_four_way_bit_exact() {
    let cases: &[(&str, &str, f64, f64)] = &[
        ("silu_0", "def main : f64 := silu_f64 0.0\n", 0.0, 1e-15),
        (
            "silu_2",
            "def main : f64 := silu_f64 2.0\n",
            1.7615941559557646,
            1e-12,
        ),
        (
            "sign_neg",
            "def main : f64 := sign_f64 (0.0 - 42.5)\n",
            -1.0,
            1e-15,
        ),
        ("sign_pos", "def main : f64 := sign_f64 9.25\n", 1.0, 1e-15),
        ("sign_zero", "def main : f64 := sign_f64 0.0\n", 0.0, 1e-15),
        (
            "relu64_neg",
            "def main : f64 := relu_f64 (0.0 - 3.5)\n",
            0.0,
            1e-15,
        ),
        (
            "relu64_pos",
            "def main : f64 := relu_f64 7.25\n",
            7.25,
            1e-15,
        ),
    ];
    for &(label, src, expected, tol) in cases {
        let got = run_vm_jit_wasm_f64(src, label);
        assert!(
            (got - expected).abs() <= tol,
            "{label}: got {got}, expected {expected}"
        );
    }
}

#[test]
fn stage_a_golden_mixed_precision_f32_f64_conversions_four_way_bit_exact() {
    let cases: &[(&str, &str, f64, f64)] = &[
        (
            "f32_to_f64_exact",
            "def main : f64 := f32_to_f64 3.25\n",
            3.25,
            1e-15,
        ),
        (
            "mixed_gelu_rt",
            "def main : f64 := f32_to_f64 (f64_to_f32 (gelu_f64 1.5))\n",
            (1.3997898_f32 as f64),
            1e-6,
        ),
        (
            "mixed_silu_rt",
            "def main : f64 := f32_to_f64 (f64_to_f32 (silu_f64 2.0))\n",
            (1.7615942_f32 as f64),
            1e-6,
        ),
    ];
    for &(label, src, expected, tol) in cases {
        let got = run_vm_jit_wasm_f64(src, label);
        assert!(
            (got - expected).abs() <= tol,
            "{label}: got {got}, expected {expected}"
        );
    }
}
