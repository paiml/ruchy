//! Definition-level algebraic rewrite search and equivalence harness (`#745`).
//!
//! Provides five classic numeric kernel pairs (baseline vs. algebraic rewrite),
//! cross-zero ordered `i64` ULP and relative/absolute tolerance equivalence
//! checking (`EquivalenceSpec`, `verify_all_definitions`), and deterministic
//! shortest-within-noise candidate selection (`select_winner`).

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use std::collections::BTreeSet;
use std::fmt;

/// Error returned by slice-writing numeric kernels on invalid input geometry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KernelError {
    /// Output buffer length did not match input slice length.
    LengthMismatch {
        /// Expected length (from input slice).
        expected: usize,
        /// Actual length (of output slice).
        actual: usize,
    },
}

impl fmt::Display for KernelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LengthMismatch { expected, actual } => {
                write!(
                    f,
                    "output length mismatch: expected {expected}, got {actual}"
                )
            }
        }
    }
}

impl std::error::Error for KernelError {}

/// Tolerance contract governing numeric equivalence between two definitions.
///
/// Special IEEE-754 values (`NaN`, `+Inf`, `-Inf`) are always checked strictly:
/// `NaN` matches only `NaN`, `+Inf` matches only `+Inf`, and `-Inf` matches
/// only `-Inf`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EquivalenceSpec {
    /// Maximum allowed cross-zero ULP distance between two finite `f64` values.
    pub max_ulp: u64,
    /// Maximum allowed relative error `|a - b| <= rel_tol * max(|a|, |b|)`.
    pub rel_tol: f64,
    /// Maximum allowed absolute error `|a - b| <= abs_tol` near zero.
    pub abs_tol: f64,
}

impl EquivalenceSpec {
    /// Creates a validated equivalence specification.
    pub fn new(max_ulp: u64, rel_tol: f64, abs_tol: f64) -> Result<Self, VerificationError> {
        if !rel_tol.is_finite() || rel_tol < 0.0 {
            return Err(VerificationError::InvalidSpec(format!(
                "rel_tol must be finite and >= 0.0, got {rel_tol}"
            )));
        }
        if !abs_tol.is_finite() || abs_tol < 0.0 {
            return Err(VerificationError::InvalidSpec(format!(
                "abs_tol must be finite and >= 0.0, got {abs_tol}"
            )));
        }
        Ok(Self {
            max_ulp,
            rel_tol,
            abs_tol,
        })
    }
}

/// Error returned when verifying kernel definitions or equivalence contracts.
#[derive(Debug, Clone, PartialEq)]
pub enum VerificationError {
    /// Equivalence specification contained invalid tolerance parameters.
    InvalidSpec(String),
    /// A kernel pair violated its equivalence contract on a specific case.
    Mismatch {
        /// Kernel name.
        kernel: &'static str,
        /// Test case label.
        case_name: &'static str,
        /// Baseline output value.
        baseline: f64,
        /// Candidate output value.
        candidate: f64,
        /// Observed ULP distance when both values are finite.
        ulp: Option<u64>,
        /// Detailed diagnostic reason.
        detail: String,
    },
    /// A kernel returned an unexpected error.
    KernelFailure {
        /// Kernel name.
        kernel: &'static str,
        /// Test case label.
        case_name: &'static str,
        /// Underlying error description.
        detail: String,
    },
}

impl fmt::Display for VerificationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSpec(msg) => write!(f, "invalid equivalence spec: {msg}"),
            Self::Mismatch {
                kernel,
                case_name,
                baseline,
                candidate,
                ulp,
                detail,
            } => write!(
                f,
                "equivalence mismatch in {kernel} ({case_name}): baseline={baseline:?}, candidate={candidate:?}, ulp={ulp:?}: {detail}"
            ),
            Self::KernelFailure {
                kernel,
                case_name,
                detail,
            } => write!(f, "kernel failure in {kernel} ({case_name}): {detail}"),
        }
    }
}

impl std::error::Error for VerificationError {}

/// Per-kernel verification summary.
#[derive(Debug, Clone, PartialEq)]
pub struct KernelReport {
    /// Kernel identifier.
    pub kernel: &'static str,
    /// Baseline definition name.
    pub baseline_name: &'static str,
    /// Algebraic alternative definition name.
    pub alternative_name: &'static str,
    /// Number of test cases verified for this kernel.
    pub cases_checked: usize,
    /// Maximum finite ULP distance observed across checked cases.
    pub max_observed_ulp: u64,
}

/// Aggregate verification report across all five kernel pairs.
#[derive(Debug, Clone, PartialEq)]
pub struct VerificationReport {
    /// Per-kernel verification reports.
    pub kernels: Vec<KernelReport>,
    /// Total test cases checked across all kernels.
    pub total_cases: usize,
}

/// Measured performance and brevity metrics for a rewrite candidate.
#[derive(Debug, Clone, PartialEq)]
pub struct CandidateMetrics {
    /// Unique non-empty candidate name.
    pub name: String,
    /// Median latency in nanoseconds (must be finite and `> 0.0`).
    pub median_ns: f64,
    /// Structural size in AST/IR nodes (smaller is preferred within noise).
    pub code_nodes: usize,
    /// Whether this candidate passed domain-contract equivalence verification.
    pub equivalent: bool,
}

/// Error returned by [`select_winner`] on invalid candidate sets or parameters.
#[derive(Debug, Clone, PartialEq)]
pub enum SearchError {
    /// Candidate slice was empty.
    EmptyCandidates,
    /// A candidate had an empty name.
    EmptyCandidateName,
    /// Two or more candidates shared the same name.
    DuplicateCandidateName(String),
    /// A candidate had a non-finite or non-positive `median_ns`.
    InvalidMedianNs {
        /// Candidate name.
        name: String,
        /// Invalid `median_ns` value.
        median_ns: f64,
    },
    /// The `noise_margin` parameter was non-finite or negative.
    InvalidNoiseMargin(f64),
    /// No candidate in the slice had `equivalent == true`.
    NoEquivalentCandidates,
}

impl fmt::Display for SearchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyCandidates => write!(f, "candidate list must not be empty"),
            Self::EmptyCandidateName => write!(f, "candidate name must not be empty"),
            Self::DuplicateCandidateName(name) => {
                write!(f, "duplicate candidate name: {name}")
            }
            Self::InvalidMedianNs { name, median_ns } => {
                write!(
                    f,
                    "candidate '{name}' has invalid median_ns ({median_ns}): must be finite and > 0.0"
                )
            }
            Self::InvalidNoiseMargin(margin) => {
                write!(
                    f,
                    "invalid noise_margin ({margin}): must be finite and >= 0.0"
                )
            }
            Self::NoEquivalentCandidates => {
                write!(f, "no equivalent candidates available for selection")
            }
        }
    }
}

impl std::error::Error for SearchError {}

/// Maps a finite `f64` onto a monotone signed `i64` order where `-0.0` and `+0.0`
/// both map to `0`, negative subnormals map to `-1, -2, ...`, and positive
/// subnormals map to `+1, +2, ...`.
pub fn ordered_f64_key(x: f64) -> Option<i64> {
    if !x.is_finite() {
        return None;
    }
    let bits = x.to_bits() as i64;
    if bits < 0 {
        Some(i64::MIN.wrapping_sub(bits))
    } else {
        Some(bits)
    }
}

/// Computes the exact cross-zero ULP distance between two finite `f64` values.
///
/// Returns `None` if either value is `NaN` or `+/-Inf`. Treats `-0.0` and `+0.0`
/// as distance `0`.
pub fn ulp_distance(a: f64, b: f64) -> Option<u64> {
    let ka = ordered_f64_key(a)?;
    let kb = ordered_f64_key(b)?;
    Some(ka.abs_diff(kb))
}

fn validate_spec(spec: &EquivalenceSpec) -> Result<(), VerificationError> {
    if !spec.rel_tol.is_finite() || spec.rel_tol < 0.0 {
        return Err(VerificationError::InvalidSpec(format!(
            "rel_tol must be finite and >= 0.0, got {}",
            spec.rel_tol
        )));
    }
    if !spec.abs_tol.is_finite() || spec.abs_tol < 0.0 {
        return Err(VerificationError::InvalidSpec(format!(
            "abs_tol must be finite and >= 0.0, got {}",
            spec.abs_tol
        )));
    }
    Ok(())
}

fn check_special_equivalence(
    kernel: &'static str,
    case_name: &'static str,
    baseline: f64,
    candidate: f64,
) -> Result<bool, VerificationError> {
    if baseline.is_nan() || candidate.is_nan() {
        if baseline.is_nan() && candidate.is_nan() {
            return Ok(true);
        }
        return Err(VerificationError::Mismatch {
            kernel,
            case_name,
            baseline,
            candidate,
            ulp: None,
            detail: "NaN disagreement between baseline and candidate".into(),
        });
    }
    if baseline.is_infinite() || candidate.is_infinite() {
        let same_signed_inf = baseline.is_infinite()
            && candidate.is_infinite()
            && baseline.is_sign_positive() == candidate.is_sign_positive();
        if same_signed_inf {
            return Ok(true);
        }
        return Err(VerificationError::Mismatch {
            kernel,
            case_name,
            baseline,
            candidate,
            ulp: None,
            detail: "infinity sign or finiteness disagreement".into(),
        });
    }
    Ok(false)
}

/// Checks whether two `f64` outputs satisfy `spec`, returning the observed ULP
/// distance (if finite) on success.
pub fn check_scalar_equivalence(
    kernel: &'static str,
    case_name: &'static str,
    baseline: f64,
    candidate: f64,
    spec: &EquivalenceSpec,
) -> Result<Option<u64>, VerificationError> {
    validate_spec(spec)?;
    if check_special_equivalence(kernel, case_name, baseline, candidate)? {
        return Ok(None);
    }

    let ulp = ulp_distance(baseline, candidate);
    let abs_err = (baseline - candidate).abs();
    let scale = baseline.abs().max(candidate.abs());

    let within_ulp = ulp.is_some_and(|d| d <= spec.max_ulp);
    let within_abs = abs_err <= spec.abs_tol;
    let within_rel = if scale > 0.0 {
        ((baseline / scale) - (candidate / scale)).abs() <= spec.rel_tol
    } else {
        true
    };

    if within_ulp || within_abs || within_rel {
        Ok(ulp)
    } else {
        Err(VerificationError::Mismatch {
            kernel,
            case_name,
            baseline,
            candidate,
            ulp,
            detail: format!(
                "abs_err={abs_err:e} exceeds abs_tol={:e}, rel_tol={:e} (scale={scale:e}), and max_ulp={}",
                spec.abs_tol, spec.rel_tol, spec.max_ulp
            ),
        })
    }
}

// ============================================================================
// Kernel 1: poly_eval (naive power sum vs. Horner's method)
// ============================================================================

/// Evaluates `sum_{i=0}^{n-1} coeffs[i] * x^i` using a naive power accumulation.
///
/// Returns `0.0` when `coeffs` is empty.
pub fn poly_eval_naive(coeffs: &[f64], x: f64) -> f64 {
    if coeffs.is_empty() {
        return 0.0;
    }
    let mut sum = coeffs[0];
    let mut power = 1.0_f64;
    for &c in &coeffs[1..] {
        power *= x;
        sum += c * power;
    }
    sum
}

/// Evaluates `sum_{i=0}^{n-1} coeffs[i] * x^i` using Horner's nested form.
///
/// Returns `0.0` when `coeffs` is empty.
pub fn poly_eval_horner(coeffs: &[f64], x: f64) -> f64 {
    let mut iter = coeffs.iter().rev();
    let Some(&leading) = iter.next() else {
        return 0.0;
    };
    let mut acc = leading;
    for &c in iter {
        acc = acc * x + c;
    }
    acc
}

// ============================================================================
// Kernel 2: prefix_sum (scalar accumulator vs. 4-way unrolled)
// ============================================================================

/// Computes the inclusive prefix sum of `input` into `out` using a scalar loop.
///
/// Validates `input.len() == out.len()` before mutating any element of `out`.
pub fn prefix_sum_scalar(input: &[f64], out: &mut [f64]) -> Result<(), KernelError> {
    if input.len() != out.len() {
        return Err(KernelError::LengthMismatch {
            expected: input.len(),
            actual: out.len(),
        });
    }
    let mut acc = 0.0_f64;
    for (dst, &val) in out.iter_mut().zip(input.iter()) {
        acc += val;
        *dst = acc;
    }
    Ok(())
}

/// Computes the inclusive prefix sum of `input` into `out` using a 4-way
/// unrolled loop while preserving exact left-to-right IEEE-754 addition order.
///
/// Validates `input.len() == out.len()` before mutating any element of `out`.
pub fn prefix_sum_unrolled4(input: &[f64], out: &mut [f64]) -> Result<(), KernelError> {
    if input.len() != out.len() {
        return Err(KernelError::LengthMismatch {
            expected: input.len(),
            actual: out.len(),
        });
    }
    let mut acc = 0.0_f64;
    let chunks = input.len() / 4;
    for c in 0..chunks {
        let base = c * 4;
        let s0 = acc + input[base];
        let s1 = s0 + input[base + 1];
        let s2 = s1 + input[base + 2];
        let s3 = s2 + input[base + 3];
        out[base] = s0;
        out[base + 1] = s1;
        out[base + 2] = s2;
        out[base + 3] = s3;
        acc = s3;
    }
    let tail = chunks * 4;
    for i in tail..input.len() {
        acc += input[i];
        out[i] = acc;
    }
    Ok(())
}

// ============================================================================
// Kernel 3: variance_centered (naive two-pass vs. Welford single-pass)
// ============================================================================

/// Computes the population variance using a naive two-pass centered algorithm.
///
/// Returns `0.0` for an empty slice.
pub fn variance_two_pass(values: &[f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let n = values.len() as f64;
    let mut sum = 0.0_f64;
    for &x in values {
        sum += x;
    }
    let mean = sum / n;
    let mut sq_sum = 0.0_f64;
    for &x in values {
        let d = x - mean;
        sq_sum += d * d;
    }
    sq_sum / n
}

/// Computes the population variance using Welford's numerically stable single-pass
/// recurrence, with overflow-safe mean updates for extreme opposite-sign inputs.
///
/// Returns `0.0` for an empty slice.
pub fn variance_welford(values: &[f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut mean = 0.0_f64;
    let mut m2 = 0.0_f64;
    for (idx, &x) in values.iter().enumerate() {
        if !x.is_finite() {
            return f64::NAN;
        }
        let k = (idx + 1) as f64;
        let delta = x - mean;
        if delta.is_finite() {
            mean += delta / k;
            let delta2 = x - mean;
            m2 += delta * delta2;
        } else {
            let half_delta = (x * 0.5) - (mean * 0.5);
            mean += half_delta / (k * 0.5);
            m2 += f64::INFINITY;
        }
    }
    m2 / (values.len() as f64)
}

// ============================================================================
// Kernel 4: l2_norm (raw sum-of-squares vs. overflow-safe max-scaled norm)
// ============================================================================

/// Computes the Euclidean (`L2`) norm directly via `sqrt(sum(x^2))`.
///
/// May overflow to `+Inf` on inputs with `|x| > ~1.34e154` or underflow to
/// `0.0` on tiny subnormal inputs.
pub fn l2_norm_raw(values: &[f64]) -> f64 {
    let mut sum_sq = 0.0_f64;
    for &x in values {
        sum_sq += x * x;
    }
    sum_sq.sqrt()
}

/// Computes the Euclidean (`L2`) norm using max-magnitude scaling to avoid
/// spurious overflow and underflow while preserving IEEE-754 `NaN` and `+Inf`
/// semantics.
pub fn l2_norm_scaled(values: &[f64]) -> f64 {
    let mut has_nan = false;
    let mut has_inf = false;
    let mut max_abs = 0.0_f64;

    for &x in values {
        if x.is_nan() {
            has_nan = true;
        } else if x.is_infinite() {
            has_inf = true;
        } else {
            let ax = x.abs();
            if ax > max_abs {
                max_abs = ax;
            }
        }
    }

    if has_nan {
        return f64::NAN;
    }
    if has_inf {
        return f64::INFINITY;
    }
    if max_abs == 0.0 {
        return 0.0;
    }

    let mut scaled_sum_sq = 0.0_f64;
    for &x in values {
        let r = x / max_abs;
        scaled_sum_sq += r * r;
    }
    max_abs * scaled_sum_sq.sqrt()
}

// ============================================================================
// Kernel 5: exp_approx (naive Taylor series vs. range-reduced Pade [6/6])
// ============================================================================

const EXP_OVERFLOW_LIMIT: f64 = 709.782_712_893_384;
const EXP_UNDERFLOW_LIMIT: f64 = -745.133_219_101_941_2;
const INV_LN2: f64 = std::f64::consts::LOG2_E;
const LN2_HI: f64 = 6.931_471_803_691_238e-1;
const LN2_LO: f64 = 1.908_214_929_270_587_7e-10;

/// Approximates `exp(x)` using a direct 32-term Taylor series around `0.0`.
///
/// Accurate for moderate `|x|`; suffers from catastrophic cancellation for large
/// negative `x` and slow convergence for large positive `x`.
pub fn exp_taylor_naive(x: f64) -> f64 {
    if x.is_nan() {
        return f64::NAN;
    }
    if x > EXP_OVERFLOW_LIMIT {
        return f64::INFINITY;
    }
    if x <= EXP_UNDERFLOW_LIMIT {
        return 0.0;
    }
    let mut sum = 1.0_f64;
    let mut term = 1.0_f64;
    for k in 1..=32_u32 {
        term *= x / f64::from(k);
        sum += term;
    }
    sum
}

/// Exact power-of-two `2^k` for `-1022 <= k <= 1023` via safe IEEE-754 bit
/// construction (no `unsafe`, no `libm`).
fn exact_pow2(k: i32) -> f64 {
    let biased = (k + 1023) as u64;
    f64::from_bits(biased << 52)
}

/// Scales `y` by `2^k` safely across the full normal and subnormal `f64` range.
fn scale_pow2(y: f64, k: i32) -> f64 {
    if k > 1023 {
        let half = k / 2;
        (y * exact_pow2(half)) * exact_pow2(k - half)
    } else if k < -1022 {
        let k1 = -1022;
        let k2 = k - k1;
        (y * exact_pow2(k2)) * exact_pow2(k1)
    } else {
        y * exact_pow2(k)
    }
}

/// Approximates `exp(x)` using Cody-Waite range reduction `x = k * ln(2) + r`
/// (`|r| <= ln(2)/2`) followed by a `[6/6]` diagonal Pade rational approximant
/// and safe IEEE-754 exponent scaling.
pub fn exp_pade_reduced(x: f64) -> f64 {
    if x.is_nan() {
        return f64::NAN;
    }
    if x > EXP_OVERFLOW_LIMIT {
        return f64::INFINITY;
    }
    if x <= EXP_UNDERFLOW_LIMIT {
        return 0.0;
    }
    if x == 0.0 {
        return 1.0;
    }

    let kf = (x * INV_LN2).round();
    let k = kf as i32;
    let r = (x - kf * LN2_HI) - kf * LN2_LO;

    // [6/6] diagonal Pade approximant to exp(r) = P(r) / P(-r):
    //   P(r) = (1 + c2*r^2 + c4*r^4 + c6*r^6) + r * (c1 + c3*r^2 + c5*r^4)
    //   Q(r) = (1 + c2*r^2 + c4*r^4 + c6*r^6) - r * (c1 + c3*r^2 + c5*r^4)
    const C1: f64 = 0.5;
    const C2: f64 = 5.0 / 44.0;
    const C3: f64 = 1.0 / 66.0;
    const C4: f64 = 1.0 / 792.0;
    const C5: f64 = 1.0 / 15_840.0;
    const C6: f64 = 1.0 / 665_280.0;

    let r2 = r * r;
    let even = 1.0 + r2 * (C2 + r2 * (C4 + r2 * C6));
    let odd = r * (C1 + r2 * (C3 + r2 * C5));
    let approx = (even + odd) / (even - odd);
    scale_pow2(approx, k)
}

// ============================================================================
// Shortest-Within-Noise Winner Selection
// ============================================================================

fn validate_candidates_and_find_fastest(
    candidates: &[CandidateMetrics],
) -> Result<f64, SearchError> {
    let mut seen_names = BTreeSet::new();
    let mut fastest_ns: Option<f64> = None;

    for cand in candidates {
        if cand.name.is_empty() {
            return Err(SearchError::EmptyCandidateName);
        }
        if !seen_names.insert(cand.name.as_str()) {
            return Err(SearchError::DuplicateCandidateName(cand.name.clone()));
        }
        if !cand.median_ns.is_finite() || cand.median_ns <= 0.0 {
            return Err(SearchError::InvalidMedianNs {
                name: cand.name.clone(),
                median_ns: cand.median_ns,
            });
        }
        if cand.equivalent {
            fastest_ns = Some(match fastest_ns {
                Some(cur) => cur.min(cand.median_ns),
                None => cand.median_ns,
            });
        }
    }

    fastest_ns.ok_or(SearchError::NoEquivalentCandidates)
}

/// Selects the winning rewrite candidate under the shortest-within-noise policy.
///
/// # Validation
/// - Rejects empty candidate lists.
/// - Rejects non-finite or negative `noise_margin`.
/// - Rejects empty or duplicate candidate names across the entire input slice.
/// - Rejects non-finite or `<= 0.0` `median_ns` across the entire input slice.
/// - Excludes candidates with `equivalent == false` and rejects slices where no
///   candidate is equivalent.
///
/// # Policy
/// Among all equivalent candidates with `(median_ns - fastest_ns) / fastest_ns <= noise_margin`,
/// selects the candidate with the smallest `code_nodes`, breaking ties
/// deterministically by lexicographic `name`.
pub fn select_winner(
    candidates: &[CandidateMetrics],
    noise_margin: f64,
) -> Result<&CandidateMetrics, SearchError> {
    if candidates.is_empty() {
        return Err(SearchError::EmptyCandidates);
    }
    if !noise_margin.is_finite() || noise_margin < 0.0 {
        return Err(SearchError::InvalidNoiseMargin(noise_margin));
    }

    let fastest_ns = validate_candidates_and_find_fastest(candidates)?;

    candidates
        .iter()
        .filter(|cand| {
            cand.equivalent && (cand.median_ns - fastest_ns) / fastest_ns <= noise_margin
        })
        .min_by(|a, b| (a.code_nodes, a.name.as_str()).cmp(&(b.code_nodes, b.name.as_str())))
        .ok_or(SearchError::NoEquivalentCandidates)
}

// ============================================================================
// Verification Harness Across All Five Kernel Pairs
// ============================================================================

fn verify_poly_eval() -> Result<KernelReport, VerificationError> {
    let spec = EquivalenceSpec::new(16, 1e-13, 1e-300)?;
    let cases: [(&'static str, &[f64], f64); 10] = [
        ("empty", &[], 2.5),
        ("constant", &[42.0], 2.75),
        ("linear_normal", &[1.5, -2.25], 4.0),
        ("cubic_normal", &[1.0, -3.0, 2.5, -0.75], 1.25),
        ("neg_zero_x", &[0.0, 1.0, 2.0], -0.0),
        ("subnormal_x", &[1.0, 2.0, 3.0], f64::from_bits(1)),
        (
            "subnormal_coeffs",
            &[f64::from_bits(4), f64::from_bits(8)],
            0.5,
        ),
        ("overflow_x", &[1.0, 2.0, 3.0], 1e200),
        ("nan_x", &[1.0, 2.0], f64::NAN),
        ("pos_inf_x", &[1.0, 2.0, 3.0], f64::INFINITY),
    ];

    let mut max_ulp = 0u64;
    for (name, coeffs, x) in cases {
        let base = poly_eval_naive(coeffs, x);
        let alt = poly_eval_horner(coeffs, x);
        if let Some(u) = check_scalar_equivalence("poly_eval", name, base, alt, &spec)? {
            max_ulp = max_ulp.max(u);
        }
    }

    Ok(KernelReport {
        kernel: "poly_eval",
        baseline_name: "poly_eval_naive",
        alternative_name: "poly_eval_horner",
        cases_checked: cases.len(),
        max_observed_ulp: max_ulp,
    })
}

fn verify_prefix_sum() -> Result<KernelReport, VerificationError> {
    let spec = EquivalenceSpec::new(0, 0.0, 0.0)?;
    let cases: [(&'static str, &[f64]); 10] = [
        ("empty", &[]),
        ("len1", &[3.5]),
        ("len3_tail", &[1.0, 2.0, 3.0]),
        ("len4_exact", &[1.5, -0.5, 2.25, 4.75]),
        (
            "len9_multi",
            &[1.0, 2.0, 3.0, 4.0, 5.0, -6.0, 7.5, -0.25, 0.125],
        ),
        ("neg_zero", &[-0.0, -0.0, -0.0, -0.0, -0.0]),
        (
            "subnormal",
            &[
                f64::from_bits(1),
                f64::from_bits(2),
                f64::from_bits(3),
                f64::from_bits(4),
                f64::from_bits(5),
            ],
        ),
        ("overflow", &[1e308, 1e308, 1.0, 2.0, 3.0]),
        ("with_nan", &[1.0, 2.0, f64::NAN, 4.0, 5.0]),
        (
            "with_infs",
            &[1.0, f64::INFINITY, 2.0, f64::NEG_INFINITY, 3.0],
        ),
    ];

    let mut max_ulp = 0u64;
    for (name, input) in cases {
        let mut out_base = vec![0.0_f64; input.len()];
        let mut out_alt = vec![0.0_f64; input.len()];
        prefix_sum_scalar(input, &mut out_base).map_err(|e| VerificationError::KernelFailure {
            kernel: "prefix_sum",
            case_name: name,
            detail: e.to_string(),
        })?;
        prefix_sum_unrolled4(input, &mut out_alt).map_err(|e| {
            VerificationError::KernelFailure {
                kernel: "prefix_sum",
                case_name: name,
                detail: e.to_string(),
            }
        })?;
        for (&b, &a) in out_base.iter().zip(out_alt.iter()) {
            if let Some(u) = check_scalar_equivalence("prefix_sum", name, b, a, &spec)? {
                max_ulp = max_ulp.max(u);
            }
        }
    }

    // Verify pre-mutation length check on both definitions.
    let sentinel = [99.0_f64, 88.0_f64];
    let mut bad_base = sentinel;
    let mut bad_alt = sentinel;
    if prefix_sum_scalar(&[1.0, 2.0, 3.0], &mut bad_base).is_ok() || bad_base != sentinel {
        return Err(VerificationError::KernelFailure {
            kernel: "prefix_sum",
            case_name: "length_mismatch_scalar",
            detail: "expected Err without mutating output buffer".into(),
        });
    }
    if prefix_sum_unrolled4(&[1.0, 2.0, 3.0], &mut bad_alt).is_ok() || bad_alt != sentinel {
        return Err(VerificationError::KernelFailure {
            kernel: "prefix_sum",
            case_name: "length_mismatch_unrolled4",
            detail: "expected Err without mutating output buffer".into(),
        });
    }

    Ok(KernelReport {
        kernel: "prefix_sum",
        baseline_name: "prefix_sum_scalar",
        alternative_name: "prefix_sum_unrolled4",
        cases_checked: cases.len() + 2,
        max_observed_ulp: max_ulp,
    })
}

fn verify_variance_centered() -> Result<KernelReport, VerificationError> {
    let spec = EquivalenceSpec::new(32, 1e-12, 1e-300)?;
    let cases: [(&'static str, &[f64]); 10] = [
        ("empty", &[]),
        ("singleton", &[7.25]),
        ("normal_small", &[2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0]),
        ("normal_signed", &[-10.5, -3.25, 0.0, 4.75, 11.0]),
        ("neg_zero", &[-0.0, -0.0, -0.0]),
        (
            "subnormal",
            &[f64::from_bits(1), f64::from_bits(3), f64::from_bits(5)],
        ),
        ("overflow_spread", &[1e200, -1e200]),
        ("nan_element", &[1.0, f64::NAN, 3.0]),
        ("pos_inf_element", &[1.0, f64::INFINITY, 3.0]),
        ("neg_inf_element", &[1.0, f64::NEG_INFINITY, 3.0]),
    ];

    let mut max_ulp = 0u64;
    for (name, values) in cases {
        let base = variance_two_pass(values);
        let alt = variance_welford(values);
        if let Some(u) = check_scalar_equivalence("variance_centered", name, base, alt, &spec)? {
            max_ulp = max_ulp.max(u);
        }
    }

    Ok(KernelReport {
        kernel: "variance_centered",
        baseline_name: "variance_two_pass",
        alternative_name: "variance_welford",
        cases_checked: cases.len(),
        max_observed_ulp: max_ulp,
    })
}

fn verify_l2_norm() -> Result<KernelReport, VerificationError> {
    let spec = EquivalenceSpec::new(8, 1e-14, 1e-300)?;
    let cases: [(&'static str, &[f64]); 10] = [
        ("empty", &[]),
        ("singleton", &[-5.5]),
        ("pythagorean", &[3.0, 4.0]),
        ("normal_vec", &[1.25, -2.5, 3.75, -0.5, 6.0]),
        ("neg_zero", &[-0.0, -0.0]),
        ("small_normal", &[1e-100, 2e-100, 3e-100]),
        ("large_normal", &[1e100, 2e100, 3e100]),
        ("nan_element", &[3.0, f64::NAN, 4.0]),
        ("pos_inf_element", &[3.0, f64::INFINITY, 4.0]),
        ("inf_and_nan", &[f64::INFINITY, f64::NAN]),
    ];

    let mut max_ulp = 0u64;
    for (name, values) in cases {
        let base = l2_norm_raw(values);
        let alt = l2_norm_scaled(values);
        if let Some(u) = check_scalar_equivalence("l2_norm", name, base, alt, &spec)? {
            max_ulp = max_ulp.max(u);
        }
    }

    // Domain-extension checks: max-scaled norm avoids overflow on 1e200 and
    // underflow on subnormals where raw sum-of-squares loses finiteness/precision.
    let overflow_scaled = l2_norm_scaled(&[3e200, 4e200]);
    if let Some(u) = check_scalar_equivalence(
        "l2_norm",
        "scaled_overflow_safe",
        5e200,
        overflow_scaled,
        &spec,
    )? {
        max_ulp = max_ulp.max(u);
    }
    let subnormal_x = f64::from_bits(3);
    let subnormal_y = f64::from_bits(4);
    let subnormal_expected = f64::from_bits(5);
    let subnormal_scaled = l2_norm_scaled(&[subnormal_x, subnormal_y]);
    if let Some(u) = check_scalar_equivalence(
        "l2_norm",
        "scaled_subnormal_safe",
        subnormal_expected,
        subnormal_scaled,
        &spec,
    )? {
        max_ulp = max_ulp.max(u);
    }

    Ok(KernelReport {
        kernel: "l2_norm",
        baseline_name: "l2_norm_raw",
        alternative_name: "l2_norm_scaled",
        cases_checked: cases.len() + 2,
        max_observed_ulp: max_ulp,
    })
}

fn verify_exp_approx() -> Result<KernelReport, VerificationError> {
    let spec = EquivalenceSpec::new(16, 1e-13, 1e-300)?;
    let cases: [(&'static str, f64); 12] = [
        ("zero", 0.0),
        ("neg_zero", -0.0),
        ("subnormal_pos", f64::from_bits(1)),
        ("subnormal_neg", -f64::from_bits(1)),
        ("small_pos", 0.25),
        ("small_neg", -0.25),
        ("unit_pos", 1.0),
        ("unit_neg", -1.0),
        ("moderate_pos", 2.5),
        ("overflow_pos", 800.0),
        ("underflow_neg", -800.0),
        ("nan", f64::NAN),
    ];

    let mut max_ulp = 0u64;
    for (name, x) in cases {
        let base = exp_taylor_naive(x);
        let alt = exp_pade_reduced(x);
        if let Some(u) = check_scalar_equivalence("exp_approx", name, base, alt, &spec)? {
            max_ulp = max_ulp.max(u);
        }
    }

    // Explicit +/-Inf checks.
    for (name, x) in [("pos_inf", f64::INFINITY), ("neg_inf", f64::NEG_INFINITY)] {
        let base = exp_taylor_naive(x);
        let alt = exp_pade_reduced(x);
        if let Some(u) = check_scalar_equivalence("exp_approx", name, base, alt, &spec)? {
            max_ulp = max_ulp.max(u);
        }
    }

    // Full-range sanity check of range-reduced Pade against std f64::exp across
    // negative cancellation regime and subnormal output regime.
    let wide_spec = EquivalenceSpec::new(8, 1e-14, 0.0)?;
    for (name, x) in [
        ("wide_neg_20", -20.0_f64),
        ("wide_pos_50", 50.0_f64),
        ("subnormal_out", -720.0_f64),
    ] {
        let reference = x.exp();
        let alt = exp_pade_reduced(x);
        if let Some(u) = check_scalar_equivalence("exp_approx", name, reference, alt, &wide_spec)? {
            max_ulp = max_ulp.max(u);
        }
    }

    Ok(KernelReport {
        kernel: "exp_approx",
        baseline_name: "exp_taylor_naive",
        alternative_name: "exp_pade_reduced",
        cases_checked: cases.len() + 5,
        max_observed_ulp: max_ulp,
    })
}

/// Runs domain-contract equivalence verification across all five numeric kernel
/// pairs and returns the aggregate verification report.
pub fn verify_all_definitions() -> Result<VerificationReport, VerificationError> {
    let kernels = vec![
        verify_poly_eval()?,
        verify_prefix_sum()?,
        verify_variance_centered()?,
        verify_l2_norm()?,
        verify_exp_approx()?,
    ];
    let total_cases = kernels.iter().map(|k| k.cases_checked).sum();
    Ok(VerificationReport {
        kernels,
        total_cases,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cand(name: &str, median_ns: f64, code_nodes: usize, equivalent: bool) -> CandidateMetrics {
        CandidateMetrics {
            name: name.to_string(),
            median_ns,
            code_nodes,
            equivalent,
        }
    }

    #[test]
    fn verify_all_definitions_passes() {
        let report = verify_all_definitions().expect("all 5 kernel pairs must verify");
        assert_eq!(report.kernels.len(), 5);
        assert!(report.total_cases >= 50);
    }

    #[test]
    fn cross_zero_ulp_distance_is_ordered_and_exact() {
        assert_eq!(ulp_distance(0.0, -0.0), Some(0));
        let min_sub = f64::from_bits(1);
        assert_eq!(ulp_distance(0.0, min_sub), Some(1));
        assert_eq!(ulp_distance(-min_sub, 0.0), Some(1));
        assert_eq!(ulp_distance(-min_sub, min_sub), Some(2));
        assert_eq!(
            ulp_distance(1.0, f64::from_bits(1.0_f64.to_bits() + 5)),
            Some(5)
        );
        assert_eq!(ulp_distance(f64::NAN, 0.0), None);
        assert_eq!(ulp_distance(f64::INFINITY, f64::INFINITY), None);
        assert!(ordered_f64_key(-f64::MAX).unwrap() < ordered_f64_key(f64::MAX).unwrap());
    }

    #[test]
    fn equivalence_spec_rejects_invalid_tolerances() {
        assert!(EquivalenceSpec::new(4, -1e-6, 0.0).is_err());
        assert!(EquivalenceSpec::new(4, f64::NAN, 0.0).is_err());
        assert!(EquivalenceSpec::new(4, f64::INFINITY, 0.0).is_err());
        assert!(EquivalenceSpec::new(4, 0.0, -1.0).is_err());
        assert!(EquivalenceSpec::new(4, 0.0, f64::NAN).is_err());
    }

    #[test]
    fn scalar_equivalence_catches_special_disagreements() {
        let spec = EquivalenceSpec::new(4, 1e-12, 1e-300).unwrap();
        assert!(check_scalar_equivalence("k", "nan_vs_num", f64::NAN, 0.0, &spec).is_err());
        assert!(
            check_scalar_equivalence("k", "inf_sign", f64::INFINITY, f64::NEG_INFINITY, &spec)
                .is_err()
        );
        assert!(
            check_scalar_equivalence("k", "inf_vs_max", f64::INFINITY, f64::MAX, &spec).is_err()
        );
        assert!(check_scalar_equivalence("k", "nan_both", f64::NAN, f64::NAN, &spec).is_ok());
        assert!(check_scalar_equivalence(
            "k",
            "neg_inf_both",
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
            &spec
        )
        .is_ok());
        // Opposite-sign f64::MAX must not false-accept when rel_tol > 1.0 (true rel_err = 2.0).
        let wide = EquivalenceSpec::new(0, 1.1, 0.0).unwrap();
        assert!(check_scalar_equivalence("k", "max_opp", f64::MAX, -f64::MAX, &wide).is_err());
    }

    #[test]
    fn poly_eval_handles_all_regimes() {
        assert_eq!(poly_eval_naive(&[], 5.0), 0.0);
        assert_eq!(poly_eval_horner(&[], 5.0), 0.0);
        assert_eq!(poly_eval_naive(&[7.0], f64::NAN), 7.0);
        assert_eq!(poly_eval_horner(&[7.0], f64::NAN), 7.0);
        assert!(poly_eval_horner(&[1.0, 2.0], f64::NAN).is_nan());
        assert_eq!(poly_eval_horner(&[1.0, 2.0, 3.0], 2.0), 17.0);
        assert_eq!(poly_eval_naive(&[1.0, 2.0, 3.0], 2.0), 17.0);
    }

    #[test]
    fn prefix_sum_pre_mutation_check_and_unrolling() {
        let mut buf = [10.0, 20.0];
        let err = prefix_sum_unrolled4(&[1.0, 2.0, 3.0], &mut buf).unwrap_err();
        assert_eq!(
            err,
            KernelError::LengthMismatch {
                expected: 3,
                actual: 2
            }
        );
        assert_eq!(buf, [10.0, 20.0]);

        let input = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
        let mut out_s = [0.0; 6];
        let mut out_u = [0.0; 6];
        prefix_sum_scalar(&input, &mut out_s).unwrap();
        prefix_sum_unrolled4(&input, &mut out_u).unwrap();
        assert_eq!(out_s, [1.0, 3.0, 6.0, 10.0, 15.0, 21.0]);
        assert_eq!(out_s, out_u);
    }

    #[test]
    fn variance_welford_matches_two_pass_and_handles_offset() {
        let small = [2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0];
        assert!((variance_two_pass(&small) - 4.0).abs() < 1e-12);
        assert!((variance_welford(&small) - 4.0).abs() < 1e-12);
        assert!(variance_welford(&[f64::INFINITY]).is_nan());
        assert!(variance_two_pass(&[f64::INFINITY]).is_nan());
        // Extreme opposite-sign finite inputs must overflow to +Inf, never -Inf or NaN.
        assert_eq!(variance_welford(&[1e308, -1e308]), f64::INFINITY);
        assert_eq!(variance_two_pass(&[1e308, -1e308]), f64::INFINITY);
        assert_eq!(variance_welford(&[1e308, -1e308, 0.0]), f64::INFINITY);
        assert_eq!(variance_two_pass(&[1e308, -1e308, 0.0]), f64::INFINITY);
    }

    #[test]
    fn l2_norm_scaled_prevents_overflow_and_underflow() {
        assert!(l2_norm_raw(&[3e200, 4e200]).is_infinite());
        assert!((l2_norm_scaled(&[3e200, 4e200]) - 5e200).abs() <= 1e186);
        assert_eq!(l2_norm_raw(&[f64::from_bits(3), f64::from_bits(4)]), 0.0);
        assert_eq!(
            l2_norm_scaled(&[f64::from_bits(3), f64::from_bits(4)]),
            f64::from_bits(5)
        );
        assert!(l2_norm_scaled(&[f64::INFINITY, f64::NAN]).is_nan());
        assert_eq!(l2_norm_scaled(&[f64::NEG_INFINITY, 1.0]), f64::INFINITY);
    }

    #[test]
    fn exp_pade_reduced_accurate_across_full_range() {
        for x in [
            -720.0_f64,
            -50.0,
            -10.0,
            -1.0,
            -0.0,
            0.0,
            0.5,
            1.0,
            10.0,
            50.0,
            700.0,
            709.782_712_893_384,
        ] {
            let expected = x.exp();
            let got = exp_pade_reduced(x);
            let ulp = ulp_distance(expected, got).expect("finite expected and got");
            assert!(
                ulp <= 4,
                "x={x}: expected={expected:e}, got={got:e}, ulp={ulp}"
            );
        }
        assert_eq!(exp_pade_reduced(f64::INFINITY), f64::INFINITY);
        assert_eq!(exp_pade_reduced(f64::NEG_INFINITY), 0.0);
        assert!(exp_pade_reduced(f64::NAN).is_nan());
    }

    #[test]
    fn select_winner_picks_shortest_within_noise_with_lex_tiebreak() {
        let candidates = [
            cand("fast_verbose", 100.0, 42, true),
            cand("within_noise_short_b", 104.0, 12, true),
            cand("within_noise_short_a", 105.0, 12, true),
            cand("outside_noise_tiny", 106.0, 4, true),
            cand("faster_but_inequiv", 10.0, 2, false),
        ];
        let winner = select_winner(&candidates, 0.05).expect("must select winner");
        assert_eq!(winner.name, "within_noise_short_a");
    }

    #[test]
    fn select_winner_zero_noise_margin_picks_fastest_only() {
        let candidates = [
            cand("fast_b", 100.0, 20, true),
            cand("fast_a", 100.0, 20, true),
            cand("slower_short", 100.001, 5, true),
        ];
        let winner = select_winner(&candidates, 0.0).expect("must select winner");
        assert_eq!(winner.name, "fast_a");

        // Verify no overflow near f64::MAX when computing relative slowdown.
        let large = [
            cand("max_fast", f64::MAX * 0.9, 20, true),
            cand("max_slow", f64::MAX, 4, true),
        ];
        let w = select_winner(&large, 0.05).expect("must not overflow near f64::MAX");
        assert_eq!(w.name, "max_fast");
    }

    #[test]
    fn select_winner_rejects_all_invalid_inputs() {
        assert_eq!(select_winner(&[], 0.05), Err(SearchError::EmptyCandidates));

        assert_eq!(
            select_winner(&[cand("", 10.0, 5, true)], 0.05),
            Err(SearchError::EmptyCandidateName)
        );

        assert_eq!(
            select_winner(
                &[cand("dup", 10.0, 5, true), cand("dup", 12.0, 4, true)],
                0.05
            ),
            Err(SearchError::DuplicateCandidateName("dup".into()))
        );

        for bad_ns in [0.0, -1.0, -0.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let input = [cand("bad", bad_ns, 5, true)];
            let res = select_winner(&input, 0.05);
            assert!(
                matches!(res, Err(SearchError::InvalidMedianNs { .. })),
                "expected InvalidMedianNs for {bad_ns:?}, got {res:?}"
            );
        }

        // Invalid median_ns on an inequivalent candidate must still be rejected.
        assert!(matches!(
            select_winner(
                &[
                    cand("ok", 10.0, 5, true),
                    cand("bad_ineq", f64::NAN, 5, false)
                ],
                0.05
            ),
            Err(SearchError::InvalidMedianNs { .. })
        ));

        for bad_margin in [-0.01, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let input = [cand("ok", 10.0, 5, true)];
            let res = select_winner(&input, bad_margin);
            assert!(
                matches!(res, Err(SearchError::InvalidNoiseMargin(_))),
                "expected InvalidNoiseMargin for {bad_margin:?}, got {res:?}"
            );
        }

        assert_eq!(
            select_winner(
                &[cand("a", 10.0, 5, false), cand("b", 20.0, 3, false)],
                0.05
            ),
            Err(SearchError::NoEquivalentCandidates)
        );
    }
}
