//! Zero-dependency parity and benchmark harness for the seven prioritized
//! `aprender` hot-kernel targets (`dot`, `argmax`, `cosine`, `axpy`,
//! `softmax`, `rmsnorm`, `q4k_dot`).

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use std::fmt;

pub mod candidate;
pub mod reference;

use reference::{Q4K_BLOCK_SIZE, Q4K_BYTES_PER_BLOCK};

/// Errors returned by hot-kernel reference and candidate implementations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KernelError {
    /// Two related slices had different lengths.
    LengthMismatch {
        /// Expected slice length.
        expected: usize,
        /// Actual slice length observed.
        actual: usize,
    },
    /// An empty slice was supplied where at least one element is required.
    EmptyInput,
    /// A non-finite (`NaN` or infinite) value was encountered at `index`.
    NonFiniteInput {
        /// Zero-based index of the first offending element.
        index: usize,
    },
    /// A scalar hyperparameter failed validation (for example `eps <= 0.0`).
    InvalidParameter {
        /// Name of the invalid parameter.
        name: &'static str,
    },
    /// A slice length was not a multiple of the required quantization block size.
    InvalidBlockDimension {
        /// Required block multiple.
        expected_multiple: usize,
        /// Actual slice length observed.
        actual: usize,
    },
}

impl fmt::Display for KernelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LengthMismatch { expected, actual } => {
                write!(f, "length mismatch: expected {expected}, got {actual}")
            }
            Self::EmptyInput => write!(f, "empty input slice"),
            Self::NonFiniteInput { index } => {
                write!(f, "non-finite input element at index {index}")
            }
            Self::InvalidParameter { name } => write!(f, "invalid parameter: {name}"),
            Self::InvalidBlockDimension {
                expected_multiple,
                actual,
            } => write!(
                f,
                "invalid block dimension: {actual} is not a multiple of {expected_multiple}"
            ),
        }
    }
}

impl std::error::Error for KernelError {}

/// Numerical parity specification comparing candidate outputs against scalar
/// reference outputs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParitySpec {
    /// Maximum allowed absolute error.
    pub max_abs_err: f32,
    /// Maximum allowed relative error.
    pub max_rel_err: f32,
    /// Maximum allowed ULP distance across finite values (including across zero).
    pub max_ulps: u32,
}

impl ParitySpec {
    /// Returns the default strict parity tolerance for `f32` kernels.
    #[must_use]
    pub const fn strict() -> Self {
        Self {
            max_abs_err: 1.0e-5,
            max_rel_err: 1.0e-5,
            max_ulps: 16,
        }
    }

    /// Checks whether `actual` matches `expected` under this parity spec.
    ///
    /// Special IEEE-754 rules:
    /// - Both `NaN` is treated as matching; only one `NaN` fails.
    /// - Infinite values match only when both are infinite with identical sign.
    /// - Exact equality (including `-0.0 == +0.0`) always passes.
    #[must_use]
    pub fn check_f32(&self, expected: f32, actual: f32) -> bool {
        if let Some(special) = check_special_f32(expected, actual) {
            return special;
        }
        if expected == actual {
            return true;
        }
        if self.within_ulps(expected, actual) {
            return true;
        }
        let abs_err = (f64::from(expected) - f64::from(actual)).abs();
        let scale = f64::from(expected).abs().max(f64::from(actual).abs());
        abs_err <= f64::from(self.max_abs_err) || abs_err <= f64::from(self.max_rel_err) * scale
    }

    #[inline]
    fn within_ulps(&self, expected: f32, actual: f32) -> bool {
        let ea = f32_to_ordered_i64(expected);
        let eb = f32_to_ordered_i64(actual);
        ea.abs_diff(eb) <= u64::from(self.max_ulps)
    }

    /// Checks whole-slice parity between `expected` and `actual`.
    ///
    /// # Errors
    ///
    /// Returns [`ParityFailure`] on length mismatch or at the first index that
    /// violates [`Self::check_f32`].
    pub fn check_slice(&self, expected: &[f32], actual: &[f32]) -> Result<(), ParityFailure> {
        if expected.len() != actual.len() {
            return Err(ParityFailure {
                index: expected.len().min(actual.len()),
                expected: expected.len() as f32,
                actual: actual.len() as f32,
                detail: format!(
                    "slice length mismatch: expected {}, got {}",
                    expected.len(),
                    actual.len()
                ),
            });
        }
        for (i, (&e, &a)) in expected.iter().zip(actual.iter()).enumerate() {
            if !self.check_f32(e, a) {
                return Err(ParityFailure {
                    index: i,
                    expected: e,
                    actual: a,
                    detail: format!(
                        "element mismatch at index {i}: expected {e:?} (0x{:08x}), got {a:?} (0x{:08x})",
                        e.to_bits(),
                        a.to_bits()
                    ),
                });
            }
        }
        Ok(())
    }
}

impl Default for ParitySpec {
    fn default() -> Self {
        Self::strict()
    }
}

#[inline]
fn f32_to_ordered_i64(x: f32) -> i64 {
    let bits = x.to_bits() as i32;
    if bits < 0 {
        -i64::from(bits & 0x7FFF_FFFF)
    } else {
        i64::from(bits)
    }
}

#[inline]
fn check_special_f32(expected: f32, actual: f32) -> Option<bool> {
    if expected.is_nan() || actual.is_nan() {
        return Some(expected.is_nan() && actual.is_nan());
    }
    if expected.is_infinite() || actual.is_infinite() {
        return Some(
            expected.is_infinite()
                && actual.is_infinite()
                && expected.is_sign_positive() == actual.is_sign_positive(),
        );
    }
    None
}

/// Details of a single parity verification failure.
#[derive(Debug, Clone, PartialEq)]
pub struct ParityFailure {
    /// Zero-based index where mismatch occurred.
    pub index: usize,
    /// Expected reference value.
    pub expected: f32,
    /// Actual candidate value.
    pub actual: f32,
    /// Human-readable description of the failure.
    pub detail: String,
}

impl fmt::Display for ParityFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.detail)
    }
}

impl std::error::Error for ParityFailure {}

/// Per-kernel summary emitted by [`verify_all_kernels`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KernelParityResult {
    /// Kernel name.
    pub kernel: &'static str,
    /// Total test cases checked for this kernel.
    pub cases_checked: usize,
}

/// Aggregate parity verification report across all seven hot kernels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParityReport {
    /// Results for each verified kernel.
    pub results: Vec<KernelParityResult>,
}

impl ParityReport {
    /// Returns the total number of test cases verified across all kernels.
    #[must_use]
    pub fn total_cases(&self) -> usize {
        self.results.iter().map(|r| r.cases_checked).sum()
    }
}

/// Returns `true` when two `f32` slices have identical length and identical
/// IEEE-754 bit patterns at every index (including `-0.0` vs `+0.0` and `NaN`
/// payloads).
#[must_use]
pub fn slices_bit_exact(a: &[f32], b: &[f32]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b.iter())
            .all(|(x, y)| x.to_bits() == y.to_bits())
}

/// Deterministic xorshift32 PRNG for reproducible test vectors without
/// external dependencies.
#[derive(Debug, Clone)]
pub struct DeterministicRng {
    state: u32,
}

impl DeterministicRng {
    /// Creates a new deterministic PRNG from a non-zero seed.
    #[must_use]
    pub const fn new(seed: u32) -> Self {
        Self {
            state: if seed == 0 { 0x6D2B_79F5 } else { seed },
        }
    }

    /// Generates the next pseudo-random `u32`.
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.state = x;
        x
    }

    /// Generates a deterministic `f32` in `[-2.0, 2.0]`.
    pub fn next_f32(&mut self) -> f32 {
        let unit = (self.next_u32() >> 8) as f32 / ((1_u32 << 24) as f32);
        unit * 4.0 - 2.0
    }

    /// Fills a `Vec<f32>` of length `len` with deterministic values in `[-2.0, 2.0]`.
    pub fn vec_f32(&mut self, len: usize) -> Vec<f32> {
        (0..len).map(|_| self.next_f32()).collect()
    }

    /// Fills a `Vec<u8>` of length `len` with deterministic bytes.
    pub fn vec_u8(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| (self.next_u32() & 0xFF) as u8).collect()
    }
}

/// Lengths exercised across all general kernels: every short slice `0..=31`
/// plus representative medium lengths (`32`, `33`, `64`, `127`, `128`, `256`).
fn test_lengths() -> Vec<usize> {
    let mut lens: Vec<usize> = (0..=31).collect();
    lens.extend_from_slice(&[32, 33, 64, 127, 128, 256]);
    lens
}

fn check_dot_parity(spec: &ParitySpec, rng: &mut DeterministicRng) -> Result<usize, String> {
    let mut cases = 0usize;
    for len in test_lengths() {
        let a = rng.vec_f32(len);
        let b = rng.vec_f32(len);
        let r = reference::dot(&a, &b).map_err(|e| format!("dot ref len={len}: {e}"))?;
        let c = candidate::dot(&a, &b).map_err(|e| format!("dot cand len={len}: {e}"))?;
        if !spec.check_f32(r, c) {
            return Err(format!("dot mismatch at len={len}: ref={r:?}, cand={c:?}"));
        }
        cases += 1;
    }

    // Edge cases: NaN, +Inf, -Inf, -0.0, subnormals.
    let sub = f32::MIN_POSITIVE / 16.0;
    let edge_pairs: &[(&[f32], &[f32])] = &[
        (&[f32::NAN, 1.0], &[1.0, 2.0]),
        (&[f32::INFINITY, 1.0], &[2.0, 3.0]),
        (&[f32::NEG_INFINITY, 1.0], &[2.0, 3.0]),
        (&[-0.0, 0.0, -0.0], &[1.0, -0.0, 2.0]),
        (&[sub, -sub, sub, sub], &[1.0, 1.0, -1.0, 1.0]),
    ];
    for (idx, &(a, b)) in edge_pairs.iter().enumerate() {
        let r = reference::dot(a, b).map_err(|e| format!("dot edge {idx} ref: {e}"))?;
        let c = candidate::dot(a, b).map_err(|e| format!("dot edge {idx} cand: {e}"))?;
        if !spec.check_f32(r, c) {
            return Err(format!("dot edge {idx} mismatch: ref={r:?}, cand={c:?}"));
        }
        cases += 1;
    }

    // Length mismatch error parity.
    let r_err = reference::dot(&[1.0, 2.0], &[1.0]);
    let c_err = candidate::dot(&[1.0, 2.0], &[1.0]);
    if r_err != c_err || r_err.is_ok() {
        return Err(format!(
            "dot length mismatch error diverged: ref={r_err:?}, cand={c_err:?}"
        ));
    }
    cases += 1;
    Ok(cases)
}

fn check_argmax_parity(rng: &mut DeterministicRng) -> Result<usize, String> {
    let mut cases = 0usize;
    for len in test_lengths() {
        let x = rng.vec_f32(len);
        let r = reference::argmax(&x);
        let c = candidate::argmax(&x);
        if r != c {
            return Err(format!(
                "argmax mismatch at len={len}: ref={r:?}, cand={c:?}"
            ));
        }
        cases += 1;
    }

    // Edge cases: ties, -0.0 vs +0.0, ±Inf, subnormals, NaN in short & unrolled paths.
    let sub = f32::MIN_POSITIVE / 16.0;
    let mut long_tie = vec![1.0_f32; 65];
    long_tie[33] = 5.0;
    long_tie[60] = 5.0;

    let mut long_nan = vec![1.0_f32; 40];
    long_nan[34] = f32::NAN;
    long_nan[35] = f32::NAN;

    let edge_vecs: Vec<Vec<f32>> = vec![
        vec![],
        vec![-0.0, 0.0, -0.0],
        vec![f32::NEG_INFINITY, f32::NEG_INFINITY],
        vec![f32::NEG_INFINITY, f32::INFINITY, f32::INFINITY],
        vec![sub, sub * 2.0, sub * 2.0, -sub],
        vec![1.0, 5.0, 5.0, 2.0],
        vec![f32::NAN, 1.0],
        vec![1.0, 2.0, f32::NAN, 4.0],
        long_tie,
        long_nan,
    ];
    for (idx, v) in edge_vecs.iter().enumerate() {
        let r = reference::argmax(v);
        let c = candidate::argmax(v);
        if r != c {
            return Err(format!("argmax edge {idx} mismatch: ref={r:?}, cand={c:?}"));
        }
        cases += 1;
    }
    Ok(cases)
}

fn check_cosine_parity(spec: &ParitySpec, rng: &mut DeterministicRng) -> Result<usize, String> {
    let mut cases = 0usize;
    for len in test_lengths() {
        let a = rng.vec_f32(len);
        let b = rng.vec_f32(len);
        let r = reference::cosine(&a, &b).map_err(|e| format!("cosine ref len={len}: {e}"))?;
        let c = candidate::cosine(&a, &b).map_err(|e| format!("cosine cand len={len}: {e}"))?;
        if !spec.check_f32(r, c) {
            return Err(format!(
                "cosine mismatch at len={len}: ref={r:?}, cand={c:?}"
            ));
        }
        cases += 1;
    }

    // Zero-norm, subnormal, -0.0, NaN, and length mismatch cases.
    let sub = f32::MIN_POSITIVE / 16.0;
    let zeros_64 = vec![0.0_f32; 64];
    let ones_64 = vec![1.0_f32; 64];
    let edge_pairs: &[(&[f32], &[f32])] = &[
        (&[0.0, 0.0, 0.0], &[1.0, 2.0, 3.0]),
        (&[-0.0, -0.0], &[-0.0, -0.0]),
        (&zeros_64, &ones_64),
        (&[sub, sub, sub, sub], &[sub, sub, sub, sub]),
        (&[1.0e20, 1.0e20], &[1.0e20, 1.0e20]),
        (&[f32::NAN, 1.0], &[1.0, 1.0]),
        (&[f32::NAN, 1.0], &[0.0, 0.0]),
        (&[f32::INFINITY, 1.0], &[0.0, 0.0]),
    ];
    for (idx, &(a, b)) in edge_pairs.iter().enumerate() {
        let r = reference::cosine(a, b).map_err(|e| format!("cosine edge {idx} ref: {e}"))?;
        let c = candidate::cosine(a, b).map_err(|e| format!("cosine edge {idx} cand: {e}"))?;
        if !spec.check_f32(r, c) {
            return Err(format!("cosine edge {idx} mismatch: ref={r:?}, cand={c:?}"));
        }
        cases += 1;
    }

    let r_err = reference::cosine(&[1.0], &[1.0, 2.0]);
    let c_err = candidate::cosine(&[1.0], &[1.0, 2.0]);
    if r_err != c_err || r_err.is_ok() {
        return Err(format!(
            "cosine length mismatch error diverged: ref={r_err:?}, cand={c_err:?}"
        ));
    }
    cases += 1;
    Ok(cases)
}

fn check_axpy_parity(spec: &ParitySpec, rng: &mut DeterministicRng) -> Result<usize, String> {
    let mut cases = 0usize;
    for len in test_lengths() {
        let alpha = rng.next_f32();
        let x = rng.vec_f32(len);
        let y_init = rng.vec_f32(len);
        let mut y_ref = y_init.clone();
        let mut y_cand = y_init;
        reference::axpy(alpha, &x, &mut y_ref).map_err(|e| format!("axpy ref len={len}: {e}"))?;
        candidate::axpy(alpha, &x, &mut y_cand).map_err(|e| format!("axpy cand len={len}: {e}"))?;
        spec.check_slice(&y_ref, &y_cand)
            .map_err(|e| format!("axpy mismatch at len={len}: {e}"))?;
        cases += 1;
    }

    // Special-float parity: -0.0, NaN, ±Inf in alpha/x/y.
    let axpy_edges: &[(f32, &[f32], &[f32])] = &[
        (-0.0, &[1.0, -0.0], &[-0.0, 2.0]),
        (f32::NAN, &[1.0, 2.0], &[3.0, 4.0]),
        (1.0, &[f32::INFINITY, f32::NEG_INFINITY], &[1.0, -1.0]),
    ];
    for (idx, &(alpha, x, y_init)) in axpy_edges.iter().enumerate() {
        let mut y_ref = y_init.to_vec();
        let mut y_cand = y_init.to_vec();
        reference::axpy(alpha, x, &mut y_ref).map_err(|e| format!("axpy edge {idx} ref: {e}"))?;
        candidate::axpy(alpha, x, &mut y_cand).map_err(|e| format!("axpy edge {idx} cand: {e}"))?;
        spec.check_slice(&y_ref, &y_cand)
            .map_err(|e| format!("axpy edge {idx} mismatch: {e}"))?;
        cases += 1;
    }

    // Error immutability check: mismatched length must leave `y` bit-exact untouched.
    let sentinel = vec![1.25_f32, -0.0, f32::NAN, f32::INFINITY, -42.5];
    let mut y_ref = sentinel.clone();
    let mut y_cand = sentinel.clone();
    let r_err = reference::axpy(2.0, &[1.0, 2.0], &mut y_ref);
    let c_err = candidate::axpy(2.0, &[1.0, 2.0], &mut y_cand);
    if r_err != c_err || r_err.is_ok() {
        return Err(format!(
            "axpy error diverged: ref={r_err:?}, cand={c_err:?}"
        ));
    }
    if !slices_bit_exact(&sentinel, &y_ref) || !slices_bit_exact(&sentinel, &y_cand) {
        return Err("axpy mutated output slice on error".to_owned());
    }
    cases += 1;
    Ok(cases)
}

fn check_softmax_parity(spec: &ParitySpec, rng: &mut DeterministicRng) -> Result<usize, String> {
    let mut cases = 0usize;
    for len in test_lengths() {
        check_softmax_case(spec, &rng.vec_f32(len), &format!("len={len}"))?;
        cases += 1;
    }
    check_softmax_case(spec, &[f32::MAX, -f32::MAX], "extreme finite range")?;
    cases += 1;

    let mut long_inf = vec![0.5_f32; 45];
    long_inf[37] = f32::INFINITY;
    let mut long_nan = vec![-0.25_f32; 45];
    long_nan[42] = f32::NAN;
    let bad_inputs: Vec<Vec<f32>> = vec![
        vec![],
        vec![1.0, f32::NAN, -0.0],
        vec![1.0, f32::INFINITY, 2.0],
        vec![1.0, f32::NEG_INFINITY, 2.0],
        long_inf,
        long_nan,
    ];
    for (idx, init) in bad_inputs.iter().enumerate() {
        check_softmax_error_case(init, idx)?;
        cases += 1;
    }
    Ok(cases)
}

fn check_softmax_case(spec: &ParitySpec, init: &[f32], label: &str) -> Result<(), String> {
    let mut s_ref = init.to_vec();
    let mut s_cand = init.to_vec();
    let r_res = reference::softmax(&mut s_ref);
    let c_res = candidate::softmax(&mut s_cand);
    if r_res != c_res {
        return Err(format!(
            "softmax status mismatch at {label}: ref={r_res:?}, cand={c_res:?}"
        ));
    }
    if r_res.is_ok() {
        return spec
            .check_slice(&s_ref, &s_cand)
            .map_err(|e| format!("softmax mismatch at {label}: {e}"));
    }
    if !slices_bit_exact(init, &s_ref) || !slices_bit_exact(init, &s_cand) {
        return Err(format!("softmax mutated slice on error at {label}"));
    }
    Ok(())
}

fn check_softmax_error_case(init: &[f32], idx: usize) -> Result<(), String> {
    let mut s_ref = init.to_vec();
    let mut s_cand = init.to_vec();
    let r_res = reference::softmax(&mut s_ref);
    let c_res = candidate::softmax(&mut s_cand);
    if r_res != c_res || r_res.is_ok() {
        return Err(format!(
            "softmax bad case {idx} diverged: ref={r_res:?}, cand={c_res:?}"
        ));
    }
    if !slices_bit_exact(init, &s_ref) || !slices_bit_exact(init, &s_cand) {
        return Err(format!("softmax mutated slice on bad case {idx}"));
    }
    Ok(())
}

fn check_rmsnorm_parity(spec: &ParitySpec, rng: &mut DeterministicRng) -> Result<usize, String> {
    let mut cases = 0usize;
    let eps = 1.0e-5_f32;
    for len in test_lengths() {
        let x = rng.vec_f32(len);
        let w = rng.vec_f32(len);
        let mut o_ref = vec![-99.0_f32; len];
        let mut o_cand = vec![-99.0_f32; len];
        reference::rmsnorm(&x, &w, eps, &mut o_ref)
            .map_err(|e| format!("rmsnorm ref len={len}: {e}"))?;
        candidate::rmsnorm(&x, &w, eps, &mut o_cand)
            .map_err(|e| format!("rmsnorm cand len={len}: {e}"))?;
        spec.check_slice(&o_ref, &o_cand)
            .map_err(|e| format!("rmsnorm mismatch at len={len}: {e}"))?;
        cases += 1;
    }

    // Special-float parity: subnormal x/eps and NaN/Inf inputs.
    let sub = f32::MIN_POSITIVE / 16.0;
    let rms_edges: &[(&[f32], &[f32], f32)] = &[
        (&[sub, -sub, sub, sub], &[1.0, 1.0, 1.0, 1.0], sub),
        (&[f32::NAN, 1.0], &[1.0, 1.0], eps),
        (&[f32::INFINITY, 1.0], &[1.0, 1.0], eps),
    ];
    for (idx, &(x, w, e_val)) in rms_edges.iter().enumerate() {
        let mut o_ref = vec![0.0_f32; x.len()];
        let mut o_cand = vec![0.0_f32; x.len()];
        reference::rmsnorm(x, w, e_val, &mut o_ref)
            .map_err(|e| format!("rmsnorm edge {idx} ref: {e}"))?;
        candidate::rmsnorm(x, w, e_val, &mut o_cand)
            .map_err(|e| format!("rmsnorm edge {idx} cand: {e}"))?;
        spec.check_slice(&o_ref, &o_cand)
            .map_err(|e| format!("rmsnorm edge {idx} mismatch: {e}"))?;
        cases += 1;
    }

    cases += check_rmsnorm_error_immutability(eps)?;
    Ok(cases)
}

fn check_rmsnorm_error_immutability(eps: f32) -> Result<usize, String> {
    let sentinel = vec![7.0_f32, -0.0, f32::NAN, 3.5];
    let x = vec![1.0_f32; 4];
    let w = vec![1.0_f32; 4];
    let mut cases = 0usize;
    for bad_eps in [
        0.0_f32,
        -0.0_f32,
        -1.0e-5,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
    ] {
        check_rmsnorm_err_pair(&x, &w, bad_eps, &sentinel, &format!("bad eps {bad_eps:?}"))?;
        cases += 1;
    }
    check_rmsnorm_err_pair(
        &[1.0, 2.0],
        &[1.0, 2.0],
        eps,
        &sentinel,
        "out length mismatch",
    )?;
    check_rmsnorm_err_pair(
        &[1.0, 2.0, 3.0, 4.0],
        &[1.0, 2.0],
        eps,
        &sentinel,
        "weight length mismatch",
    )?;
    cases += 2;
    Ok(cases)
}

fn check_rmsnorm_err_pair(
    x: &[f32],
    w: &[f32],
    eps: f32,
    sentinel: &[f32],
    label: &str,
) -> Result<(), String> {
    let mut o_ref = sentinel.to_vec();
    let mut o_cand = sentinel.to_vec();
    let r_res = reference::rmsnorm(x, w, eps, &mut o_ref);
    let c_res = candidate::rmsnorm(x, w, eps, &mut o_cand);
    if r_res != c_res || r_res.is_ok() {
        return Err(format!(
            "rmsnorm {label} diverged: ref={r_res:?}, cand={c_res:?}"
        ));
    }
    if !slices_bit_exact(sentinel, &o_ref) || !slices_bit_exact(sentinel, &o_cand) {
        return Err(format!("rmsnorm mutated output on {label}"));
    }
    Ok(())
}

fn check_q4k_dot_parity(spec: &ParitySpec, rng: &mut DeterministicRng) -> Result<usize, String> {
    let mut cases = 0usize;
    for num_blocks in [0usize, 1, 2, 4, 8] {
        let x = rng.vec_f32(num_blocks * Q4K_BLOCK_SIZE);
        let scales = rng.vec_f32(num_blocks);
        let q4 = rng.vec_u8(num_blocks * Q4K_BYTES_PER_BLOCK);
        let r = reference::q4k_dot(&q4, &scales, &x)
            .map_err(|e| format!("q4k_dot ref blocks={num_blocks}: {e}"))?;
        let c = candidate::q4k_dot(&q4, &scales, &x)
            .map_err(|e| format!("q4k_dot cand blocks={num_blocks}: {e}"))?;
        if !spec.check_f32(r, c) {
            return Err(format!(
                "q4k_dot mismatch at blocks={num_blocks}: ref={r:?}, cand={c:?}"
            ));
        }
        cases += 1;
    }

    // Nibble extremes (0x00 -> -8, 0xFF -> +7) and non-finite scales/x.
    let q4_edges: &[([u8; Q4K_BYTES_PER_BLOCK], f32, f32)] = &[
        ([0x00; Q4K_BYTES_PER_BLOCK], 1.0, 1.0),
        ([0xFF; Q4K_BYTES_PER_BLOCK], 1.0, 1.0),
        ([0x88; Q4K_BYTES_PER_BLOCK], f32::NAN, 1.0),
        ([0xFF; Q4K_BYTES_PER_BLOCK], f32::INFINITY, 1.0),
        ([0xFF; Q4K_BYTES_PER_BLOCK], 1.0, f32::NAN),
    ];
    for (idx, &(q4, scale, x_val)) in q4_edges.iter().enumerate() {
        let x = [x_val; Q4K_BLOCK_SIZE];
        let r = reference::q4k_dot(&q4, &[scale], &x)
            .map_err(|e| format!("q4k_dot edge {idx} ref: {e}"))?;
        let c = candidate::q4k_dot(&q4, &[scale], &x)
            .map_err(|e| format!("q4k_dot edge {idx} cand: {e}"))?;
        if !spec.check_f32(r, c) {
            return Err(format!(
                "q4k_dot edge {idx} mismatch: ref={r:?}, cand={c:?}"
            ));
        }
        cases += 1;
    }

    cases += check_q4k_dot_errors()?;
    Ok(cases)
}

fn check_q4k_dot_errors() -> Result<usize, String> {
    let mut cases = 0usize;
    for bad_len in [1usize, 15, 31, 33, 63] {
        let x = vec![1.0_f32; bad_len];
        check_q4k_err_pair(&[], &[], &x, &format!("bad_len={bad_len}"))?;
        cases += 1;
    }
    let x32 = vec![1.0_f32; Q4K_BLOCK_SIZE];
    check_q4k_err_pair(&[0u8; Q4K_BYTES_PER_BLOCK], &[], &x32, "bad scales len")?;
    check_q4k_err_pair(&[0u8; 8], &[1.0], &x32, "bad nibbles len")?;
    cases += 2;
    Ok(cases)
}

fn check_q4k_err_pair(q4: &[u8], scales: &[f32], x: &[f32], label: &str) -> Result<(), String> {
    let r = reference::q4k_dot(q4, scales, x);
    let c = candidate::q4k_dot(q4, scales, x);
    if r != c || r.is_ok() {
        return Err(format!("q4k_dot {label} diverged: ref={r:?}, cand={c:?}"));
    }
    Ok(())
}

/// Runs whole-slice parity and error-immutability verification across all
/// seven prioritized `aprender` hot kernels.
///
/// # Errors
///
/// Returns an error string describing the first parity or contract violation.
pub fn verify_all_kernels() -> Result<ParityReport, String> {
    let spec = ParitySpec::strict();
    let mut rng = DeterministicRng::new(0x5EED_0774);

    let results = vec![
        KernelParityResult {
            kernel: "dot",
            cases_checked: check_dot_parity(&spec, &mut rng)?,
        },
        KernelParityResult {
            kernel: "argmax",
            cases_checked: check_argmax_parity(&mut rng)?,
        },
        KernelParityResult {
            kernel: "cosine",
            cases_checked: check_cosine_parity(&spec, &mut rng)?,
        },
        KernelParityResult {
            kernel: "axpy",
            cases_checked: check_axpy_parity(&spec, &mut rng)?,
        },
        KernelParityResult {
            kernel: "softmax",
            cases_checked: check_softmax_parity(&spec, &mut rng)?,
        },
        KernelParityResult {
            kernel: "rmsnorm",
            cases_checked: check_rmsnorm_parity(&spec, &mut rng)?,
        },
        KernelParityResult {
            kernel: "q4k_dot",
            cases_checked: check_q4k_dot_parity(&spec, &mut rng)?,
        },
    ];
    Ok(ParityReport { results })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verify_all_kernels_passes() {
        let report = verify_all_kernels().expect("all 7 hot kernels must pass parity");
        assert_eq!(report.results.len(), 7);
        assert!(report.total_cases() >= 250);
    }

    #[test]
    fn fma_safe_matches_mul_add_semantics() {
        let out = candidate::fma_safe(3.0, 4.0, 5.0);
        assert!((out - 17.0).abs() < 1e-6);
    }

    #[test]
    fn dot_known_value_and_boundary_31_32() {
        let a31 = vec![1.0_f32; 31];
        let b31 = vec![2.0_f32; 31];
        assert_eq!(reference::dot(&a31, &b31), Ok(62.0));
        assert_eq!(candidate::dot(&a31, &b31), Ok(62.0));

        let a32 = vec![1.0_f32; 32];
        let b32 = vec![2.0_f32; 32];
        assert_eq!(reference::dot(&a32, &b32), Ok(64.0));
        assert_eq!(candidate::dot(&a32, &b32), Ok(64.0));
    }

    #[test]
    fn argmax_tie_breaking_and_nan_index() {
        assert_eq!(reference::argmax(&[]), Ok(None));
        assert_eq!(candidate::argmax(&[]), Ok(None));

        let ties = [-0.0_f32, 0.0, -0.0];
        assert_eq!(reference::argmax(&ties), Ok(Some(0)));
        assert_eq!(candidate::argmax(&ties), Ok(Some(0)));

        let mut nan_late = vec![0.0_f32; 36];
        nan_late[33] = f32::NAN;
        nan_late[34] = f32::NAN;
        assert_eq!(
            reference::argmax(&nan_late),
            Err(KernelError::NonFiniteInput { index: 33 })
        );
        assert_eq!(
            candidate::argmax(&nan_late),
            Err(KernelError::NonFiniteInput { index: 33 })
        );
    }

    #[test]
    fn cosine_identical_and_zero_norm() {
        let a = [3.0_f32, 4.0];
        let b = [6.0_f32, 8.0];
        let r = reference::cosine(&a, &b).expect("cosine ok");
        let c = candidate::cosine(&a, &b).expect("cosine ok");
        assert!((r - 1.0).abs() < 1e-6);
        assert!((c - 1.0).abs() < 1e-6);

        assert_eq!(reference::cosine(&[0.0, 0.0], &b), Ok(0.0));
        assert_eq!(candidate::cosine(&[0.0, 0.0], &b), Ok(0.0));

        // Large finite and subnormal inputs avoid f32 square overflow/underflow.
        let large = [1.0e20_f32, 1.0e20];
        assert!((candidate::cosine(&large, &large).expect("large ok") - 1.0).abs() < 1e-6);
        let sub = [f32::MIN_POSITIVE / 16.0; 4];
        assert!((candidate::cosine(&sub, &sub).expect("sub ok") - 1.0).abs() < 1e-6);

        // NaN and Inf propagate even when partner vector has zero norm.
        assert!(reference::cosine(&[f32::NAN, 1.0], &[0.0, 0.0])
            .expect("ok")
            .is_nan());
        assert!(candidate::cosine(&[f32::NAN, 1.0], &[0.0, 0.0])
            .expect("ok")
            .is_nan());
        assert!(reference::cosine(&[f32::INFINITY, 1.0], &[0.0, 0.0])
            .expect("ok")
            .is_nan());
        assert!(candidate::cosine(&[f32::INFINITY, 1.0], &[0.0, 0.0])
            .expect("ok")
            .is_nan());
    }

    #[test]
    fn axpy_error_leaves_destination_bit_exact() {
        let orig = [1.0_f32, -0.0, f32::NAN, 4.0];
        let mut y = orig;
        let err = candidate::axpy(2.0, &[1.0, 2.0], &mut y);
        assert_eq!(
            err,
            Err(KernelError::LengthMismatch {
                expected: 2,
                actual: 4
            })
        );
        assert!(slices_bit_exact(&orig, &y));
    }

    #[test]
    fn softmax_sums_to_one_and_preserves_on_error() {
        let mut x = [1.0_f32, 2.0, 3.0, 4.0];
        candidate::softmax(&mut x).expect("softmax ok");
        let sum: f32 = x.iter().sum();
        assert!((sum - 1.0).abs() < 1e-6);

        let orig = [1.0_f32, f32::INFINITY, -0.0];
        let mut bad = orig;
        assert_eq!(
            candidate::softmax(&mut bad),
            Err(KernelError::NonFiniteInput { index: 1 })
        );
        assert!(slices_bit_exact(&orig, &bad));
    }

    #[test]
    fn rmsnorm_validates_eps_and_lengths_before_mutation() {
        let x = [3.0_f32, 4.0];
        let w = [1.0_f32, 1.0];
        let mut out = [0.0_f32; 2];
        candidate::rmsnorm(&x, &w, 1e-6, &mut out).expect("rmsnorm ok");
        let expected_inv = 1.0_f32 / (12.5_f32 + 1e-6).sqrt();
        assert!((out[0] - 3.0 * expected_inv).abs() < 1e-5);
        assert!((out[1] - 4.0 * expected_inv).abs() < 1e-5);

        let orig = [9.0_f32, -0.0];
        let mut untouched = orig;
        assert_eq!(
            candidate::rmsnorm(&x, &w, 0.0, &mut untouched),
            Err(KernelError::InvalidParameter { name: "eps" })
        );
        assert!(slices_bit_exact(&orig, &untouched));

        // Large finite magnitudes avoid intermediate f32 square overflow.
        let large_x = [1.0e20_f32, 1.0e20];
        let mut large_out = [0.0_f32; 2];
        candidate::rmsnorm(&large_x, &w, 1e-5, &mut large_out).expect("large rmsnorm ok");
        assert!((large_out[0] - 1.0).abs() < 1e-5);
        assert!((large_out[1] - 1.0).abs() < 1e-5);
    }

    #[test]
    fn q4k_dot_exact_block_math() {
        // Low nibble 9 -> 9 - 8 = +1, high nibble 7 -> 7 - 8 = -1.
        let byte = (7_u8 << 4) | 9_u8;
        let q4 = [byte; Q4K_BYTES_PER_BLOCK];
        let scales = [0.5_f32];
        // Even indices get +1, odd indices get -1; with x = [2.0, 1.0, ...], each pair gives +1.0.
        let mut x = [0.0_f32; Q4K_BLOCK_SIZE];
        for (i, slot) in x.iter_mut().enumerate() {
            *slot = if i % 2 == 0 { 2.0 } else { 1.0 };
        }
        let expected = 0.5 * 16.0;
        assert_eq!(reference::q4k_dot(&q4, &scales, &x), Ok(expected));
        assert_eq!(candidate::q4k_dot(&q4, &scales, &x), Ok(expected));
    }

    #[test]
    fn parity_spec_handles_special_floats() {
        let spec = ParitySpec::strict();
        assert!(spec.check_f32(f32::NAN, f32::NAN));
        assert!(!spec.check_f32(f32::NAN, 0.0));
        assert!(spec.check_f32(f32::INFINITY, f32::INFINITY));
        assert!(!spec.check_f32(f32::INFINITY, f32::NEG_INFINITY));
        assert!(spec.check_f32(-0.0, 0.0));

        // Cross-zero ULP parity under a pure-ULP spec.
        let ulp_only = ParitySpec {
            max_abs_err: 0.0,
            max_rel_err: 0.0,
            max_ulps: 2,
        };
        assert!(ulp_only.check_f32(-0.0, f32::from_bits(1)));
        assert!(ulp_only.check_f32(f32::from_bits(1), -f32::from_bits(1)));
        assert!(!ulp_only.check_f32(f32::from_bits(2), -f32::from_bits(2)));

        // Large opposite-sign finite inputs must not false-positive via f32 overflow.
        let rel_spec = ParitySpec {
            max_abs_err: 0.0,
            max_rel_err: 1.9,
            max_ulps: 0,
        };
        assert!(!rel_spec.check_f32(2.0e38, -2.0e38));
    }
}
