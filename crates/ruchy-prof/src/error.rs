//! Typed errors for WASM indexing and live call-trace profiling.

use std::fmt;

/// Error returned by WASM binary indexing or trace aggregation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfError {
    /// Missing `\0asm` magic bytes.
    BadMagic,
    /// Unsupported WASM binary version (expected version 1).
    UnsupportedVersion(u32),
    /// Input ended unexpectedly while decoding a field.
    Truncated { context: &'static str },
    /// Unsigned LEB128 exceeded byte limit or overflowed target integer width.
    InvalidLeb128 { context: &'static str },
    /// Declared section payload extends past end of module bytes.
    SectionOutOfBounds {
        section_id: u8,
        declared: usize,
        remaining: usize,
    },
    /// Unconsumed trailing bytes inside a structured section payload.
    TrailingSectionBytes { section_id: u8, remaining: usize },
    /// Unknown WASM section ID (> 13).
    InvalidSectionId(u8),
    /// Duplicate or out-of-order non-custom WASM section.
    OutOfOrderSection { prev: u8, got: u8 },
    /// Function section count does not match Code section body count.
    FuncCodeCountMismatch { declared: usize, bodies: usize },
    /// Invalid UTF-8 in a WASM identifier or custom section name.
    InvalidUtf8 { context: &'static str },
    /// Unknown import descriptor tag.
    InvalidImportKind(u8),
    /// Unknown limits flag byte.
    InvalidLimitFlag(u8),
    /// Unknown export descriptor tag.
    InvalidExportKind(u8),
    /// Trace event tick moved backwards.
    NonMonotonicTick { prev: u64, got: u64 },
    /// Exit event did not match the active call frame.
    MismatchedExit { expected: Option<u32>, got: u32 },
    /// Trace ended with unclosed call frames on the stack.
    UnclosedFrames { depth: usize },
    /// Call stack exceeded configured maximum depth.
    StackDepthExceeded { max: usize },
    /// Counter or tick accumulator overflowed `u64`.
    TickOverflow,
}

impl fmt::Display for ProfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadMagic => write!(f, "invalid WASM magic (expected \\0asm)"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported WASM version {v} (expected 1)"),
            Self::Truncated { context } => {
                write!(f, "truncated WASM input while reading {context}")
            }
            Self::InvalidLeb128 { context } => {
                write!(f, "invalid or overlong LEB128 in {context}")
            }
            Self::SectionOutOfBounds {
                section_id,
                declared,
                remaining,
            } => write!(
                f,
                "section {section_id} declares {declared} bytes, only {remaining} remain"
            ),
            Self::TrailingSectionBytes {
                section_id,
                remaining,
            } => write!(f, "section {section_id} has {remaining} trailing bytes"),
            Self::InvalidSectionId(id) => write!(f, "unknown WASM section id {id}"),
            Self::OutOfOrderSection { prev, got } => {
                write!(f, "duplicate or out-of-order section {got} after {prev}")
            }
            Self::FuncCodeCountMismatch { declared, bodies } => {
                write!(
                    f,
                    "function count ({declared}) != code body count ({bodies})"
                )
            }
            Self::InvalidUtf8 { context } => write!(f, "invalid UTF-8 in {context}"),
            Self::InvalidImportKind(k) => write!(f, "invalid import kind 0x{k:02x}"),
            Self::InvalidLimitFlag(fl) => write!(f, "invalid limit flag 0x{fl:02x}"),
            Self::InvalidExportKind(k) => write!(f, "invalid export kind 0x{k:02x}"),
            Self::NonMonotonicTick { prev, got } => {
                write!(f, "non-monotonic tick: got {got} after {prev}")
            }
            Self::MismatchedExit { expected, got } => match expected {
                Some(exp) => write!(f, "mismatched exit: expected func {exp}, got {got}"),
                None => write!(f, "unexpected exit for func {got} on empty call stack"),
            },
            Self::UnclosedFrames { depth } => {
                write!(f, "trace ended with {depth} unclosed call frame(s)")
            }
            Self::StackDepthExceeded { max } => {
                write!(f, "call stack exceeded maximum depth {max}")
            }
            Self::TickOverflow => write!(f, "tick or call counter overflowed u64"),
        }
    }
}

impl std::error::Error for ProfError {}
