//! Declarative single-source kernel specification and strict validator.

use std::fmt;

/// The mathematical kernel family described by a [`KernelSpec`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KernelKind {
    /// `f32` inner product `sum_i a[i] * b[i]`.
    DotF32,
    /// Row-major `f32` matrix-vector product `y[r] = sum_c a[r * cols + c] * x[c]`.
    MatVecF32,
    /// Row-major `f32` tiled matrix multiply `C[m x n] = A[m x k] * B[k x n]`.
    MatMulTileF32 {
        /// Output rows per tile (`1..=128`).
        tile_m: u32,
        /// Output columns per tile (`1..=128`).
        tile_n: u32,
        /// Reduction tile depth (`1..=128`, must be a multiple of `lanes`).
        tile_k: u32,
    },
}

impl KernelKind {
    /// Canonical lowercase identifier for schedule signatures.
    pub fn tag(self) -> String {
        match self {
            KernelKind::DotF32 => "dot_f32".to_string(),
            KernelKind::MatVecF32 => "matvec_f32".to_string(),
            KernelKind::MatMulTileF32 {
                tile_m,
                tile_n,
                tile_k,
            } => format!("matmul_tile_f32({tile_m}x{tile_n}x{tile_k})"),
        }
    }
}

/// CPU instruction-set target for std-only Rust emission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CpuTarget {
    /// Portable scalar (`1` lane).
    Scalar,
    /// ARM NEON (`4` f32 lanes).
    Neon,
    /// x86-64 AVX2 (`8` f32 lanes).
    Avx2,
    /// x86-64 AVX-512 (`16` f32 lanes).
    Avx512,
}

impl CpuTarget {
    /// All supported CPU targets in ascending lane-width order.
    pub const ALL: [CpuTarget; 4] = [
        CpuTarget::Scalar,
        CpuTarget::Neon,
        CpuTarget::Avx2,
        CpuTarget::Avx512,
    ];

    /// Native `f32` lane width for this target.
    pub const fn lanes(self) -> u32 {
        match self {
            CpuTarget::Scalar => 1,
            CpuTarget::Neon => 4,
            CpuTarget::Avx2 => 8,
            CpuTarget::Avx512 => 16,
        }
    }

    /// Canonical target name.
    pub const fn name(self) -> &'static str {
        match self {
            CpuTarget::Scalar => "scalar",
            CpuTarget::Neon => "neon",
            CpuTarget::Avx2 => "avx2",
            CpuTarget::Avx512 => "avx512",
        }
    }
}

/// Deterministic floating-point summation order across lanes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SumOrder {
    /// Accumulate `lanes` independent lane sums, fold `0..lanes` left-to-right, then add tail.
    LaneBlocked,
    /// Accumulate `lanes` independent lane sums, reduce via binary tree, then add tail.
    Tree,
    /// Pairwise-reduce each `lanes`-wide chunk before adding to a scalar accumulator, then add tail.
    Pairwise,
}

impl SumOrder {
    /// Canonical lowercase name for schedule signatures.
    pub const fn name(self) -> &'static str {
        match self {
            SumOrder::LaneBlocked => "lane_blocked",
            SumOrder::Tree => "tree",
            SumOrder::Pairwise => "pairwise",
        }
    }
}

/// Multiply-add rounding policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FmaPolicy {
    /// Single rounding: `a.mul_add(b, acc)` on CPU, `fma.rn.f32` on PTX.
    Fused,
    /// Separate multiply then add: `acc + (a * b)` on CPU, `mul.rn.f32` + `add.rn.f32` on PTX.
    Separate,
}

impl FmaPolicy {
    /// Canonical lowercase name for schedule signatures.
    pub const fn name(self) -> &'static str {
        match self {
            FmaPolicy::Fused => "fused",
            FmaPolicy::Separate => "separate",
        }
    }
}

/// Single-source kernel specification shared across CPU Rust, PTX builder Rust,
/// and the bit-exact reference evaluator.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KernelSpec {
    /// Rust / PTX kernel identifier.
    pub name: String,
    /// Mathematical operation family.
    pub kind: KernelKind,
    /// Explicit SIMD lane width (`1`, `4`, `8`, or `16`).
    pub lanes: u32,
    /// Loop unroll factor (`1`, `2`, `4`, or `8`).
    pub unroll: u32,
    /// Summation reduction order.
    pub sum_order: SumOrder,
    /// Fused vs separate multiply-add rounding policy.
    pub fma: FmaPolicy,
}

/// Validation or evaluation error for [`KernelSpec`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpecError {
    /// Kernel name is empty.
    EmptyName,
    /// Kernel name is not a valid ASCII Rust identifier or is a reserved keyword.
    InvalidIdentifier(String),
    /// Lane width is not in `{1, 4, 8, 16}`.
    InvalidLanes(u32),
    /// Unroll factor is not in `{1, 2, 4, 8}`.
    InvalidUnroll(u32),
    /// Tile dimensions are zero, oversized, or incompatible with `lanes`.
    InvalidTile {
        tile_m: u32,
        tile_n: u32,
        tile_k: u32,
        reason: &'static str,
    },
    /// CPU target lane width does not match `spec.lanes`.
    TargetLaneMismatch { target: CpuTarget, spec_lanes: u32 },
    /// Input slice lengths do not match the declared kernel dimensions.
    DimensionMismatch(String),
}

impl fmt::Display for SpecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SpecError::EmptyName => write!(f, "kernel name must not be empty"),
            SpecError::InvalidIdentifier(name) => {
                write!(f, "invalid kernel identifier `{name}`")
            }
            SpecError::InvalidLanes(n) => {
                write!(f, "invalid lane width {n}: expected 1, 4, 8, or 16")
            }
            SpecError::InvalidUnroll(n) => {
                write!(f, "invalid unroll factor {n}: expected 1, 2, 4, or 8")
            }
            SpecError::InvalidTile {
                tile_m,
                tile_n,
                tile_k,
                reason,
            } => write!(f, "invalid tile ({tile_m}x{tile_n}x{tile_k}): {reason}"),
            SpecError::TargetLaneMismatch { target, spec_lanes } => write!(
                f,
                "CPU target `{}` requires {} lanes, but spec declares {spec_lanes}",
                target.name(),
                target.lanes()
            ),
            SpecError::DimensionMismatch(msg) => write!(f, "dimension mismatch: {msg}"),
        }
    }
}

impl std::error::Error for SpecError {}

const RUST_KEYWORDS: &[&str] = &[
    "_", "abstract", "as", "async", "await", "become", "box", "break", "const", "continue",
    "crate", "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if",
    "impl", "in", "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub",
    "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "try", "type",
    "typeof", "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
];

const PTX_KEYWORDS: &[&str] = &[
    "abs",
    "add",
    "address_size",
    "align",
    "and",
    "atom",
    "b32",
    "b64",
    "bar",
    "bra",
    "call",
    "const",
    "cos",
    "cvt",
    "cvta",
    "div",
    "entry",
    "ex2",
    "exit",
    "extern",
    "f32",
    "f64",
    "file",
    "fma",
    "func",
    "global",
    "ld",
    "lg2",
    "loc",
    "local",
    "mad",
    "max",
    "membar",
    "min",
    "mov",
    "mul",
    "neg",
    "not",
    "or",
    "param",
    "pragma",
    "pred",
    "rcp",
    "reg",
    "rem",
    "ret",
    "rsqrt",
    "s32",
    "s64",
    "section",
    "selp",
    "setp",
    "shared",
    "shl",
    "shr",
    "sin",
    "sqrt",
    "st",
    "sub",
    "target",
    "trap",
    "u32",
    "u64",
    "version",
    "visible",
    "weak",
    "xor",
];

fn is_valid_ident(s: &str) -> bool {
    if s.is_empty() || s.len() > 64 || RUST_KEYWORDS.contains(&s) || PTX_KEYWORDS.contains(&s) {
        return false;
    }
    let mut bytes = s.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == b'_') {
        return false;
    }
    bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn validate_tile(tile_m: u32, tile_n: u32, tile_k: u32, lanes: u32) -> Result<(), SpecError> {
    let err = |reason: &'static str| SpecError::InvalidTile {
        tile_m,
        tile_n,
        tile_k,
        reason,
    };
    if tile_m == 0 || tile_n == 0 || tile_k == 0 {
        return Err(err("tile dimensions must be non-zero"));
    }
    if tile_m > 128 || tile_n > 128 || tile_k > 128 {
        return Err(err("tile dimensions must not exceed 128"));
    }
    if tile_m.saturating_mul(tile_n) > 1024 {
        return Err(err("tile_m * tile_n must not exceed 1024"));
    }
    if !tile_k.is_multiple_of(lanes) {
        return Err(err("tile_k must be a multiple of lanes"));
    }
    Ok(())
}

impl KernelSpec {
    /// Strict validation of identifier, lane width, unroll factor, and tile bounds.
    pub fn validate(&self) -> Result<(), SpecError> {
        if self.name.is_empty() {
            return Err(SpecError::EmptyName);
        }
        if !is_valid_ident(&self.name) {
            return Err(SpecError::InvalidIdentifier(self.name.clone()));
        }
        if !matches!(self.lanes, 1 | 4 | 8 | 16) {
            return Err(SpecError::InvalidLanes(self.lanes));
        }
        if !matches!(self.unroll, 1 | 2 | 4 | 8) {
            return Err(SpecError::InvalidUnroll(self.unroll));
        }
        if let KernelKind::MatMulTileF32 {
            tile_m,
            tile_n,
            tile_k,
        } = self.kind
        {
            validate_tile(tile_m, tile_n, tile_k, self.lanes)?;
        }
        Ok(())
    }

    /// Validate both the spec and compatibility with `target`'s lane width.
    pub fn validate_for_cpu(&self, target: CpuTarget) -> Result<(), SpecError> {
        self.validate()?;
        if self.lanes != target.lanes() {
            return Err(SpecError::TargetLaneMismatch {
                target,
                spec_lanes: self.lanes,
            });
        }
        Ok(())
    }

    /// Deterministic canonical schedule signature for pinning summation order.
    pub fn schedule_signature(&self) -> String {
        format!(
            "{}/lanes={}/unroll={}/order={}/fma={}",
            self.kind.tag(),
            self.lanes,
            self.unroll,
            self.sum_order.name(),
            self.fma.name()
        )
    }
}
