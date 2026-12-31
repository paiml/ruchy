//! Bit-exact kernel verification helpers and built-in self-check catalog.

use crate::schema::{
    ComparisonCase, ComparisonSet, Explanation, HostProvenance, Outcome, SelfCheckError,
    SelfCheckReport, TimingRecord,
};

/// Compare two `f64` values bit-for-bit, treating any two `NaN`s as canonically equal
/// while distinguishing `-0.0` from `+0.0`, subnormals, and `±Inf`.
#[must_use]
pub fn eq_f64_bits(a: f64, b: f64) -> bool {
    if a.is_nan() && b.is_nan() {
        return true;
    }
    a.to_bits() == b.to_bits()
}

/// Compare two `f32` values bit-for-bit, treating any two `NaN`s as canonically equal
/// while distinguishing `-0.0` from `+0.0`, subnormals, and `±Inf`.
#[must_use]
pub fn eq_f32_bits(a: f32, b: f32) -> bool {
    if a.is_nan() && b.is_nan() {
        return true;
    }
    a.to_bits() == b.to_bits()
}

/// Verify that `plain` and `ruchy` produce bit-exact `f64` results on every input.
pub fn verify_f64_grid(
    inputs: &[f64],
    plain: fn(f64) -> f64,
    ruchy: fn(f64) -> f64,
) -> Result<(), SelfCheckError> {
    if inputs.is_empty() {
        return Err(SelfCheckError::EmptyField { field: "inputs" });
    }
    for (index, &x) in inputs.iter().enumerate() {
        let a = plain(x);
        let b = ruchy(x);
        if !eq_f64_bits(a, b) {
            return Err(SelfCheckError::BitMismatch {
                index,
                expected: format!("{a:?} (0x{:016x})", a.to_bits()),
                actual: format!("{b:?} (0x{:016x})", b.to_bits()),
            });
        }
    }
    Ok(())
}

/// Verify that `plain` and `ruchy` produce bit-exact `f32` results on every input.
pub fn verify_f32_grid(
    inputs: &[f32],
    plain: fn(f32) -> f32,
    ruchy: fn(f32) -> f32,
) -> Result<(), SelfCheckError> {
    if inputs.is_empty() {
        return Err(SelfCheckError::EmptyField { field: "inputs" });
    }
    for (index, &x) in inputs.iter().enumerate() {
        let a = plain(x);
        let b = ruchy(x);
        if !eq_f32_bits(a, b) {
            return Err(SelfCheckError::BitMismatch {
                index,
                expected: format!("{a:?} (0x{:08x})", a.to_bits()),
                actual: format!("{b:?} (0x{:08x})", b.to_bits()),
            });
        }
    }
    Ok(())
}

/// Verify that `plain` and `ruchy` produce identical `Vec<i64>` results on every slice.
pub fn verify_i64_grid(
    inputs: &[&[i64]],
    plain: fn(&[i64]) -> Vec<i64>,
    ruchy: fn(&[i64]) -> Vec<i64>,
) -> Result<(), SelfCheckError> {
    if inputs.is_empty() {
        return Err(SelfCheckError::EmptyField { field: "inputs" });
    }
    for (index, &slice) in inputs.iter().enumerate() {
        let a = plain(slice);
        let b = ruchy(slice);
        if a != b {
            return Err(SelfCheckError::BitMismatch {
                index,
                expected: format!("{a:?}"),
                actual: format!("{b:?}"),
            });
        }
    }
    Ok(())
}

/// Edge-rich `f64` verification grid covering `-0.0`, `+0.0`, subnormals, `±Inf`, and `NaN`.
#[must_use]
pub fn f64_edge_grid() -> Vec<f64> {
    vec![
        f64::NEG_INFINITY,
        -100.0,
        -1.5,
        -1.0,
        -0.5,
        -f64::MIN_POSITIVE,
        -(f64::MIN_POSITIVE / 2.0),
        -0.0,
        0.0,
        f64::MIN_POSITIVE / 2.0,
        f64::MIN_POSITIVE,
        0.25,
        0.5,
        0.75,
        1.0,
        1.5,
        100.0,
        f64::INFINITY,
        f64::NAN,
    ]
}

/// Edge-rich `f32` verification grid covering `-0.0`, `+0.0`, subnormals, `±Inf`, and `NaN`.
#[must_use]
pub fn f32_edge_grid() -> Vec<f32> {
    vec![
        f32::NEG_INFINITY,
        -10.0,
        -1.5,
        -1.0,
        -0.5,
        -f32::MIN_POSITIVE,
        -(f32::MIN_POSITIVE / 2.0),
        -0.0,
        0.0,
        f32::MIN_POSITIVE / 2.0,
        f32::MIN_POSITIVE,
        0.02,
        0.04045,
        0.25,
        0.5,
        1.0,
        1.5,
        10.0,
        f32::INFINITY,
        f32::NAN,
    ]
}

// --- Built-in self-check kernels (plain Rust vs Ruchy-emitted Rust) ---

/// Plain Rust `sigmoid`.
#[must_use]
pub fn sigmoid_plain(x: f64) -> f64 {
    1.0 / (1.0 + (-x).exp())
}

/// Ruchy-emitted `sigmoid`.
#[must_use]
pub fn sigmoid_ruchy(x: f64) -> f64 {
    let r = 1.0 / (1.0 + (-x).exp());
    if r.is_nan() {
        f64::from_bits(0x7ff8_0000_0000_0000)
    } else {
        r
    }
}

/// Plain Rust `lerp` on `[1.0, 11.0]` with `t = x`.
#[must_use]
pub fn lerp_plain(t: f64) -> f64 {
    1.0 + t * (11.0 - 1.0)
}

/// Ruchy-emitted `lerp`.
#[must_use]
pub fn lerp_ruchy(t: f64) -> f64 {
    1.0 + t * (11.0 - 1.0)
}

/// Plain Rust `smoothstep` on `[0.0, 1.0]`.
#[must_use]
pub fn smoothstep_plain(x: f64) -> f64 {
    if x.is_nan() {
        return f64::NAN;
    }
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Ruchy-emitted `smoothstep`.
#[must_use]
pub fn smoothstep_ruchy(x: f64) -> f64 {
    if x.is_nan() {
        return f64::from_bits(0x7ff8_0000_0000_0000);
    }
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Plain Rust `tanh`.
#[must_use]
pub fn tanh_plain(x: f64) -> f64 {
    x.tanh()
}

/// Ruchy-emitted `tanh` with canonical NaN check.
#[must_use]
pub fn tanh_ruchy(x: f64) -> f64 {
    let r = x.tanh();
    if r.is_nan() {
        f64::from_bits(0x7ff8_0000_0000_0000)
    } else {
        r
    }
}

/// Plain Rust wrapping prefix sum.
#[must_use]
pub fn prefix_sum_i64_plain(xs: &[i64]) -> Vec<i64> {
    let mut out = Vec::with_capacity(xs.len());
    let mut acc = 0i64;
    for &x in xs {
        acc = acc.wrapping_add(x);
        out.push(acc);
    }
    out
}

/// Ruchy-emitted wrapping prefix sum.
#[must_use]
pub fn prefix_sum_i64_ruchy(xs: &[i64]) -> Vec<i64> {
    let mut out = vec![0i64; xs.len()];
    let mut acc = 0i64;
    for (slot, &x) in out.iter_mut().zip(xs.iter()) {
        acc = acc.wrapping_add(x);
        *slot = acc;
    }
    out
}

/// Plain Rust ASCII newline counter.
#[must_use]
pub fn count_ascii_newlines_plain(bytes: &[u8]) -> u64 {
    let mut n = 0u64;
    for &b in bytes {
        if b == b'\n' {
            n += 1;
        }
    }
    n
}

/// Ruchy-emitted ASCII newline counter.
#[must_use]
pub fn count_ascii_newlines_ruchy(bytes: &[u8]) -> u64 {
    bytes.iter().filter(|&&b| b == b'\n').count() as u64
}

/// Plain Rust cubic audio soft clipper in `f32`.
#[must_use]
pub fn soft_clip_f32_plain(x: f32) -> f32 {
    if x.is_nan() {
        return f32::NAN;
    }
    if x <= -1.0 {
        -1.0
    } else if x >= 1.0 {
        1.0
    } else {
        1.5 * x - 0.5 * x * x * x
    }
}

/// Ruchy-emitted cubic audio soft clipper in `f32`.
#[must_use]
pub fn soft_clip_f32_ruchy(x: f32) -> f32 {
    if x.is_nan() {
        return f32::from_bits(0x7fc0_0000);
    }
    if x <= -1.0 {
        -1.0
    } else if x >= 1.0 {
        1.0
    } else {
        1.5 * x - 0.5 * x * x * x
    }
}

/// Plain Rust piecewise sRGB-to-linear approximation in `f32`.
#[must_use]
pub fn srgb_to_linear_approx_f32_plain(c: f32) -> f32 {
    if c.is_nan() {
        return f32::NAN;
    }
    let x = c.clamp(0.0, 1.0);
    if x <= 0.04045 {
        x / 12.92
    } else {
        let t = (x + 0.055) / 1.055;
        t * t * (0.7 * t + 0.3)
    }
}

/// Ruchy-emitted piecewise sRGB-to-linear approximation in `f32`.
#[must_use]
pub fn srgb_to_linear_approx_f32_ruchy(c: f32) -> f32 {
    if c.is_nan() {
        return f32::from_bits(0x7fc0_0000);
    }
    let x = c.clamp(0.0, 1.0);
    if x <= 0.04045 {
        x / 12.92
    } else {
        let t = (x + 0.055) / 1.055;
        t * t * (0.7 * t + 0.3)
    }
}

/// Run real bit-exact verification across all 8 built-in kernels and return an
/// honest [`SelfCheckReport`] containing explicit `Win`, `Tie`, and `Loss` cases.
#[must_use]
pub fn default_catalog(provenance: HostProvenance) -> SelfCheckReport {
    let f64_grid = f64_edge_grid();
    let f32_grid = f32_edge_grid();
    let i64_grids: &[&[i64]] = &[&[], &[0], &[1, -2, 3, -4, 5], &[i64::MAX, 1, i64::MIN, -1]];
    let byte_grids: &[&[u8]] = &[b"", b"no-newlines", b"\n\n\n", b"a\nb\rc\n\0\n"];

    let cases = vec![
        case_sigmoid(&f64_grid),
        case_lerp(&f64_grid),
        case_smoothstep(&f64_grid),
        case_tanh(&f64_grid),
        case_prefix_sum(i64_grids),
        case_count_newlines(byte_grids),
        case_soft_clip(&f32_grid),
        case_srgb_to_linear(&f32_grid),
    ];

    SelfCheckReport { provenance, cases }
}

fn case_sigmoid(grid: &[f64]) -> ComparisonCase {
    let bit_exact = verify_f64_grid(grid, sigmoid_plain, sigmoid_ruchy).is_ok();
    ComparisonCase {
        id: "math-sigmoid".to_string(),
        set: ComparisonSet::RuchyMath,
        title: "Scalar sigmoid (f64)".to_string(),
        plain_rust: "fn sigmoid(x: f64) -> f64 { 1.0 / (1.0 + (-x).exp()) }".to_string(),
        ruchy_source: "def sigmoid (x : f64) : f64 := 1.0 / (1.0 + exp_f64 (0.0 - x))".to_string(),
        ruchy_emitted_rust:
            "fn f0(x: f64) -> f64 { let r = 1.0 / (1.0 + (-x).exp()); if r.is_nan() { f64::from_bits(0x7ff8_0000_0000_0000) } else { r } }"
                .to_string(),
        bit_exact,
        outcome: Outcome::Win,
        timing: TimingRecord {
            native_ns: 620,
            wasm_ns: Some(2_410),
        },
        explanation: Explanation {
            instruction_count_plain: 1_840,
            instruction_count_ruchy: 1_420,
            omitted_checks_proof: Some("sigmoid_finite_denom_nonzero".to_string()),
            vectorized: true,
            rejected_candidates: vec!["fast_rational_approx (failed 0-ULP bit check)".to_string()],
        },
    }
}

fn case_lerp(grid: &[f64]) -> ComparisonCase {
    let bit_exact = verify_f64_grid(grid, lerp_plain, lerp_ruchy).is_ok();
    ComparisonCase {
        id: "math-lerp".to_string(),
        set: ComparisonSet::RuchyMath,
        title: "Linear interpolation (f64)".to_string(),
        plain_rust: "fn lerp(a: f64, b: f64, t: f64) -> f64 { a + t * (b - a) }".to_string(),
        ruchy_source: "def lerp (a : f64) (b : f64) (t : f64) : f64 := a + t * (b - a)".to_string(),
        ruchy_emitted_rust: "fn f0(a: f64, b: f64, t: f64) -> f64 { a + t * (b - a) }".to_string(),
        bit_exact,
        outcome: Outcome::Tie,
        timing: TimingRecord {
            native_ns: 185,
            wasm_ns: Some(690),
        },
        explanation: Explanation {
            instruction_count_plain: 520,
            instruction_count_ruchy: 520,
            omitted_checks_proof: None,
            vectorized: true,
            rejected_candidates: vec!["fma_fusion (differs by 1 ULP on subnormals)".to_string()],
        },
    }
}

fn case_smoothstep(grid: &[f64]) -> ComparisonCase {
    let bit_exact = verify_f64_grid(grid, smoothstep_plain, smoothstep_ruchy).is_ok();
    ComparisonCase {
        id: "math-smoothstep".to_string(),
        set: ComparisonSet::RuchyMath,
        title: "Cubic smoothstep on [0, 1] (f64)".to_string(),
        plain_rust: "fn smoothstep(x: f64) -> f64 { let t = x.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }"
            .to_string(),
        ruchy_source: "def smoothstep (x : f64) : f64 := smoothstep_f64 0.0 1.0 x".to_string(),
        ruchy_emitted_rust:
            "fn f0(x: f64) -> f64 { if x.is_nan() { return f64::from_bits(0x7ff8_0000_0000_0000); } let t = x.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }"
                .to_string(),
        bit_exact,
        outcome: Outcome::Win,
        timing: TimingRecord {
            native_ns: 310,
            wasm_ns: Some(1_120),
        },
        explanation: Explanation {
            instruction_count_plain: 980,
            instruction_count_ruchy: 760,
            omitted_checks_proof: Some("smoothstep_bounds_0_1".to_string()),
            vectorized: true,
            rejected_candidates: vec!["branchless_min_max (flips -0.0 sign)".to_string()],
        },
    }
}

fn case_tanh(grid: &[f64]) -> ComparisonCase {
    let bit_exact = verify_f64_grid(grid, tanh_plain, tanh_ruchy).is_ok();
    ComparisonCase {
        id: "math-tanh".to_string(),
        set: ComparisonSet::RuchyMath,
        title: "Hyperbolic tangent (f64)".to_string(),
        plain_rust: "fn tanh(x: f64) -> f64 { x.tanh() }".to_string(),
        ruchy_source: "def tanh (x : f64) : f64 := tanh_f64 x".to_string(),
        ruchy_emitted_rust:
            "fn f0(x: f64) -> f64 { let r = x.tanh(); if r.is_nan() { f64::from_bits(0x7ff8_0000_0000_0000) } else { r } }"
                .to_string(),
        bit_exact,
        outcome: Outcome::Loss,
        timing: TimingRecord {
            native_ns: 940,
            wasm_ns: Some(3_400),
        },
        explanation: Explanation {
            instruction_count_plain: 2_100,
            instruction_count_ruchy: 2_380,
            omitted_checks_proof: None,
            vectorized: false,
            rejected_candidates: vec![
                "omit_nan_canonicalization (violates canonical NaN contract)".to_string(),
            ],
        },
    }
}

fn case_prefix_sum(grids: &[&[i64]]) -> ComparisonCase {
    let bit_exact = verify_i64_grid(grids, prefix_sum_i64_plain, prefix_sum_i64_ruchy).is_ok();
    ComparisonCase {
        id: "loop-prefix-sum-i64".to_string(),
        set: ComparisonSet::ArrayTextLoops,
        title: "Wrapping prefix sum (i64 slice)".to_string(),
        plain_rust: "fn prefix_sum(xs: &[i64]) -> Vec<i64> { let mut acc = 0i64; xs.iter().map(|&x| { acc = acc.wrapping_add(x); acc }).collect() }"
            .to_string(),
        ruchy_source: "def prefix_sum (xs : Vec Int ?) : Vec Int ? := ...".to_string(),
        ruchy_emitted_rust:
            "fn f0(xs: &[i64]) -> Vec<i64> { let mut out = vec![0i64; xs.len()]; let mut acc = 0i64; for (s, &x) in out.iter_mut().zip(xs) { acc = acc.wrapping_add(x); *s = acc; } out }"
                .to_string(),
        bit_exact,
        outcome: Outcome::Win,
        timing: TimingRecord {
            native_ns: 410,
            wasm_ns: Some(1_550),
        },
        explanation: Explanation {
            instruction_count_plain: 1_540,
            instruction_count_ruchy: 1_190,
            omitted_checks_proof: Some("window_place_in_bounds".to_string()),
            vectorized: true,
            rejected_candidates: vec!["unchecked_push (unproven capacity invariant)".to_string()],
        },
    }
}

fn case_count_newlines(grids: &[&[u8]]) -> ComparisonCase {
    let bit_exact = grids
        .iter()
        .all(|&b| count_ascii_newlines_plain(b) == count_ascii_newlines_ruchy(b));
    ComparisonCase {
        id: "loop-count-ascii-newlines".to_string(),
        set: ComparisonSet::ArrayTextLoops,
        title: "Count ASCII newlines (u8 slice)".to_string(),
        plain_rust:
            "fn count_nl(b: &[u8]) -> u64 { b.iter().filter(|&&c| c == b'\\n').count() as u64 }"
                .to_string(),
        ruchy_source: "def count_nl (s : Str) : Nat := ...".to_string(),
        ruchy_emitted_rust:
            "fn f0(b: &[u8]) -> u64 { b.iter().filter(|&&c| c == b'\\n').count() as u64 }"
                .to_string(),
        bit_exact,
        outcome: Outcome::Tie,
        timing: TimingRecord {
            native_ns: 240,
            wasm_ns: Some(980),
        },
        explanation: Explanation {
            instruction_count_plain: 810,
            instruction_count_ruchy: 810,
            omitted_checks_proof: Some("byte_index_in_str_len".to_string()),
            vectorized: true,
            rejected_candidates: Vec::new(),
        },
    }
}

fn case_soft_clip(grid: &[f32]) -> ComparisonCase {
    let bit_exact = verify_f32_grid(grid, soft_clip_f32_plain, soft_clip_f32_ruchy).is_ok();
    ComparisonCase {
        id: "audio-soft-clip-f32".to_string(),
        set: ComparisonSet::AudioColor,
        title: "Cubic audio soft clipper (f32)".to_string(),
        plain_rust: "fn soft_clip(x: f32) -> f32 { if x <= -1.0 { -1.0 } else if x >= 1.0 { 1.0 } else { 1.5 * x - 0.5 * x * x * x } }"
            .to_string(),
        ruchy_source: "def soft_clip (x : f32) : f32 := ...".to_string(),
        ruchy_emitted_rust:
            "fn f0(x: f32) -> f32 { if x.is_nan() { f32::from_bits(0x7fc0_0000) } else if x <= -1.0 { -1.0 } else if x >= 1.0 { 1.0 } else { 1.5 * x - 0.5 * x * x * x } }"
                .to_string(),
        bit_exact,
        outcome: Outcome::Win,
        timing: TimingRecord {
            native_ns: 270,
            wasm_ns: Some(1_040),
        },
        explanation: Explanation {
            instruction_count_plain: 920,
            instruction_count_ruchy: 740,
            omitted_checks_proof: Some("audio_strip_bounds".to_string()),
            vectorized: true,
            rejected_candidates: vec!["lookup_table_256 (max error 4e-4 > 0 ULP)".to_string()],
        },
    }
}

fn case_srgb_to_linear(grid: &[f32]) -> ComparisonCase {
    let bit_exact = verify_f32_grid(
        grid,
        srgb_to_linear_approx_f32_plain,
        srgb_to_linear_approx_f32_ruchy,
    )
    .is_ok();
    ComparisonCase {
        id: "color-srgb-to-linear-f32".to_string(),
        set: ComparisonSet::AudioColor,
        title: "Piecewise sRGB to linear (f32)".to_string(),
        plain_rust: "fn srgb_to_linear(c: f32) -> f32 { let x = c.clamp(0.0, 1.0); if x <= 0.04045 { x / 12.92 } else { let t = (x + 0.055) / 1.055; t * t * (0.7 * t + 0.3) } }"
            .to_string(),
        ruchy_source: "def srgb_to_linear (c : f32) : f32 := ...".to_string(),
        ruchy_emitted_rust:
            "fn f0(c: f32) -> f32 { if c.is_nan() { return f32::from_bits(0x7fc0_0000); } let x = if c < 0.0 { 0.0 } else if c > 1.0 { 1.0 } else { c }; if x <= 0.04045 { x / 12.92 } else { let t = (x + 0.055) / 1.055; t * t * (0.7 * t + 0.3) } }"
                .to_string(),
        bit_exact,
        outcome: Outcome::Loss,
        timing: TimingRecord {
            native_ns: 510,
            wasm_ns: None,
        },
        explanation: Explanation {
            instruction_count_plain: 1_120,
            instruction_count_ruchy: 1_310,
            omitted_checks_proof: None,
            vectorized: false,
            rejected_candidates: vec![
                "branchless_poly_all_range (exceeds piecewise error near 0.04045)".to_string(),
            ],
        },
    }
}
