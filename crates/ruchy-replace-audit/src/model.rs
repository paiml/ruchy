//! Data model, error types, and safety caps for `ruchy-replace-audit`.

use std::fmt;

/// Maximum Rust source size accepted by `audit_rust_source` (1 MiB).
pub const MAX_SOURCE_BYTES: usize = 1024 * 1024;
/// Maximum number of functions audited per source file.
pub const MAX_FUNCTIONS: usize = 2048;
/// Maximum rendered report size in bytes (4 MiB).
pub const MAX_REPORT_BYTES: usize = 4 * 1024 * 1024;

/// Static blocker preventing immediate `ruchy replace` adoption for a Rust function.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BlockerKind {
    /// Function signature takes a mutable reference / `&mut [T]` parameter.
    MutSliceParam,
    /// Function header or body uses `unsafe`.
    UnsafeBlock,
    /// Function declares non-lifetime generic type parameters or a `where` clause.
    GenericTypeParam,
    /// Function references heap-allocating standard collection/pointer types.
    AllocatingType,
    /// Function uses `to_bits` or `from_bits` float bit-casting.
    FloatBitCast,
    /// Function is declared `async fn`.
    AsyncFn,
    /// Function invokes a Rust macro (`ident!`).
    MacroInvocation,
    /// Function uses unsupported control flow or dynamic dispatch (`.await`, `dyn`).
    UnsupportedControlFlow,
}

impl BlockerKind {
    /// Canonical lowercase snake_case tag for machine-readable reports.
    pub const fn tag(self) -> &'static str {
        match self {
            Self::MutSliceParam => "mut_slice_param",
            Self::UnsafeBlock => "unsafe_block",
            Self::GenericTypeParam => "generic_type_param",
            Self::AllocatingType => "allocating_type",
            Self::FloatBitCast => "float_bit_cast",
            Self::AsyncFn => "async_fn",
            Self::MacroInvocation => "macro_invocation",
            Self::UnsupportedControlFlow => "unsupported_control_flow",
        }
    }

    /// Short human-readable explanation of why this construct blocks `ruchy replace`.
    pub const fn explanation(self) -> &'static str {
        match self {
            Self::MutSliceParam => "mutable reference or &mut [T] parameter is not yet supported",
            Self::UnsafeBlock => "unsafe code requires manual proof outside safe ruchy replace",
            Self::GenericTypeParam => "generic type parameters and where clauses are not supported",
            Self::AllocatingType => "heap-allocating container types are outside scalar/slice IR",
            Self::FloatBitCast => "to_bits/from_bits float bit-casting is not exposed in Ruchy",
            Self::AsyncFn => "async functions are outside pure synchronous kernel replacement",
            Self::MacroInvocation => "Rust macro invocations cannot be lowered directly",
            Self::UnsupportedControlFlow => {
                "async .await or dyn trait dispatch is outside pure kernel control flow"
            }
        }
    }
}

/// Expressibility verdict for a single audited Rust function.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AuditVerdict {
    /// No static blockers detected; candidate for profiling and `ruchy replace`.
    ExpressibleNow,
    /// One or more static blockers detected (sorted and deduplicated).
    Blocked(Vec<BlockerKind>),
}

/// Audit record for one Rust function definition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FnAuditRecord {
    /// Function identifier.
    pub name: String,
    /// 1-based starting line number of the `fn` keyword.
    pub line: usize,
    /// Static expressibility verdict.
    pub verdict: AuditVerdict,
    /// Byte span from `fn` through closing `}` of the function body.
    pub byte_len: usize,
}

/// Crate-level expressibility audit summary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CrateAuditReport {
    /// Audited crate or module label.
    pub crate_name: String,
    /// Per-function audit records in source order.
    pub functions: Vec<FnAuditRecord>,
    /// Number of functions classified as `ExpressibleNow`.
    pub expressible_count: usize,
    /// Number of functions classified as `Blocked`.
    pub blocked_count: usize,
}

impl FnAuditRecord {
    fn validate(&self) -> Result<(), AuditError> {
        if self.name.trim().is_empty() {
            return Err(AuditError::InvalidReport("function name must not be empty"));
        }
        if self.line == 0 {
            return Err(AuditError::InvalidReport("function line must be >= 1"));
        }
        if self.byte_len == 0 {
            return Err(AuditError::InvalidReport("function byte_len must be > 0"));
        }
        if let AuditVerdict::Blocked(list) = &self.verdict {
            if list.is_empty() {
                return Err(AuditError::InvalidReport(
                    "blocked verdict must list at least one blocker",
                ));
            }
            if !list.windows(2).all(|w| w[0] < w[1]) {
                return Err(AuditError::InvalidReport(
                    "blockers must be strictly sorted and deduplicated",
                ));
            }
        }
        Ok(())
    }
}

impl CrateAuditReport {
    /// Validate report invariants before rendering or downstream consumption.
    pub fn validate(&self) -> Result<(), AuditError> {
        if self.crate_name.trim().is_empty() {
            return Err(AuditError::EmptyCrateName);
        }
        let mut expressible = 0usize;
        let mut blocked = 0usize;
        for func in &self.functions {
            func.validate()?;
            match func.verdict {
                AuditVerdict::ExpressibleNow => expressible += 1,
                AuditVerdict::Blocked(_) => blocked += 1,
            }
        }
        if expressible != self.expressible_count || blocked != self.blocked_count {
            return Err(AuditError::InvalidReport(
                "expressible_count/blocked_count do not match functions",
            ));
        }
        Ok(())
    }
}

/// Typed error returned by source auditing or report rendering.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AuditError {
    /// Crate name is empty or whitespace-only.
    EmptyCrateName,
    /// Input source exceeds `MAX_SOURCE_BYTES`.
    SourceTooLarge {
        /// Actual byte length.
        len: usize,
        /// Configured cap.
        max: usize,
    },
    /// Function count exceeds `MAX_FUNCTIONS`.
    TooManyFunctions {
        /// Configured cap.
        max: usize,
    },
    /// Rendered report exceeds `MAX_REPORT_BYTES`.
    ReportTooLarge {
        /// Configured cap.
        max: usize,
    },
    /// Report failed structural validation before rendering.
    InvalidReport(&'static str),
}

impl fmt::Display for AuditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyCrateName => write!(f, "crate name must not be empty"),
            Self::SourceTooLarge { len, max } => {
                write!(f, "source size {len} bytes exceeds cap {max}")
            }
            Self::TooManyFunctions { max } => {
                write!(f, "function count exceeds cap {max}")
            }
            Self::ReportTooLarge { max } => {
                write!(f, "rendered report exceeds cap {max} bytes")
            }
            Self::InvalidReport(reason) => write!(f, "invalid audit report: {reason}"),
        }
    }
}

impl std::error::Error for AuditError {}
