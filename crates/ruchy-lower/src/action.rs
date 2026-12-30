//! Terminal `lower` self-play action types, deterministic parser, and formatter.

use crate::error::LowerError;
use crate::numeric::AxiomBound;
use std::fmt;
use std::str::FromStr;

/// Maximum length in bytes for a function identifier in a `lower` action.
pub const MAX_IDENT_LEN: usize = 128;

/// Maximum permitted loop index in a `lower` action.
pub const MAX_LOOP_INDEX: usize = 1024;

/// Verified kernel targets reachable via the terminal `lower` self-play action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LowerTarget {
    DotF64,
    DotF32,
    AxpyF64,
    MatVecF32,
    MatMulF32,
    RmsNormF32,
    SoftmaxF32,
    RopeF32,
    SwiGluF32,
}

impl LowerTarget {
    /// All supported kernel lowering targets in canonical order.
    pub const ALL: [Self; 9] = [
        Self::DotF64,
        Self::DotF32,
        Self::AxpyF64,
        Self::MatVecF32,
        Self::MatMulF32,
        Self::RmsNormF32,
        Self::SoftmaxF32,
        Self::RopeF32,
        Self::SwiGluF32,
    ];

    /// Canonical snake_case identifier used in `lower` actions.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DotF64 => "dot_f64",
            Self::DotF32 => "dot_f32",
            Self::AxpyF64 => "axpy_f64",
            Self::MatVecF32 => "matvec_f32",
            Self::MatMulF32 => "matmul_f32",
            Self::RmsNormF32 => "rmsnorm_f32",
            Self::SoftmaxF32 => "softmax_f32",
            Self::RopeF32 => "rope_f32",
            Self::SwiGluF32 => "swiglu_f32",
        }
    }

    /// Returns `true` if this target operates on `f64` outputs, `false` for `f32`.
    #[must_use]
    pub const fn is_f64(self) -> bool {
        matches!(self, Self::DotF64 | Self::AxpyF64)
    }

    /// Returns `"f64"` or `"f32"` matching the target's output precision.
    #[must_use]
    pub const fn precision_name(self) -> &'static str {
        if self.is_f64() {
            "f64"
        } else {
            "f32"
        }
    }

    /// Default conservative Stage 2 `AxiomBound` for this kernel target.
    #[must_use]
    pub const fn default_axiom_bound(self) -> AxiomBound {
        match self {
            Self::DotF64 => AxiomBound {
                max_ulp: 8,
                max_abs_err: 1e-12,
                allow_non_finite: false,
            },
            Self::AxpyF64 => AxiomBound {
                max_ulp: 4,
                max_abs_err: 1e-13,
                allow_non_finite: false,
            },
            Self::DotF32 => AxiomBound {
                max_ulp: 8,
                max_abs_err: 1e-5,
                allow_non_finite: false,
            },
            Self::MatVecF32 => AxiomBound {
                max_ulp: 16,
                max_abs_err: 1e-4,
                allow_non_finite: false,
            },
            Self::MatMulF32 => AxiomBound {
                max_ulp: 32,
                max_abs_err: 1e-4,
                allow_non_finite: false,
            },
            Self::RmsNormF32 => AxiomBound {
                max_ulp: 16,
                max_abs_err: 1e-5,
                allow_non_finite: false,
            },
            Self::SoftmaxF32 => AxiomBound {
                max_ulp: 16,
                max_abs_err: 1e-5,
                allow_non_finite: false,
            },
            Self::RopeF32 => AxiomBound {
                max_ulp: 16,
                max_abs_err: 1e-5,
                allow_non_finite: false,
            },
            Self::SwiGluF32 => AxiomBound {
                max_ulp: 16,
                max_abs_err: 1e-5,
                allow_non_finite: false,
            },
        }
    }

    /// Parses a canonical target string into a `LowerTarget`.
    pub fn parse(raw: &str) -> Result<Self, LowerError> {
        match raw {
            "dot_f64" => Ok(Self::DotF64),
            "dot_f32" => Ok(Self::DotF32),
            "axpy_f64" => Ok(Self::AxpyF64),
            "matvec_f32" => Ok(Self::MatVecF32),
            "matmul_f32" => Ok(Self::MatMulF32),
            "rmsnorm_f32" => Ok(Self::RmsNormF32),
            "softmax_f32" => Ok(Self::SoftmaxF32),
            "rope_f32" => Ok(Self::RopeF32),
            "swiglu_f32" => Ok(Self::SwiGluF32),
            _ => Err(LowerError::UnknownTarget(raw.to_owned())),
        }
    }
}

impl fmt::Display for LowerTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for LowerTarget {
    type Err = LowerError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

/// Terminal self-play action: `lower <fn_name> <loop_index> <target>`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LowerAction {
    pub fn_name: String,
    pub loop_index: usize,
    pub target: LowerTarget,
}

impl LowerAction {
    /// Constructs a validated `LowerAction`.
    pub fn new(
        fn_name: impl Into<String>,
        loop_index: usize,
        target: LowerTarget,
    ) -> Result<Self, LowerError> {
        let action = Self {
            fn_name: fn_name.into(),
            loop_index,
            target,
        };
        action.validate()?;
        Ok(action)
    }

    /// Validates identifier syntax and loop index bounds.
    pub fn validate(&self) -> Result<(), LowerError> {
        validate_identifier(&self.fn_name)?;
        if self.loop_index > MAX_LOOP_INDEX {
            return Err(LowerError::InvalidLoopIndex(format!(
                "{} exceeds MAX_LOOP_INDEX ({MAX_LOOP_INDEX})",
                self.loop_index
            )));
        }
        Ok(())
    }
}

impl fmt::Display for LowerAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "lower {} {} {}",
            self.fn_name, self.loop_index, self.target
        )
    }
}

impl FromStr for LowerAction {
    type Err = LowerError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse_action(s)
    }
}

/// Validates a Ruchy function identifier: non-empty ASCII `[A-Za-z_][A-Za-z0-9_]*`,
/// at most `MAX_IDENT_LEN` bytes.
pub(crate) fn validate_identifier(name: &str) -> Result<(), LowerError> {
    if name.is_empty() || name.len() > MAX_IDENT_LEN {
        return Err(LowerError::InvalidIdentifier(name.to_owned()));
    }
    let bytes = name.as_bytes();
    if !(bytes[0].is_ascii_alphabetic() || bytes[0] == b'_') {
        return Err(LowerError::InvalidIdentifier(name.to_owned()));
    }
    if !bytes
        .iter()
        .all(|&b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err(LowerError::InvalidIdentifier(name.to_owned()));
    }
    Ok(())
}

/// Deterministically parses a canonical `lower <fn_name> <loop_index> <target>`
/// action string.
///
/// Rejects leading/trailing whitespace, non-single-space delimiters, non-canonical
/// loop indices (such as leading zeros `"01"` or signs `"+0"`), invalid identifiers,
/// out-of-bounds loop indices, and unknown targets.
pub fn parse_action(input: &str) -> Result<LowerAction, LowerError> {
    if input.is_empty() {
        return Err(LowerError::MalformedAction(
            "empty action string".to_owned(),
        ));
    }
    if input.bytes().any(|b| b.is_ascii_control() || b == b'\t') {
        return Err(LowerError::MalformedAction(
            "action contains control or tab characters".to_owned(),
        ));
    }
    let mut parts = input.split(' ');
    let Some(verb) = parts.next() else {
        return Err(LowerError::MalformedAction("missing verb".to_owned()));
    };
    if verb != "lower" {
        return Err(LowerError::MalformedAction(format!(
            "expected verb \"lower\", got {verb:?}"
        )));
    }
    let Some(fn_name) = parts.next() else {
        return Err(LowerError::MalformedAction(
            "missing function name".to_owned(),
        ));
    };
    let Some(loop_raw) = parts.next() else {
        return Err(LowerError::MalformedAction("missing loop index".to_owned()));
    };
    let Some(target_raw) = parts.next() else {
        return Err(LowerError::MalformedAction("missing target".to_owned()));
    };
    if parts.next().is_some() {
        return Err(LowerError::MalformedAction(
            "unexpected extra tokens or whitespace".to_owned(),
        ));
    }

    validate_identifier(fn_name)?;

    if loop_raw.is_empty()
        || !loop_raw.bytes().all(|b| b.is_ascii_digit())
        || (loop_raw.len() > 1 && loop_raw.starts_with('0'))
    {
        return Err(LowerError::InvalidLoopIndex(loop_raw.to_owned()));
    }
    let loop_index = loop_raw
        .parse::<usize>()
        .map_err(|_| LowerError::InvalidLoopIndex(loop_raw.to_owned()))?;
    if loop_index > MAX_LOOP_INDEX {
        return Err(LowerError::InvalidLoopIndex(format!(
            "{loop_index} exceeds MAX_LOOP_INDEX ({MAX_LOOP_INDEX})"
        )));
    }

    let target = LowerTarget::parse(target_raw)?;

    Ok(LowerAction {
        fn_name: fn_name.to_owned(),
        loop_index,
        target,
    })
}
