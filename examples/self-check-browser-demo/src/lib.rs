//! Deterministic self-check parity demo comparing plain Rust reference kernels
//! against Ruchy-emitted Rust kernels, with offline zero-CDN HTML5+SVG and
//! RFC 8259 JSON report generation.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use std::collections::BTreeSet;
use std::fmt;

/// Maximum permitted output size (in bytes) for rendered HTML or JSON reports.
///
/// Checked incrementally before every buffer append to prevent unbounded
/// memory allocation.
pub const MAX_REPORT_BYTES: usize = 256 * 1024;

/// Canonical IEEE-754 quiet NaN bit pattern used for NaN parity normalization.
pub const CANONICAL_QNAN_BITS: u64 = 0x7ff8_0000_0000_0000;

/// Maximum allowed ULP distance for built-in kernel parity verification.
pub const BUILTIN_MAX_ULP: u64 = 0;

/// Plain Rust reference implementations of the six numeric kernels.
pub mod plain_rust {
    /// Computes the dot product of two equal-length `f64` slices.
    ///
    /// Returns `f64::NAN` if slice lengths differ.
    #[must_use]
    pub fn dot(a: &[f64], b: &[f64]) -> f64 {
        if a.len() != b.len() {
            return f64::NAN;
        }
        let mut acc = 0.0_f64;
        for (&x, &y) in a.iter().zip(b.iter()) {
            acc += x * y;
        }
        acc
    }

    /// Computes the numerically stable logistic sigmoid `1 / (1 + exp(-x))`.
    #[must_use]
    pub fn sigmoid(x: f64) -> f64 {
        if x.is_nan() {
            return f64::NAN;
        }
        if x >= 0.0 {
            1.0 / (1.0 + (-x).exp())
        } else {
            let e = x.exp();
            e / (1.0 + e)
        }
    }

    fn lerp_overflow_safe(a: f64, b: f64, t: f64, delta: f64) -> f64 {
        if (0.0..=1.0).contains(&t) {
            return (1.0 - t) * a + t * b;
        }
        if !t.is_finite() {
            return if delta.is_finite() {
                a + delta * t
            } else {
                (0.5 * b - 0.5 * a) * t
            };
        }
        if delta.is_finite() {
            return t * (a / t + delta);
        }
        let half_a = 0.5 * a;
        let half_delta = 0.5 * b - 0.5 * a;
        if t.abs() >= 1.0 {
            ((half_a / t + half_delta) * t) * 2.0
        } else {
            (half_a + half_delta * t) * 2.0
        }
    }

    /// Computes linear interpolation between `a` and `b` at factor `t`.
    ///
    /// Avoids intermediate `b - a` and `(b - a) * t` overflow on extreme
    /// finite endpoints across both interpolation (`0 <= t <= 1`) and
    /// extrapolation (`t < 0` or `t > 1`).
    #[must_use]
    pub fn lerp(a: f64, b: f64, t: f64) -> f64 {
        if a.is_finite() && b.is_finite() {
            if t == 0.0 {
                return a;
            }
            if t == 1.0 {
                return b;
            }
            let delta = b - a;
            let prod = delta * t;
            if !delta.is_finite() || !prod.is_finite() {
                return lerp_overflow_safe(a, b, t, delta);
            }
            return a + prod;
        }
        a + (b - a) * t
    }

    fn smoothstep_boundary(edge0: f64, edge1: f64, x: f64) -> Option<f64> {
        let rising = edge0 < edge1;
        if (rising && x <= edge0) || (!rising && x >= edge0) {
            return Some(0.0);
        }
        if (rising && x >= edge1) || (!rising && x <= edge1) {
            return Some(1.0);
        }
        None
    }

    /// Computes cubic Hermite smoothstep over `[edge0, edge1]`.
    ///
    /// Returns `f64::NAN` when any argument is `NaN`, either edge is
    /// non-finite, or `edge0 == edge1`. Pre-clamps at both edges and
    /// half-scales when `edge1 - edge0` overflows on extreme finite endpoints.
    #[must_use]
    pub fn smoothstep(edge0: f64, edge1: f64, x: f64) -> f64 {
        if !edge0.is_finite() || !edge1.is_finite() || x.is_nan() || edge0 == edge1 {
            return f64::NAN;
        }
        if let Some(bound) = smoothstep_boundary(edge0, edge1, x) {
            return bound;
        }
        let denom = edge1 - edge0;
        let t = if denom.is_finite() {
            ((x - edge0) / denom).clamp(0.0, 1.0)
        } else {
            ((0.5 * x - 0.5 * edge0) / (0.5 * edge1 - 0.5 * edge0)).clamp(0.0, 1.0)
        };
        t * t * (3.0 - 2.0 * t)
    }

    /// Computes the hyperbolic tangent `tanh(x)`.
    #[must_use]
    pub fn tanh(x: f64) -> f64 {
        x.tanh()
    }

    fn max_abs_or_nan(v: &[f64]) -> Option<f64> {
        let mut scale = 0.0_f64;
        for &x in v {
            if x.is_nan() {
                return None;
            }
            scale = scale.max(x.abs());
        }
        Some(scale)
    }

    /// Clamps a vector's Euclidean (L2) norm to at most `max_norm`.
    ///
    /// Uses max-absolute-value scaling to avoid intermediate overflow and
    /// underflow on extreme magnitudes. Returns a vector of `f64::NAN` if
    /// `max_norm` is negative or `NaN`, if any element is `NaN`, or if an
    /// infinite element cannot be scaled to a finite `max_norm`.
    #[must_use]
    pub fn clamp_norm(v: &[f64], max_norm: f64) -> Vec<f64> {
        if v.is_empty() {
            return Vec::new();
        }
        if max_norm.is_nan() || max_norm < 0.0 {
            return vec![f64::NAN; v.len()];
        }
        let max_norm = if max_norm == 0.0 { 0.0 } else { max_norm };
        let Some(scale) = max_abs_or_nan(v) else {
            return vec![f64::NAN; v.len()];
        };
        if scale == 0.0 || (scale.is_infinite() && max_norm.is_infinite()) {
            return v.to_vec();
        }
        if scale.is_infinite() {
            return vec![f64::NAN; v.len()];
        }
        let sum_sq: f64 = v
            .iter()
            .map(|&x| {
                let s = x / scale;
                s * s
            })
            .sum();
        let unit_norm = sum_sq.sqrt();
        let unit_scale = max_norm / unit_norm;
        if scale <= unit_scale {
            return v.to_vec();
        }
        let factor = unit_scale / scale;
        if factor >= f64::MIN_POSITIVE {
            v.iter().map(|&x| x * factor).collect()
        } else {
            v.iter().map(|&x| (x / scale) * unit_scale).collect()
        }
    }
}

/// Ruchy-emitted Rust implementations of the same six numeric kernels.
pub mod ruchy_emitted {
    /// Ruchy-emitted dot product of two equal-length `f64` slices.
    #[must_use]
    pub fn dot(a: &[f64], b: &[f64]) -> f64 {
        if a.len() != b.len() {
            return f64::NAN;
        }
        let mut acc: f64 = 0.0;
        let mut idx: usize = 0;
        let len: usize = a.len();
        while idx < len {
            acc += a[idx] * b[idx];
            idx += 1;
        }
        acc
    }

    /// Ruchy-emitted numerically stable logistic sigmoid.
    #[must_use]
    pub fn sigmoid(x: f64) -> f64 {
        if x.is_nan() {
            return f64::NAN;
        }
        if x >= 0.0 {
            let denom: f64 = 1.0 + (-x).exp();
            1.0 / denom
        } else {
            let exp_x: f64 = x.exp();
            exp_x / (1.0 + exp_x)
        }
    }

    fn lerp_overflow_safe(a: f64, b: f64, t: f64, delta: f64) -> f64 {
        if (0.0..=1.0).contains(&t) {
            return (1.0 - t) * a + t * b;
        }
        if !t.is_finite() {
            return if delta.is_finite() {
                a + delta * t
            } else {
                (0.5 * b - 0.5 * a) * t
            };
        }
        if delta.is_finite() {
            return t * (a / t + delta);
        }
        let half_a: f64 = 0.5 * a;
        let half_delta: f64 = 0.5 * b - 0.5 * a;
        if t.abs() >= 1.0 {
            ((half_a / t + half_delta) * t) * 2.0
        } else {
            (half_a + half_delta * t) * 2.0
        }
    }

    /// Ruchy-emitted linear interpolation between `a` and `b` at factor `t`.
    #[must_use]
    pub fn lerp(a: f64, b: f64, t: f64) -> f64 {
        if a.is_finite() && b.is_finite() {
            if t == 0.0 {
                return a;
            }
            if t == 1.0 {
                return b;
            }
            let delta: f64 = b - a;
            let prod: f64 = delta * t;
            if !delta.is_finite() || !prod.is_finite() {
                return lerp_overflow_safe(a, b, t, delta);
            }
            return a + prod;
        }
        let delta: f64 = b - a;
        a + delta * t
    }

    fn smoothstep_boundary(edge0: f64, edge1: f64, x: f64) -> Option<f64> {
        let rising: bool = edge0 < edge1;
        if (rising && x <= edge0) || (!rising && x >= edge0) {
            return Some(0.0);
        }
        if (rising && x >= edge1) || (!rising && x <= edge1) {
            return Some(1.0);
        }
        None
    }

    /// Ruchy-emitted cubic Hermite smoothstep over `[edge0, edge1]`.
    #[must_use]
    pub fn smoothstep(edge0: f64, edge1: f64, x: f64) -> f64 {
        if !edge0.is_finite() || !edge1.is_finite() || x.is_nan() || edge0 == edge1 {
            return f64::NAN;
        }
        if let Some(bound) = smoothstep_boundary(edge0, edge1, x) {
            return bound;
        }
        let span: f64 = edge1 - edge0;
        let raw_t: f64 = if span.is_finite() {
            (x - edge0) / span
        } else {
            (0.5 * x - 0.5 * edge0) / (0.5 * edge1 - 0.5 * edge0)
        };
        let t: f64 = raw_t.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    /// Ruchy-emitted hyperbolic tangent.
    #[must_use]
    pub fn tanh(x: f64) -> f64 {
        f64::tanh(x)
    }

    fn max_abs_or_nan(v: &[f64]) -> Option<f64> {
        let mut scale: f64 = 0.0;
        let mut idx: usize = 0;
        let n: usize = v.len();
        while idx < n {
            let x: f64 = v[idx];
            if x.is_nan() {
                return None;
            }
            let ax: f64 = x.abs();
            if ax > scale {
                scale = ax;
            }
            idx += 1;
        }
        Some(scale)
    }

    fn scaled_sum_sq(v: &[f64], scale: f64) -> f64 {
        let mut sum_sq: f64 = 0.0;
        let mut idx: usize = 0;
        let n: usize = v.len();
        while idx < n {
            let scaled: f64 = v[idx] / scale;
            sum_sq += scaled * scaled;
            idx += 1;
        }
        sum_sq
    }

    /// Ruchy-emitted L2-norm vector clamping with overflow-safe scaling.
    #[must_use]
    pub fn clamp_norm(v: &[f64], max_norm: f64) -> Vec<f64> {
        let n: usize = v.len();
        if n == 0 {
            return Vec::new();
        }
        if max_norm.is_nan() || max_norm < 0.0 {
            return vec![f64::NAN; n];
        }
        let max_norm: f64 = if max_norm == 0.0 { 0.0 } else { max_norm };
        let Some(scale) = max_abs_or_nan(v) else {
            return vec![f64::NAN; n];
        };
        if scale == 0.0 || (scale.is_infinite() && max_norm.is_infinite()) {
            return v.to_vec();
        }
        if scale.is_infinite() {
            return vec![f64::NAN; n];
        }
        let unit_norm: f64 = scaled_sum_sq(v, scale).sqrt();
        let unit_scale: f64 = max_norm / unit_norm;
        if scale <= unit_scale {
            return v.to_vec();
        }
        scale_vector(v, scale, unit_scale)
    }

    fn scale_vector(v: &[f64], scale: f64, unit_scale: f64) -> Vec<f64> {
        let n: usize = v.len();
        let factor: f64 = unit_scale / scale;
        let use_direct: bool = factor >= f64::MIN_POSITIVE;
        let mut out: Vec<f64> = Vec::with_capacity(n);
        let mut idx: usize = 0;
        while idx < n {
            let scaled = if use_direct {
                v[idx] * factor
            } else {
                (v[idx] / scale) * unit_scale
            };
            out.push(scaled);
            idx += 1;
        }
        out
    }
}

/// Errors returned during self-check report construction, verification, or rendering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReportError {
    /// Suite contains zero kernel results (anti-vacuity rejection).
    EmptySuite,
    /// Two kernel results share the same name.
    DuplicateKernel(String),
    /// A kernel result reported zero executed cases (anti-vacuity rejection).
    EmptyKernelCases(String),
    /// Passed/total counts or pass flag are internally inconsistent.
    InconsistentCounts {
        /// Name of the kernel with inconsistent counts.
        kernel: String,
        /// Reported passed cases.
        passed: usize,
        /// Reported total cases.
        total: usize,
    },
    /// A text identifier is empty or contains forbidden control or Bidi characters.
    InvalidText {
        /// Field name that failed validation.
        field: &'static str,
        /// Short reason for rejection.
        reason: &'static str,
    },
    /// A numeric metric is non-finite or negative.
    InvalidMetric {
        /// Kernel name owning the invalid metric.
        kernel: String,
        /// Metric name.
        metric: &'static str,
    },
    /// Rendered output would exceed the configured byte budget.
    OutputLimitExceeded {
        /// Byte size that would have been reached.
        attempted: usize,
        /// Maximum allowed bytes.
        limit: usize,
    },
    /// One or more built-in parity checks failed.
    ParityFailure {
        /// Number of kernels that failed parity.
        failed_kernels: usize,
    },
    /// Aggregate case count across kernels exceeds `usize::MAX`.
    CaseCountOverflow,
}

impl fmt::Display for ReportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptySuite => write!(f, "self-check suite must contain at least one kernel"),
            Self::DuplicateKernel(name) => write!(f, "duplicate kernel name: {name}"),
            Self::EmptyKernelCases(name) => {
                write!(f, "kernel '{name}' must execute at least one test case")
            }
            Self::InconsistentCounts {
                kernel,
                passed,
                total,
            } => write!(
                f,
                "kernel '{kernel}' has inconsistent counts (passed={passed}, total={total})"
            ),
            Self::InvalidText { field, reason } => {
                write!(f, "invalid text in '{field}': {reason}")
            }
            Self::InvalidMetric { kernel, metric } => {
                write!(
                    f,
                    "invalid non-finite or negative metric '{metric}' in kernel '{kernel}'"
                )
            }
            Self::OutputLimitExceeded { attempted, limit } => {
                write!(f, "output size {attempted} exceeds limit of {limit} bytes")
            }
            Self::ParityFailure { failed_kernels } => {
                write!(f, "{failed_kernels} kernel(s) failed IEEE-754 parity")
            }
            Self::CaseCountOverflow => {
                write!(f, "aggregate case count across kernels overflows usize")
            }
        }
    }
}

impl std::error::Error for ReportError {}

/// Outcome of comparing two `f64` values under strict IEEE-754 parity rules.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ParityOutcome {
    /// Both values matched within the allowed ULP threshold.
    Match {
        /// Ordered cross-zero ULP distance (`0` for canonical NaN or same-sign Inf).
        ulp: u64,
        /// Absolute difference (`0.0` for NaN/Inf matches).
        abs_err: f64,
    },
    /// One value was NaN and the other was not.
    NanVsNonNan,
    /// One value was infinite and the other was finite or opposite-sign infinite.
    InfinityMismatch,
    /// Both values were zero (`0.0`) but had opposite sign bits (`-0.0` vs `+0.0`).
    SignedZeroMismatch,
    /// Both values were finite but exceeded the allowed ULP distance.
    UlpExceeded {
        /// Measured ULP distance.
        ulp: u64,
        /// Measured absolute difference.
        abs_err: f64,
    },
}

impl ParityOutcome {
    /// Returns `true` if the comparison passed parity.
    #[must_use]
    pub fn is_match(self) -> bool {
        matches!(self, Self::Match { .. })
    }
}

/// Normalizes any NaN value to `CANONICAL_QNAN_BITS`; returns non-NaN bits unchanged.
#[must_use]
pub fn canonicalize_f64_bits(x: f64) -> u64 {
    if x.is_nan() {
        CANONICAL_QNAN_BITS
    } else {
        x.to_bits()
    }
}

/// Maps a finite `f64` to a totally ordered `i64` across zero (`-0.0` and `+0.0` both map to `0`).
///
/// Adjacent finite `f64` values differ by `1` in the returned `i64`, including
/// across zero (`-f64::from_bits(1)` maps to `-1` and `+f64::from_bits(1)` maps to `+1`,
/// giving a cross-zero distance of `2` ULPs).
#[must_use]
pub fn finite_f64_to_ordered_i64(x: f64) -> Option<i64> {
    if !x.is_finite() {
        return None;
    }
    let bits = x.to_bits();
    let mag = (bits & 0x7fff_ffff_ffff_ffff) as i64;
    if (bits >> 63) != 0 {
        Some(-mag)
    } else {
        Some(mag)
    }
}

/// Computes the cross-zero ordered `i64` ULP distance between two `f64` values.
///
/// - Both `NaN` -> `Some(0)` (canonical quiet-NaN normalization)
/// - One `NaN` -> `None`
/// - Both `+Inf` or both `-Inf` -> `Some(0)`
/// - One infinite or opposite-sign infinities -> `None`
/// - Both finite -> `Some(ordered_a.abs_diff(ordered_b))`
#[must_use]
pub fn ulp_distance(a: f64, b: f64) -> Option<u64> {
    if a.is_nan() || b.is_nan() {
        return if a.is_nan() && b.is_nan() {
            Some(0)
        } else {
            None
        };
    }
    if a.is_infinite() || b.is_infinite() {
        return if a.is_infinite() && b.is_infinite() && a.is_sign_positive() == b.is_sign_positive()
        {
            Some(0)
        } else {
            None
        };
    }
    let oa = finite_f64_to_ordered_i64(a)?;
    let ob = finite_f64_to_ordered_i64(b)?;
    Some(oa.abs_diff(ob))
}

fn compare_non_finite_parity(plain: f64, ruchy: f64) -> Option<ParityOutcome> {
    if plain.is_nan() || ruchy.is_nan() {
        return if plain.is_nan() && ruchy.is_nan() {
            let _ = (canonicalize_f64_bits(plain), canonicalize_f64_bits(ruchy));
            Some(ParityOutcome::Match {
                ulp: 0,
                abs_err: 0.0,
            })
        } else {
            Some(ParityOutcome::NanVsNonNan)
        };
    }
    if plain.is_infinite() || ruchy.is_infinite() {
        return if plain.is_infinite()
            && ruchy.is_infinite()
            && plain.is_sign_positive() == ruchy.is_sign_positive()
        {
            Some(ParityOutcome::Match {
                ulp: 0,
                abs_err: 0.0,
            })
        } else {
            Some(ParityOutcome::InfinityMismatch)
        };
    }
    None
}

/// Compares two `f64` values under strict IEEE-754 parity rules.
///
/// When `strict_signed_zero` is `true`, `-0.0` and `+0.0` are reported as
/// [`ParityOutcome::SignedZeroMismatch`].
#[must_use]
pub fn compare_f64_parity(
    plain: f64,
    ruchy: f64,
    max_ulp: u64,
    strict_signed_zero: bool,
) -> ParityOutcome {
    if let Some(outcome) = compare_non_finite_parity(plain, ruchy) {
        return outcome;
    }
    if strict_signed_zero
        && plain == 0.0
        && ruchy == 0.0
        && plain.is_sign_negative() != ruchy.is_sign_negative()
    {
        return ParityOutcome::SignedZeroMismatch;
    }
    let Some(ulp) = ulp_distance(plain, ruchy) else {
        return ParityOutcome::InfinityMismatch;
    };
    let raw_diff = (plain - ruchy).abs();
    let abs_err = if raw_diff.is_finite() {
        raw_diff
    } else {
        f64::MAX
    };
    if ulp <= max_ulp {
        ParityOutcome::Match { ulp, abs_err }
    } else {
        ParityOutcome::UlpExceeded { ulp, abs_err }
    }
}

/// Returns `true` if `ch` is a forbidden control, line/paragraph separator, or
/// Unicode Bidi control character (C0, DEL, C1, LS, PS, or Bidi formatting).
#[must_use]
pub fn is_forbidden_control_or_bidi(ch: char) -> bool {
    let cp = ch as u32;
    matches!(
        cp,
        0x0000..=0x001F
            | 0x007F..=0x009F
            | 0x061C
            | 0x200E..=0x200F
            | 0x2028..=0x202E
            | 0x2066..=0x2069
    )
}

fn validate_identifier(field: &'static str, text: &str) -> Result<(), ReportError> {
    if text.trim().is_empty() {
        return Err(ReportError::InvalidText {
            field,
            reason: "must not be empty or whitespace-only",
        });
    }
    if text.chars().any(is_forbidden_control_or_bidi) {
        return Err(ReportError::InvalidText {
            field,
            reason: "contains forbidden control or Bidi character",
        });
    }
    Ok(())
}

/// Parity result for a single numeric kernel pair.
#[derive(Debug, Clone, PartialEq)]
pub struct KernelResult {
    name: String,
    cases_total: usize,
    cases_passed: usize,
    max_ulp: u64,
    max_abs_err: f64,
    passed: bool,
}

impl KernelResult {
    /// Constructs a validated `KernelResult`.
    pub fn new(
        name: impl Into<String>,
        cases_total: usize,
        cases_passed: usize,
        max_ulp: u64,
        max_abs_err: f64,
        passed: bool,
    ) -> Result<Self, ReportError> {
        let name = name.into();
        validate_identifier("kernel.name", &name)?;
        if cases_total == 0 {
            return Err(ReportError::EmptyKernelCases(name));
        }
        if cases_passed > cases_total
            || (passed && cases_passed != cases_total)
            || (!passed && cases_passed == cases_total)
        {
            return Err(ReportError::InconsistentCounts {
                kernel: name,
                passed: cases_passed,
                total: cases_total,
            });
        }
        if !max_abs_err.is_finite() || max_abs_err.is_sign_negative() {
            return Err(ReportError::InvalidMetric {
                kernel: name,
                metric: "max_abs_err",
            });
        }
        Ok(Self {
            name,
            cases_total,
            cases_passed,
            max_ulp,
            max_abs_err,
            passed,
        })
    }

    /// Kernel identifier (e.g. `"dot"`, `"sigmoid"`).
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Total number of test cases executed for this kernel.
    #[must_use]
    pub fn cases_total(&self) -> usize {
        self.cases_total
    }

    /// Number of test cases that satisfied IEEE-754 parity.
    #[must_use]
    pub fn cases_passed(&self) -> usize {
        self.cases_passed
    }

    /// Maximum observed cross-zero ULP distance across finite cases.
    #[must_use]
    pub fn max_ulp(&self) -> u64 {
        self.max_ulp
    }

    /// Maximum observed finite absolute error across all cases.
    #[must_use]
    pub fn max_abs_err(&self) -> f64 {
        self.max_abs_err
    }

    /// Returns `true` if every test case for this kernel passed parity.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.passed
    }

    /// Pass ratio in `[0.0, 1.0]`.
    #[must_use]
    pub fn pass_ratio(&self) -> f64 {
        (self.cases_passed as f64) / (self.cases_total as f64)
    }
}

/// Complete self-check parity report across a suite of numeric kernels.
#[derive(Debug, Clone, PartialEq)]
pub struct SelfCheckReport {
    suite_name: String,
    kernels: Vec<KernelResult>,
}

impl SelfCheckReport {
    /// Constructs a validated `SelfCheckReport` from a non-empty list of kernel results.
    ///
    /// Rejects empty suites, duplicate kernel names, and invalid identifiers.
    pub fn from_results(
        suite_name: impl Into<String>,
        kernels: Vec<KernelResult>,
    ) -> Result<Self, ReportError> {
        let suite_name = suite_name.into();
        validate_identifier("suite_name", &suite_name)?;
        if kernels.is_empty() {
            return Err(ReportError::EmptySuite);
        }
        let mut seen = BTreeSet::new();
        let mut total_cases: usize = 0;
        for kernel in &kernels {
            if !seen.insert(kernel.name.as_str()) {
                return Err(ReportError::DuplicateKernel(kernel.name.clone()));
            }
            total_cases = total_cases
                .checked_add(kernel.cases_total)
                .ok_or(ReportError::CaseCountOverflow)?;
        }
        Ok(Self {
            suite_name,
            kernels,
        })
    }

    /// Runs the built-in 6-kernel side-by-side parity suite (`dot`, `sigmoid`,
    /// `lerp`, `smoothstep`, `tanh`, `clamp_norm`).
    pub fn run_builtin() -> Result<Self, ReportError> {
        let kernels = vec![
            run_dot_suite()?,
            run_sigmoid_suite()?,
            run_lerp_suite()?,
            run_smoothstep_suite()?,
            run_tanh_suite()?,
            run_clamp_norm_suite()?,
        ];
        Self::from_results("plain-rust-vs-ruchy-emitted", kernels)
    }

    /// Suite name.
    #[must_use]
    pub fn suite_name(&self) -> &str {
        &self.suite_name
    }

    /// Per-kernel parity results.
    #[must_use]
    pub fn kernels(&self) -> &[KernelResult] {
        &self.kernels
    }

    /// Number of kernels that passed all test cases.
    #[must_use]
    pub fn kernels_passed(&self) -> usize {
        self.kernels.iter().filter(|k| k.passed).count()
    }

    /// Total number of test cases executed across all kernels.
    #[must_use]
    pub fn total_cases(&self) -> usize {
        self.kernels
            .iter()
            .fold(0_usize, |acc, k| acc.saturating_add(k.cases_total))
    }

    /// Total number of test cases passed across all kernels.
    #[must_use]
    pub fn total_cases_passed(&self) -> usize {
        self.kernels
            .iter()
            .fold(0_usize, |acc, k| acc.saturating_add(k.cases_passed))
    }

    /// Maximum ULP distance observed across all kernels.
    #[must_use]
    pub fn max_ulp(&self) -> u64 {
        self.kernels.iter().map(|k| k.max_ulp).max().unwrap_or(0)
    }

    /// Returns `true` if every kernel in the report passed parity.
    #[must_use]
    pub fn all_passed(&self) -> bool {
        self.kernels.iter().all(|k| k.passed)
    }

    /// Renders a deterministic, offline, zero-CDN HTML5 + inline SVG report.
    ///
    /// Enforces `MAX_REPORT_BYTES` incrementally before every buffer append.
    pub fn render_html(&self) -> Result<String, ReportError> {
        self.render_html_with_limit(MAX_REPORT_BYTES)
    }

    /// Renders the HTML5 + inline SVG report with an explicit byte limit.
    pub fn render_html_with_limit(&self, max_bytes: usize) -> Result<String, ReportError> {
        let mut out = BoundedBuf::new(max_bytes);
        let status_label = if self.all_passed() { "PASS" } else { "FAIL" };
        let status_class = if self.all_passed() { "pass" } else { "fail" };

        out.push_str("<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n")?;
        out.push_str("<title>Ruchy Self-Check Parity Report: ")?;
        push_escaped_html(&mut out, &self.suite_name)?;
        out.push_str("</title>\n<style>\n")?;
        out.push_str("body{font-family:system-ui,-apple-system,sans-serif;margin:2rem;color:#111827;background:#f9fafb;}\n")?;
        out.push_str("h1{font-size:1.5rem;margin-bottom:0.5rem;}\n")?;
        out.push_str(".badge{display:inline-block;padding:0.2rem 0.6rem;border-radius:4px;font-weight:700;color:#fff;}\n")?;
        out.push_str(".pass{background:#15803d;}.fail{background:#b91c1c;}\n")?;
        out.push_str("table{border-collapse:collapse;width:100%;max-width:720px;margin-top:1.5rem;background:#fff;}\n")?;
        out.push_str("th,td{border:1px solid #d1d5db;padding:0.5rem 0.75rem;text-align:left;}\n")?;
        out.push_str("th{background:#f3f4f6;}\n")?;
        out.push_str("svg{max-width:720px;height:auto;display:block;margin-top:1.25rem;background:#fff;border:1px solid #d1d5db;}\n")?;
        out.push_str("</style>\n</head>\n<body>\n<h1>Self-Check Parity Report: ")?;
        push_escaped_html(&mut out, &self.suite_name)?;
        out.push_str("</h1>\n<p><span class=\"badge ")?;
        out.push_str(status_class)?;
        out.push_str("\">")?;
        out.push_str(status_label)?;
        out.push_str("</span> ")?;
        out.push_str(&format!(
            "Kernels: {}/{} | Cases: {}/{} | Max ULP: {}",
            self.kernels_passed(),
            self.kernels.len(),
            self.total_cases_passed(),
            self.total_cases(),
            self.max_ulp()
        ))?;
        out.push_str("</p>\n")?;

        // Inline SVG bar chart with finite non-negative clamped geometry.
        let row_h = 34.0_f64;
        let top_pad = 24.0_f64;
        let bottom_pad = 16.0_f64;
        let svg_w = 720.0_f64;
        let svg_h = clamp_svg_dim(
            top_pad + bottom_pad + (self.kernels.len() as f64) * row_h,
            64.0,
            4096.0,
        );
        let bar_x = 180.0_f64;
        let bar_max_w = 420.0_f64;
        let bar_h = 20.0_f64;

        out.push_str(&format!(
            "<svg viewBox=\"0 0 {svg_w:.0} {svg_h:.0}\" role=\"img\" aria-label=\"Kernel parity pass rate chart\">\n"
        ))?;
        out.push_str(&format!(
            "<rect x=\"0\" y=\"0\" width=\"{svg_w:.0}\" height=\"{svg_h:.0}\" fill=\"#ffffff\"/>\n"
        ))?;

        for (idx, kernel) in self.kernels.iter().enumerate() {
            let y = clamp_svg_dim(top_pad + (idx as f64) * row_h, 0.0, svg_h);
            let text_y = clamp_svg_dim(y + 15.0, 0.0, svg_h);
            let ratio = clamp_svg_dim(kernel.pass_ratio(), 0.0, 1.0);
            let bar_w = clamp_svg_dim(ratio * bar_max_w, 0.0, bar_max_w);
            let pct = clamp_svg_dim(ratio * 100.0, 0.0, 100.0);
            let fill = if kernel.passed { "#15803d" } else { "#b91c1c" };

            out.push_str(&format!(
                "<text x=\"12\" y=\"{text_y:.1}\" font-size=\"13\" fill=\"#111827\">"
            ))?;
            push_escaped_html(&mut out, &kernel.name)?;
            out.push_str("</text>\n")?;
            out.push_str(&format!(
                "<rect x=\"{bar_x:.1}\" y=\"{y:.1}\" width=\"{bar_max_w:.1}\" height=\"{bar_h:.1}\" fill=\"#e5e7eb\"/>\n"
            ))?;
            out.push_str(&format!(
                "<rect x=\"{bar_x:.1}\" y=\"{y:.1}\" width=\"{bar_w:.1}\" height=\"{bar_h:.1}\" fill=\"{fill}\"/>\n"
            ))?;
            out.push_str(&format!(
                "<text x=\"612\" y=\"{text_y:.1}\" font-size=\"12\" fill=\"#374151\">{pct:.1}% ({}/{})</text>\n",
                kernel.cases_passed, kernel.cases_total
            ))?;
        }
        out.push_str("</svg>\n")?;

        // Summary table.
        out.push_str("<table>\n<thead><tr><th>Kernel</th><th>Cases</th><th>Max ULP</th><th>Max Abs Error</th><th>Status</th></tr></thead>\n<tbody>\n")?;
        for kernel in &self.kernels {
            let kstatus = if kernel.passed { "PASS" } else { "FAIL" };
            let kclass = if kernel.passed { "pass" } else { "fail" };
            out.push_str("<tr><td>")?;
            push_escaped_html(&mut out, &kernel.name)?;
            out.push_str(&format!(
                "</td><td>{}/{}</td><td>{}</td><td>{:.3e}</td><td><span class=\"badge {kclass}\">{kstatus}</span></td></tr>\n",
                kernel.cases_passed, kernel.cases_total, kernel.max_ulp, kernel.max_abs_err
            ))?;
        }
        out.push_str("</tbody>\n</table>\n</body>\n</html>\n")?;

        Ok(out.into_inner())
    }

    /// Renders a deterministic RFC 8259 JSON parity report.
    ///
    /// Enforces `MAX_REPORT_BYTES` incrementally before every buffer append.
    pub fn render_json(&self) -> Result<String, ReportError> {
        self.render_json_with_limit(MAX_REPORT_BYTES)
    }

    /// Renders the RFC 8259 JSON report with an explicit byte limit.
    pub fn render_json_with_limit(&self, max_bytes: usize) -> Result<String, ReportError> {
        let mut out = BoundedBuf::new(max_bytes);
        out.push_str("{\n  \"suite\": ")?;
        push_escaped_json_string(&mut out, &self.suite_name)?;
        out.push_str(&format!(
            ",\n  \"all_passed\": {},\n  \"kernels_total\": {},\n  \"kernels_passed\": {},\n  \"cases_total\": {},\n  \"cases_passed\": {},\n  \"max_ulp\": {},\n  \"kernels\": [\n",
            self.all_passed(),
            self.kernels.len(),
            self.kernels_passed(),
            self.total_cases(),
            self.total_cases_passed(),
            self.max_ulp()
        ))?;
        for (idx, kernel) in self.kernels.iter().enumerate() {
            if idx > 0 {
                out.push_str(",\n")?;
            }
            out.push_str("    {\"name\": ")?;
            push_escaped_json_string(&mut out, &kernel.name)?;
            out.push_str(&format!(
                ", \"cases_total\": {}, \"cases_passed\": {}, \"max_ulp\": {}, \"max_abs_err\": {:.17e}, \"passed\": {}}}",
                kernel.cases_total,
                kernel.cases_passed,
                kernel.max_ulp,
                kernel.max_abs_err,
                kernel.passed
            ))?;
        }
        out.push_str("\n  ]\n}\n")?;
        Ok(out.into_inner())
    }
}

/// Runs the built-in 6-kernel parity suite and fails if any kernel does not pass.
pub fn verify_all() -> Result<SelfCheckReport, ReportError> {
    let report = SelfCheckReport::run_builtin()?;
    let failed = report.kernels().len() - report.kernels_passed();
    if failed > 0 {
        return Err(ReportError::ParityFailure {
            failed_kernels: failed,
        });
    }
    Ok(report)
}

/// Escapes text for safe inclusion in HTML5 / SVG text and attribute contexts.
///
/// Escapes `&`, `<`, `>`, `"`, `'` and strips C0, DEL, C1, LS, PS, and Unicode
/// Bidi control characters so neither raw markup nor Bidi overrides can appear
/// in the rendered document.
pub fn escape_html(input: &str) -> Result<String, ReportError> {
    let mut out = BoundedBuf::new(MAX_REPORT_BYTES);
    push_escaped_html(&mut out, input)?;
    Ok(out.into_inner())
}

/// Formats text as a quoted RFC 8259 JSON string with full C0/DEL/C1/LS/PS/Bidi
/// `\uXXXX` escaping.
pub fn escape_json_string(input: &str) -> Result<String, ReportError> {
    let mut out = BoundedBuf::new(MAX_REPORT_BYTES);
    push_escaped_json_string(&mut out, input)?;
    Ok(out.into_inner())
}

/// Clamps an SVG geometry value to a finite non-negative range `[min, max]`.
///
/// Normalizes `-0.0` to `+0.0` so SVG attributes never emit negative zero.
#[must_use]
pub fn clamp_svg_dim(val: f64, min: f64, max: f64) -> f64 {
    let lo = if min.is_finite() && min > 0.0 {
        min
    } else {
        0.0
    };
    let hi = if max.is_finite() && max >= lo {
        max
    } else {
        lo
    };
    let clamped = if !val.is_finite() {
        lo
    } else {
        val.clamp(lo, hi)
    };
    if clamped == 0.0 {
        0.0
    } else {
        clamped
    }
}

struct BoundedBuf {
    buf: String,
    cap: usize,
}

impl BoundedBuf {
    fn new(cap: usize) -> Self {
        Self {
            buf: String::with_capacity(cap.min(4096)),
            cap,
        }
    }

    fn push_str(&mut self, s: &str) -> Result<(), ReportError> {
        let remaining = self.cap.saturating_sub(self.buf.len());
        if s.len() > remaining {
            return Err(ReportError::OutputLimitExceeded {
                attempted: self.buf.len().saturating_add(s.len()),
                limit: self.cap,
            });
        }
        self.buf.push_str(s);
        Ok(())
    }

    fn push_char(&mut self, ch: char) -> Result<(), ReportError> {
        let need = ch.len_utf8();
        let remaining = self.cap.saturating_sub(self.buf.len());
        if need > remaining {
            return Err(ReportError::OutputLimitExceeded {
                attempted: self.buf.len().saturating_add(need),
                limit: self.cap,
            });
        }
        self.buf.push(ch);
        Ok(())
    }

    fn into_inner(self) -> String {
        self.buf
    }
}

fn push_escaped_html(out: &mut BoundedBuf, input: &str) -> Result<(), ReportError> {
    for ch in input.chars() {
        if is_forbidden_control_or_bidi(ch) {
            continue;
        }
        match ch {
            '&' => out.push_str("&amp;")?,
            '<' => out.push_str("&lt;")?,
            '>' => out.push_str("&gt;")?,
            '"' => out.push_str("&quot;")?,
            '\'' => out.push_str("&#x27;")?,
            _ => out.push_char(ch)?,
        }
    }
    Ok(())
}

fn push_escaped_json_string(out: &mut BoundedBuf, input: &str) -> Result<(), ReportError> {
    out.push_char('"')?;
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\"")?,
            '\\' => out.push_str("\\\\")?,
            '\u{0008}' => out.push_str("\\b")?,
            '\u{000C}' => out.push_str("\\f")?,
            '\n' => out.push_str("\\n")?,
            '\r' => out.push_str("\\r")?,
            '\t' => out.push_str("\\t")?,
            c if is_forbidden_control_or_bidi(c) => {
                let code = c as u32;
                out.push_str(&format!("\\u{code:04x}"))?;
            }
            c => out.push_char(c)?,
        }
    }
    out.push_char('"')?;
    Ok(())
}

struct SuiteAccumulator {
    total: usize,
    passed: usize,
    max_ulp: u64,
    max_abs_err: f64,
}

impl SuiteAccumulator {
    fn new() -> Self {
        Self {
            total: 0,
            passed: 0,
            max_ulp: 0,
            max_abs_err: 0.0,
        }
    }

    fn record_scalar(&mut self, plain: f64, ruchy: f64) {
        self.total += 1;
        match compare_f64_parity(plain, ruchy, BUILTIN_MAX_ULP, true) {
            ParityOutcome::Match { ulp, abs_err } => {
                self.passed += 1;
                if ulp > self.max_ulp {
                    self.max_ulp = ulp;
                }
                if abs_err > self.max_abs_err {
                    self.max_abs_err = abs_err;
                }
            }
            ParityOutcome::UlpExceeded { ulp, abs_err } => {
                if ulp > self.max_ulp {
                    self.max_ulp = ulp;
                }
                if abs_err > self.max_abs_err {
                    self.max_abs_err = abs_err;
                }
            }
            ParityOutcome::NanVsNonNan
            | ParityOutcome::InfinityMismatch
            | ParityOutcome::SignedZeroMismatch => {
                self.max_ulp = u64::MAX;
            }
        }
    }

    fn record_slice(&mut self, plain: &[f64], ruchy: &[f64]) {
        self.total += 1;
        if plain.len() != ruchy.len() {
            self.max_ulp = u64::MAX;
            return;
        }
        let mut all_ok = true;
        for (&p, &r) in plain.iter().zip(ruchy.iter()) {
            match compare_f64_parity(p, r, BUILTIN_MAX_ULP, true) {
                ParityOutcome::Match { ulp, abs_err } => {
                    if ulp > self.max_ulp {
                        self.max_ulp = ulp;
                    }
                    if abs_err > self.max_abs_err {
                        self.max_abs_err = abs_err;
                    }
                }
                ParityOutcome::UlpExceeded { ulp, abs_err } => {
                    all_ok = false;
                    if ulp > self.max_ulp {
                        self.max_ulp = ulp;
                    }
                    if abs_err > self.max_abs_err {
                        self.max_abs_err = abs_err;
                    }
                }
                ParityOutcome::NanVsNonNan
                | ParityOutcome::InfinityMismatch
                | ParityOutcome::SignedZeroMismatch => {
                    all_ok = false;
                    self.max_ulp = u64::MAX;
                }
            }
        }
        if all_ok {
            self.passed += 1;
        }
    }

    fn finish(self, name: &str) -> Result<KernelResult, ReportError> {
        let passed = self.passed == self.total;
        KernelResult::new(
            name,
            self.total,
            self.passed,
            self.max_ulp,
            self.max_abs_err,
            passed,
        )
    }
}

fn run_dot_suite() -> Result<KernelResult, ReportError> {
    let min_sub = f64::from_bits(1);
    let cases: &[(&[f64], &[f64])] = &[
        (&[], &[]),
        (&[1.0, 2.0, 3.0], &[4.0, 5.0, 6.0]),
        (&[-0.0], &[0.0]),
        (&[0.0], &[-0.0]),
        (&[min_sub, -min_sub], &[1.0, 1.0]),
        (&[1e150, -1e150], &[1e150, 1e150]),
        (&[f64::INFINITY, 1.0], &[1.0, 1.0]),
        (&[f64::NEG_INFINITY, 1.0], &[1.0, 1.0]),
        (&[f64::NAN, 1.0], &[1.0, 2.0]),
        (&[1.0, 2.0], &[1.0]),
    ];
    let mut acc = SuiteAccumulator::new();
    for &(a, b) in cases {
        acc.record_scalar(plain_rust::dot(a, b), ruchy_emitted::dot(a, b));
    }
    acc.finish("dot")
}

fn run_sigmoid_suite() -> Result<KernelResult, ReportError> {
    let min_sub = f64::from_bits(1);
    let cases: &[f64] = &[
        -1000.0,
        -20.0,
        -1.0,
        -min_sub,
        -0.0,
        0.0,
        min_sub,
        1.0,
        20.0,
        1000.0,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NAN,
    ];
    let mut acc = SuiteAccumulator::new();
    for &x in cases {
        acc.record_scalar(plain_rust::sigmoid(x), ruchy_emitted::sigmoid(x));
    }
    acc.finish("sigmoid")
}

fn run_lerp_suite() -> Result<KernelResult, ReportError> {
    let min_sub = f64::from_bits(1);
    let cases: &[(f64, f64, f64)] = &[
        (0.0, 10.0, 0.0),
        (0.0, 10.0, 0.25),
        (0.0, 10.0, 1.0),
        (-5.0, 5.0, 0.5),
        (-0.0, 0.0, 0.0),
        (-min_sub, min_sub, 0.5),
        (-f64::MAX, f64::MAX, 0.0),
        (-f64::MAX, f64::MAX, 0.5),
        (-f64::MAX, f64::MAX, 1.0),
        (-1e308, 0.7e308, 1.5),
        (-1.5e308, -1.0e308, 4.0),
        (1.5e308, 1.0e308, 4.0),
        (1.0, 2.0, f64::INFINITY),
        (1.0, 2.0, f64::NEG_INFINITY),
        (10.0, 20.0, f64::MAX),
        (-10.0, -20.0, f64::MAX),
        (1.0, f64::INFINITY, 0.5),
        (1.0, f64::NEG_INFINITY, 0.5),
        (f64::NAN, 1.0, 0.5),
    ];
    let mut acc = SuiteAccumulator::new();
    for &(a, b, t) in cases {
        acc.record_scalar(plain_rust::lerp(a, b, t), ruchy_emitted::lerp(a, b, t));
    }
    acc.finish("lerp")
}

fn run_smoothstep_suite() -> Result<KernelResult, ReportError> {
    let min_sub = f64::from_bits(1);
    let cases: &[(f64, f64, f64)] = &[
        (0.0, 1.0, -0.5),
        (0.0, 1.0, 0.0),
        (0.0, 1.0, 0.25),
        (0.0, 1.0, 0.5),
        (0.0, 1.0, 0.75),
        (0.0, 1.0, 1.0),
        (0.0, 1.0, 1.5),
        (0.0, 1.0, -0.0),
        (0.0, 1.0, min_sub),
        (0.0, 1.0, f64::INFINITY),
        (0.0, 1.0, f64::NEG_INFINITY),
        (-f64::MAX, f64::MAX, f64::MAX),
        (-f64::MAX, f64::MAX, 0.0),
        (f64::MAX, -f64::MAX, -f64::MAX),
        (0.0, f64::INFINITY, 1.0),
        (f64::NEG_INFINITY, 0.0, -1.0),
        (1.0, 1.0, 1.0),
        (0.0, 1.0, f64::NAN),
    ];
    let mut acc = SuiteAccumulator::new();
    for &(e0, e1, x) in cases {
        acc.record_scalar(
            plain_rust::smoothstep(e0, e1, x),
            ruchy_emitted::smoothstep(e0, e1, x),
        );
    }
    acc.finish("smoothstep")
}

fn run_tanh_suite() -> Result<KernelResult, ReportError> {
    let min_sub = f64::from_bits(1);
    let cases: &[f64] = &[
        -100.0,
        -2.5,
        -1.0,
        -min_sub,
        -0.0,
        0.0,
        min_sub,
        1.0,
        2.5,
        100.0,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NAN,
    ];
    let mut acc = SuiteAccumulator::new();
    for &x in cases {
        acc.record_scalar(plain_rust::tanh(x), ruchy_emitted::tanh(x));
    }
    acc.finish("tanh")
}

fn run_clamp_norm_suite() -> Result<KernelResult, ReportError> {
    let min_sub = f64::from_bits(1);
    let cases: &[(&[f64], f64)] = &[
        (&[], 1.0),
        (&[0.0, -0.0], 1.0),
        (&[3.0, 4.0], 10.0),
        (&[3.0, 4.0], 2.5),
        (&[min_sub, -min_sub], 1.0),
        (&[1e200, 1e200], 1.0),
        (&[f64::MAX, f64::MAX], 1.0),
        (&[f64::MAX, f64::MAX], f64::MAX),
        (&[1e300, 1e300], 1e-300),
        (&[1e300, 1e-30], 1e299),
        (&[f64::MAX, f64::MAX, 1e-20], f64::MAX),
        (&[1e300, 1e-100], 1e200),
        (&[f64::MAX, 0.0], 1e-16),
        (&[1.0, -1.0], -0.0),
        (&[f64::INFINITY, 1.0], 1.0),
        (&[f64::INFINITY, 1.0], f64::INFINITY),
        (&[1.0, f64::NAN], 1.0),
        (&[1.0, 2.0], -1.0),
        (&[1.0, 2.0], f64::NAN),
    ];
    let mut acc = SuiteAccumulator::new();
    for &(v, max_norm) in cases {
        acc.record_slice(
            &plain_rust::clamp_norm(v, max_norm),
            &ruchy_emitted::clamp_norm(v, max_norm),
        );
    }
    acc.finish("clamp_norm")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_suite_passes_all_six_kernels() {
        let report = verify_all().expect("built-in 6-kernel parity suite must pass");
        assert!(report.all_passed());
        assert_eq!(report.kernels().len(), 6);
        assert_eq!(report.kernels_passed(), 6);
        assert_eq!(report.max_ulp(), 0);
        let names: Vec<&str> = report.kernels().iter().map(KernelResult::name).collect();
        assert_eq!(
            names,
            vec!["dot", "sigmoid", "lerp", "smoothstep", "tanh", "clamp_norm"]
        );
    }

    #[test]
    fn kernel_numeric_values_match_expected_math() {
        assert_eq!(plain_rust::dot(&[1.0, 2.0, 3.0], &[4.0, 5.0, 6.0]), 32.0);
        assert_eq!(ruchy_emitted::dot(&[1.0, 2.0, 3.0], &[4.0, 5.0, 6.0]), 32.0);
        assert!((plain_rust::sigmoid(0.0) - 0.5).abs() < 1e-15);
        assert_eq!(plain_rust::lerp(2.0, 10.0, 0.25), 4.0);
        assert_eq!(plain_rust::lerp(-f64::MAX, f64::MAX, 0.0), -f64::MAX);
        assert_eq!(plain_rust::lerp(-f64::MAX, f64::MAX, 0.5), 0.0);
        assert_eq!(plain_rust::lerp(-f64::MAX, f64::MAX, 1.0), f64::MAX);
        assert!((plain_rust::lerp(-1e308, 0.7e308, 1.5) - 1.55e308).abs() < 1e294);
        assert!((plain_rust::lerp(-1.5e308, -1.0e308, 4.0) - 5e307).abs() < 1e294);
        assert!((plain_rust::lerp(1.5e308, 1.0e308, 4.0) - (-5e307)).abs() < 1e294);
        assert_eq!(plain_rust::lerp(1.0, 2.0, f64::INFINITY), f64::INFINITY);
        assert_eq!(plain_rust::lerp(0.0, 1.0, f64::INFINITY), f64::INFINITY);
        assert_eq!(
            plain_rust::lerp(1.0, 2.0, f64::NEG_INFINITY),
            f64::NEG_INFINITY
        );
        assert_eq!(plain_rust::lerp(10.0, 20.0, f64::MAX), f64::INFINITY);
        assert_eq!(plain_rust::lerp(-10.0, -20.0, f64::MAX), f64::NEG_INFINITY);
        assert_eq!(plain_rust::smoothstep(0.0, 1.0, 0.5), 0.5);
        assert_eq!(plain_rust::smoothstep(-f64::MAX, f64::MAX, f64::MAX), 1.0);
        assert_eq!(plain_rust::smoothstep(-f64::MAX, f64::MAX, 0.0), 0.5);
        assert_eq!(plain_rust::smoothstep(f64::MAX, -f64::MAX, -f64::MAX), 1.0);
        assert!(plain_rust::smoothstep(0.0, f64::INFINITY, 1.0).is_nan());
        assert!(plain_rust::smoothstep(f64::NEG_INFINITY, 0.0, -1.0).is_nan());
        assert_eq!(plain_rust::tanh(0.0).to_bits(), 0.0_f64.to_bits());
        assert_eq!(plain_rust::tanh(-0.0).to_bits(), (-0.0_f64).to_bits());
        let clamped = plain_rust::clamp_norm(&[3.0, 4.0], 2.5);
        assert!((clamped[0] - 1.5).abs() < 1e-15);
        assert!((clamped[1] - 2.0).abs() < 1e-15);

        // Extreme clamp_norm magnitudes must not overflow or underflow to zero.
        let inv_sqrt2 = std::f64::consts::FRAC_1_SQRT_2;
        let max_to_one = plain_rust::clamp_norm(&[f64::MAX, f64::MAX], 1.0);
        assert!((max_to_one[0] - inv_sqrt2).abs() < 1e-15);
        assert!((max_to_one[1] - inv_sqrt2).abs() < 1e-15);
        let max_to_max = plain_rust::clamp_norm(&[f64::MAX, f64::MAX], f64::MAX);
        assert!(max_to_max[0].is_finite() && max_to_max[0] > 1e308);
        let huge_to_tiny = plain_rust::clamp_norm(&[1e300, 1e300], 1e-300);
        assert!((huge_to_tiny[0] - 1e-300 * inv_sqrt2).abs() < 1e-314);
        let max_zero_tiny = plain_rust::clamp_norm(&[f64::MAX, 0.0], 1e-16);
        assert_eq!(max_zero_tiny, vec![1e-16, 0.0]);
        let mixed_a = plain_rust::clamp_norm(&[1e300, 1e-30], 1e299);
        assert!((mixed_a[1] - 1e-31).abs() < 1e-45);
        let mixed_b = plain_rust::clamp_norm(&[f64::MAX, f64::MAX, 1e-20], f64::MAX);
        assert!((mixed_b[2] - 1e-20 * inv_sqrt2).abs() < 1e-34);
        let mixed_c = plain_rust::clamp_norm(&[1e300, 1e-100], 1e200);
        assert!((mixed_c[1] - 1e-200).abs() < 1e-214);
        let neg_zero_bound = plain_rust::clamp_norm(&[1.0, -1.0], -0.0);
        let pos_zero_bound = plain_rust::clamp_norm(&[1.0, -1.0], 0.0);
        assert_eq!(neg_zero_bound[0].to_bits(), pos_zero_bound[0].to_bits());
        assert_eq!(neg_zero_bound[1].to_bits(), pos_zero_bound[1].to_bits());
    }

    #[test]
    fn ieee754_parity_edge_cases() {
        // Canonical quiet-NaN normalization across distinct NaN payloads.
        let qnan_a = f64::from_bits(0x7ff8_0000_0000_0001);
        let qnan_b = f64::from_bits(0xfff8_0000_0000_0042);
        assert_eq!(canonicalize_f64_bits(qnan_a), CANONICAL_QNAN_BITS);
        assert_eq!(canonicalize_f64_bits(qnan_b), CANONICAL_QNAN_BITS);
        assert_eq!(ulp_distance(qnan_a, qnan_b), Some(0));
        assert!(compare_f64_parity(qnan_a, qnan_b, 0, true).is_match());
        assert_eq!(
            compare_f64_parity(qnan_a, 0.0, 0, true),
            ParityOutcome::NanVsNonNan
        );

        // Cross-zero ordered i64 ULP distance.
        let neg_sub = f64::from_bits(0x8000_0000_0000_0001);
        let pos_sub = f64::from_bits(0x0000_0000_0000_0001);
        assert_eq!(ulp_distance(neg_sub, pos_sub), Some(2));
        assert_eq!(ulp_distance(-0.0, 0.0), Some(0));
        assert_eq!(
            compare_f64_parity(-0.0, 0.0, 0, true),
            ParityOutcome::SignedZeroMismatch
        );
        assert!(compare_f64_parity(-0.0, 0.0, 0, false).is_match());

        // Infinity vs finite (even f64::MAX, which is 1 bit away) must fail.
        assert_eq!(ulp_distance(f64::MAX, f64::INFINITY), None);
        assert_eq!(
            compare_f64_parity(f64::MAX, f64::INFINITY, 10, true),
            ParityOutcome::InfinityMismatch
        );
        assert_eq!(
            compare_f64_parity(f64::INFINITY, f64::NEG_INFINITY, 10, true),
            ParityOutcome::InfinityMismatch
        );
        assert!(compare_f64_parity(f64::INFINITY, f64::INFINITY, 0, true).is_match());
        assert!(compare_f64_parity(f64::NEG_INFINITY, f64::NEG_INFINITY, 0, true).is_match());
    }

    #[test]
    fn rejects_empty_suite_duplicates_and_bad_identifiers() {
        assert_eq!(
            SelfCheckReport::from_results("suite", Vec::new()),
            Err(ReportError::EmptySuite)
        );
        let k1 = KernelResult::new("dot", 1, 1, 0, 0.0, true).expect("valid");
        let k2 = KernelResult::new("dot", 1, 1, 0, 0.0, true).expect("valid");
        assert_eq!(
            SelfCheckReport::from_results("suite", vec![k1, k2]),
            Err(ReportError::DuplicateKernel("dot".to_string()))
        );
        assert!(matches!(
            KernelResult::new("dot", 0, 0, 0, 0.0, true),
            Err(ReportError::EmptyKernelCases(_))
        ));
        assert!(matches!(
            KernelResult::new("dot", 2, 3, 0, 0.0, false),
            Err(ReportError::InconsistentCounts { .. })
        ));
        assert!(matches!(
            KernelResult::new("dot", 2, 1, 0, 0.0, true),
            Err(ReportError::InconsistentCounts { .. })
        ));
        assert!(matches!(
            KernelResult::new("dot", 2, 2, 0, f64::NAN, true),
            Err(ReportError::InvalidMetric { .. })
        ));
        assert!(matches!(
            KernelResult::new("dot", 2, 2, 0, -0.1, true),
            Err(ReportError::InvalidMetric { .. })
        ));
        assert!(matches!(
            KernelResult::new("dot", 2, 2, 0, -0.0, true),
            Err(ReportError::InvalidMetric { .. })
        ));
        let k_max = KernelResult::new("a", usize::MAX, usize::MAX, 0, 0.0, true).expect("valid");
        let k_one = KernelResult::new("b", 1, 1, 0, 0.0, true).expect("valid");
        assert_eq!(
            SelfCheckReport::from_results("overflow-suite", vec![k_max, k_one]),
            Err(ReportError::CaseCountOverflow)
        );
        assert!(matches!(
            KernelResult::new("bad\u{202E}name", 1, 1, 0, 0.0, true),
            Err(ReportError::InvalidText { .. })
        ));
        assert!(matches!(
            KernelResult::new("bad\x07bell", 1, 1, 0, 0.0, true),
            Err(ReportError::InvalidText { .. })
        ));
        assert!(matches!(
            SelfCheckReport::from_results(
                "bad\nline",
                vec![KernelResult::new("dot", 1, 1, 0, 0.0, true).expect("valid")]
            ),
            Err(ReportError::InvalidText { .. })
        ));
    }

    #[test]
    fn html_report_is_offline_zero_script_and_escapes_xss_and_bidi() {
        let report = verify_all().expect("builtin passes");
        let html = report.render_html().expect("html renders");
        assert!(html.starts_with("<!DOCTYPE html>"));
        assert!(html.contains("<svg "));
        assert!(!html.to_ascii_lowercase().contains("<script"));
        assert!(!html.contains("http://"));
        assert!(!html.contains("https://"));

        // Direct XSS + control/Bidi escaping test.
        let payload =
            "<script>alert(\"x\"&'y')</script>\x00\x1f\x7f\u{0085}\u{2028}\u{2029}\u{202E}\u{2066}";
        let escaped = escape_html(payload).expect("escape succeeds");
        assert_eq!(
            escaped,
            "&lt;script&gt;alert(&quot;x&quot;&amp;&#x27;y&#x27;)&lt;/script&gt;"
        );
        assert!(!escaped.chars().any(is_forbidden_control_or_bidi));

        // Report with printable HTML metacharacters in kernel name must escape them.
        let xss_kernel =
            KernelResult::new("<b>\"&'</b>", 1, 1, 0, 0.0, true).expect("printable ASCII allowed");
        let xss_report = SelfCheckReport::from_results("<suite>", vec![xss_kernel]).expect("valid");
        let xss_html = xss_report.render_html().expect("renders");
        assert!(!xss_html.contains("<b>"));
        assert!(!xss_html.contains("<suite>"));
        assert!(xss_html.contains("&lt;b&gt;&quot;&amp;&#x27;&lt;/b&gt;"));
        assert!(xss_html.contains("&lt;suite&gt;"));
    }

    #[test]
    fn json_report_escapes_control_del_c1_ls_ps_and_bidi() {
        let report = verify_all().expect("builtin passes");
        let json = report.render_json().expect("json renders");
        assert!(json.starts_with("{\n"));
        assert!(json.contains("\"all_passed\": true"));
        assert!(json.contains("\"kernels_total\": 6"));
        assert!(json.contains("\"kernels_passed\": 6"));

        let payload = "\"\\\x00\x08\x0c\n\r\t\x1f\x7f\u{0080}\u{009f}\u{061C}\u{200E}\u{2028}\u{2029}\u{202E}\u{2066}";
        let escaped = escape_json_string(payload).expect("escape succeeds");
        assert_eq!(
            escaped,
            "\"\\\"\\\\\\u0000\\b\\f\\n\\r\\t\\u001f\\u007f\\u0080\\u009f\\u061c\\u200e\\u2028\\u2029\\u202e\\u2066\""
        );
        assert!(!escaped.chars().any(is_forbidden_control_or_bidi));
    }

    #[test]
    fn output_limit_cap_is_enforced_incrementally() {
        let report = verify_all().expect("builtin passes");
        let html_err = report.render_html_with_limit(64);
        assert!(matches!(
            html_err,
            Err(ReportError::OutputLimitExceeded { limit: 64, .. })
        ));
        let json_err = report.render_json_with_limit(32);
        assert!(matches!(
            json_err,
            Err(ReportError::OutputLimitExceeded { limit: 32, .. })
        ));
    }

    #[test]
    fn svg_geometry_clamping_handles_non_finite_and_negative_values() {
        assert_eq!(clamp_svg_dim(f64::NAN, 0.0, 420.0), 0.0);
        assert_eq!(clamp_svg_dim(f64::INFINITY, 0.0, 420.0), 0.0);
        assert_eq!(clamp_svg_dim(f64::NEG_INFINITY, 10.0, 420.0), 10.0);
        assert_eq!(clamp_svg_dim(-50.0, 0.0, 420.0), 0.0);
        assert_eq!(clamp_svg_dim(999.0, 0.0, 420.0), 420.0);
        assert_eq!(clamp_svg_dim(210.0, 0.0, 420.0), 210.0);
        assert_eq!(clamp_svg_dim(-0.0, 0.0, 420.0).to_bits(), 0.0_f64.to_bits());
        assert_eq!(
            clamp_svg_dim(f64::NAN, -0.0, 420.0).to_bits(),
            0.0_f64.to_bits()
        );
    }

    #[test]
    fn reports_are_byte_for_byte_deterministic_and_handle_extreme_ulp() {
        let r1 = verify_all().expect("builtin passes");
        let r2 = verify_all().expect("builtin passes");
        assert_eq!(r1.render_html().expect("h1"), r2.render_html().expect("h2"));
        assert_eq!(r1.render_json().expect("j1"), r2.render_json().expect("j2"));

        // Extreme cross-zero ULP distance (-f64::MAX vs +f64::MAX) must not overflow.
        let extreme_ulp = ulp_distance(-f64::MAX, f64::MAX).expect("finite");
        assert_eq!(extreme_ulp, 0xffdf_ffff_ffff_fffe_u64);
        assert!(matches!(
            compare_f64_parity(-f64::MAX, f64::MAX, 0, true),
            ParityOutcome::UlpExceeded {
                ulp: 0xffdf_ffff_ffff_fffe_u64,
                ..
            }
        ));

        // Zero byte cap must fail cleanly before any write.
        assert!(matches!(
            r1.render_html_with_limit(0),
            Err(ReportError::OutputLimitExceeded { limit: 0, .. })
        ));
        assert!(matches!(
            r1.render_json_with_limit(0),
            Err(ReportError::OutputLimitExceeded { limit: 0, .. })
        ));

        // Failing kernel report renders FAIL badge and false all_passed.
        let fail_k = KernelResult::new("failing_kernel", 4, 3, 2, 1e-6, false).expect("valid");
        let fail_report = SelfCheckReport::from_results("fail-suite", vec![fail_k]).expect("valid");
        assert!(!fail_report.all_passed());
        let fail_html = fail_report.render_html().expect("renders");
        assert!(fail_html.contains("class=\"badge fail\">FAIL</span>"));
        let fail_json = fail_report.render_json().expect("renders");
        assert!(fail_json.contains("\"all_passed\": false"));
    }
}
