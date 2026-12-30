//! Stage 2 (Runtime ULP & Max-Abs-Error Verification) against `AxiomBound`.

use crate::error::LowerError;

/// Numerical error tolerance contract for Stage 2 runtime verification.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AxiomBound {
    pub max_ulp: u32,
    pub max_abs_err: f64,
    pub allow_non_finite: bool,
}

impl AxiomBound {
    /// Creates a validated `AxiomBound`.
    pub fn new(max_ulp: u32, max_abs_err: f64, allow_non_finite: bool) -> Result<Self, LowerError> {
        let bound = Self {
            max_ulp,
            max_abs_err,
            allow_non_finite,
        };
        bound.validate()?;
        Ok(bound)
    }

    /// Validates that `max_abs_err` is finite and non-negative.
    pub fn validate(&self) -> Result<(), LowerError> {
        if !self.max_abs_err.is_finite() || self.max_abs_err < 0.0 {
            return Err(LowerError::InvalidBound(format!(
                "max_abs_err must be finite and >= 0.0, got {}",
                self.max_abs_err
            )));
        }
        Ok(())
    }
}

/// Typed floating-point slice passed to Stage 2 verification.
#[derive(Debug, Clone, Copy)]
pub enum NumericSlice<'a> {
    F64(&'a [f64]),
    F32(&'a [f32]),
}

impl NumericSlice<'_> {
    #[must_use]
    pub const fn precision_name(&self) -> &'static str {
        match self {
            Self::F64(_) => "f64",
            Self::F32(_) => "f32",
        }
    }
}

/// Outcome of Stage 2 (or full two-stage) numerical verification.
#[derive(Debug, Clone, PartialEq)]
pub enum NumericVerdict {
    Pass { max_abs_err: f64, max_ulp: u32 },
    Fail(LowerError),
}

impl NumericVerdict {
    #[must_use]
    pub const fn is_pass(&self) -> bool {
        matches!(self, Self::Pass { .. })
    }
}

/// Maps a finite `f64` to a monotonically ordered `u64` where `-0.0` and `+0.0`
/// share the same key (`0x8000_0000_0000_0000`) and every pair of adjacent
/// representable `f64` values differs by exactly `1`.
#[inline]
fn f64_ordered(x: f64) -> u64 {
    const ZERO_KEY: u64 = 1_u64 << 63;
    if x == 0.0 {
        return ZERO_KEY;
    }
    let bits = x.to_bits();
    let mag = bits & (ZERO_KEY - 1);
    if (bits >> 63) != 0 {
        ZERO_KEY - mag
    } else {
        ZERO_KEY + mag
    }
}

/// Maps a finite `f32` to a monotonically ordered `u32` where `-0.0` and `+0.0`
/// share the same key (`0x8000_0000`) and every pair of adjacent representable
/// `f32` values differs by exactly `1`.
#[inline]
fn f32_ordered(x: f32) -> u32 {
    const ZERO_KEY: u32 = 1_u32 << 31;
    if x == 0.0 {
        return ZERO_KEY;
    }
    let bits = x.to_bits();
    let mag = bits & (ZERO_KEY - 1);
    if (bits >> 31) != 0 {
        ZERO_KEY - mag
    } else {
        ZERO_KEY + mag
    }
}

/// Exact IEEE-754 ULP distance between two finite `f64` values.
///
/// Returns `None` if either argument is `NaN` or infinite. Treats `-0.0` and
/// `+0.0` as identical (`Some(0)`).
#[must_use]
pub fn ulp_distance_f64(a: f64, b: f64) -> Option<u64> {
    if !a.is_finite() || !b.is_finite() {
        return None;
    }
    Some(f64_ordered(a).abs_diff(f64_ordered(b)))
}

/// Exact IEEE-754 ULP distance between two finite `f32` values.
///
/// Returns `None` if either argument is `NaN` or infinite. Treats `-0.0` and
/// `+0.0` as identical (`Some(0)`).
#[must_use]
pub fn ulp_distance_f32(a: f32, b: f32) -> Option<u32> {
    if !a.is_finite() || !b.is_finite() {
        return None;
    }
    Some(f32_ordered(a).abs_diff(f32_ordered(b)))
}

fn check_non_finite_pair(
    index: usize,
    r: f64,
    c: f64,
    allow_non_finite: bool,
) -> Result<(), LowerError> {
    if !allow_non_finite {
        return Err(LowerError::NonFiniteValue {
            index,
            reference: r,
            candidate: c,
        });
    }
    let both_nan = r.is_nan() && c.is_nan();
    let same_inf =
        r.is_infinite() && c.is_infinite() && r.is_sign_positive() == c.is_sign_positive();
    if both_nan || same_inf {
        Ok(())
    } else {
        Err(LowerError::NonFiniteMismatch {
            index,
            reference: r,
            candidate: c,
        })
    }
}

fn check_element_f64(
    index: usize,
    r: f64,
    c: f64,
    bound: &AxiomBound,
) -> Result<(f64, u32), LowerError> {
    if !r.is_finite() || !c.is_finite() {
        check_non_finite_pair(index, r, c, bound.allow_non_finite)?;
        return Ok((0.0, 0));
    }
    let ulp = ulp_distance_f64(r, c).ok_or(LowerError::NonFiniteValue {
        index,
        reference: r,
        candidate: c,
    })?;
    if ulp > u64::from(bound.max_ulp) {
        return Err(LowerError::UlpExceeded {
            index,
            observed: ulp,
            bound: bound.max_ulp,
        });
    }
    let abs_err = (r - c).abs();
    if !abs_err.is_finite() || abs_err > bound.max_abs_err {
        return Err(LowerError::AbsErrExceeded {
            index,
            observed: abs_err,
            bound: bound.max_abs_err,
        });
    }
    Ok((abs_err, ulp as u32))
}

fn check_element_f32(
    index: usize,
    r: f32,
    c: f32,
    bound: &AxiomBound,
) -> Result<(f64, u32), LowerError> {
    if !r.is_finite() || !c.is_finite() {
        check_non_finite_pair(index, f64::from(r), f64::from(c), bound.allow_non_finite)?;
        return Ok((0.0, 0));
    }
    let ulp = ulp_distance_f32(r, c).ok_or(LowerError::NonFiniteValue {
        index,
        reference: f64::from(r),
        candidate: f64::from(c),
    })?;
    if ulp > bound.max_ulp {
        return Err(LowerError::UlpExceeded {
            index,
            observed: u64::from(ulp),
            bound: bound.max_ulp,
        });
    }
    let abs_err = (f64::from(r) - f64::from(c)).abs();
    if !abs_err.is_finite() || abs_err > bound.max_abs_err {
        return Err(LowerError::AbsErrExceeded {
            index,
            observed: abs_err,
            bound: bound.max_abs_err,
        });
    }
    Ok((abs_err, ulp))
}

fn check_slice_header(
    expected: usize,
    actual: usize,
    bound: &AxiomBound,
) -> Result<(), LowerError> {
    bound.validate()?;
    if expected != actual {
        return Err(LowerError::LengthMismatch { expected, actual });
    }
    if expected == 0 {
        return Err(LowerError::EmptyOutput);
    }
    Ok(())
}

/// Verifies `candidate` against `reference` (`f64` slices) under `bound`.
#[must_use]
pub fn verify_f64(reference: &[f64], candidate: &[f64], bound: &AxiomBound) -> NumericVerdict {
    if let Err(e) = check_slice_header(reference.len(), candidate.len(), bound) {
        return NumericVerdict::Fail(e);
    }
    let mut worst_abs_err = 0.0_f64;
    let mut worst_ulp = 0_u32;
    for (index, (&r, &c)) in reference.iter().zip(candidate.iter()).enumerate() {
        match check_element_f64(index, r, c, bound) {
            Ok((abs_err, ulp)) => {
                worst_abs_err = worst_abs_err.max(abs_err);
                worst_ulp = worst_ulp.max(ulp);
            }
            Err(e) => return NumericVerdict::Fail(e),
        }
    }
    NumericVerdict::Pass {
        max_abs_err: worst_abs_err,
        max_ulp: worst_ulp,
    }
}

/// Verifies `candidate` against `reference` (`f32` slices) under `bound`.
#[must_use]
pub fn verify_f32(reference: &[f32], candidate: &[f32], bound: &AxiomBound) -> NumericVerdict {
    if let Err(e) = check_slice_header(reference.len(), candidate.len(), bound) {
        return NumericVerdict::Fail(e);
    }
    let mut worst_abs_err = 0.0_f64;
    let mut worst_ulp = 0_u32;
    for (index, (&r, &c)) in reference.iter().zip(candidate.iter()).enumerate() {
        match check_element_f32(index, r, c, bound) {
            Ok((abs_err, ulp)) => {
                worst_abs_err = worst_abs_err.max(abs_err);
                worst_ulp = worst_ulp.max(ulp);
            }
            Err(e) => return NumericVerdict::Fail(e),
        }
    }
    NumericVerdict::Pass {
        max_abs_err: worst_abs_err,
        max_ulp: worst_ulp,
    }
}
