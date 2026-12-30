use core::fmt;
use core::str::FromStr;

use crate::error::CotError;

/// Minimum allowed `jam` unroll/jam factor.
pub const MIN_JAM_FACTOR: u32 = 2;
/// Maximum allowed `jam` unroll/jam factor.
pub const MAX_JAM_FACTOR: u32 = 64;

/// A validated kernel rewrite action emitted by a structured CoT turn.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum RewriteAction {
    Jam {
        fn_name: String,
        loop_idx: usize,
        factor: u32,
    },
    Fuse {
        fn_name: String,
        loop_a: usize,
        loop_b: usize,
    },
    Inline {
        fn_name: String,
        callee: String,
    },
    Lower {
        fn_name: String,
        loop_idx: usize,
        kernel: String,
    },
    Done,
}

impl RewriteAction {
    /// Validates all invariants of a constructed `RewriteAction`.
    pub fn validate(&self) -> Result<(), CotError> {
        match self {
            Self::Jam {
                fn_name,
                loop_idx: _,
                factor,
            } => {
                validate_ident("fn_name", fn_name)?;
                if !is_valid_jam_factor(*factor) {
                    return Err(CotError::InvalidJamFactor(factor.to_string()));
                }
                Ok(())
            }
            Self::Fuse {
                fn_name,
                loop_a,
                loop_b,
            } => {
                validate_ident("fn_name", fn_name)?;
                if loop_a == loop_b {
                    return Err(CotError::SelfFuse {
                        fn_name: fn_name.clone(),
                        loop_idx: *loop_a,
                    });
                }
                Ok(())
            }
            Self::Inline { fn_name, callee } => {
                validate_ident("fn_name", fn_name)?;
                validate_ident("callee", callee)?;
                Ok(())
            }
            Self::Lower {
                fn_name,
                loop_idx: _,
                kernel,
            } => {
                validate_ident("fn_name", fn_name)?;
                validate_kernel_name(kernel)?;
                Ok(())
            }
            Self::Done => Ok(()),
        }
    }

    /// Returns true if two actions represent the same rewrite step
    /// (including symmetric `Fuse` loop order).
    #[must_use]
    pub fn is_equivalent(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::Fuse {
                    fn_name: f1,
                    loop_a: a1,
                    loop_b: b1,
                },
                Self::Fuse {
                    fn_name: f2,
                    loop_a: a2,
                    loop_b: b2,
                },
            ) => f1 == f2 && ((a1 == a2 && b1 == b2) || (a1 == b2 && b1 == a2)),
            _ => self == other,
        }
    }
}

/// Returns true iff `factor` is a power of two within `2..=64`.
#[must_use]
pub const fn is_valid_jam_factor(factor: u32) -> bool {
    factor >= MIN_JAM_FACTOR && factor <= MAX_JAM_FACTOR && factor.is_power_of_two()
}

/// Validates a strict ASCII identifier (`[A-Za-z_][A-Za-z0-9_]*`).
pub fn validate_ident(field: &'static str, value: &str) -> Result<(), CotError> {
    let bytes = value.as_bytes();
    let Some(&first) = bytes.first() else {
        return Err(CotError::InvalidIdentifier {
            field,
            value: value.to_owned(),
        });
    };
    if !(first.is_ascii_alphabetic() || first == b'_') {
        return Err(CotError::InvalidIdentifier {
            field,
            value: value.to_owned(),
        });
    }
    if !bytes
        .iter()
        .all(|&b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err(CotError::InvalidIdentifier {
            field,
            value: value.to_owned(),
        });
    }
    Ok(())
}

/// Validates a non-empty kernel identifier (`[A-Za-z_][A-Za-z0-9_.-]*`).
pub fn validate_kernel_name(value: &str) -> Result<(), CotError> {
    let bytes = value.as_bytes();
    let Some(&first) = bytes.first() else {
        return Err(CotError::InvalidIdentifier {
            field: "kernel",
            value: value.to_owned(),
        });
    };
    if !(first.is_ascii_alphabetic() || first == b'_') {
        return Err(CotError::InvalidIdentifier {
            field: "kernel",
            value: value.to_owned(),
        });
    }
    if !bytes
        .iter()
        .all(|&b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
    {
        return Err(CotError::InvalidIdentifier {
            field: "kernel",
            value: value.to_owned(),
        });
    }
    Ok(())
}

fn parse_loop_idx(tok: &str) -> Result<usize, CotError> {
    if tok.is_empty() || !tok.bytes().all(|b| b.is_ascii_digit()) {
        return Err(CotError::InvalidLoopIndex(tok.to_owned()));
    }
    if tok.len() > 1 && tok.starts_with('0') {
        return Err(CotError::InvalidLoopIndex(tok.to_owned()));
    }
    tok.parse::<usize>()
        .map_err(|_| CotError::InvalidLoopIndex(tok.to_owned()))
}

fn parse_jam_factor(tok: &str) -> Result<u32, CotError> {
    if tok.is_empty() || !tok.bytes().all(|b| b.is_ascii_digit()) {
        return Err(CotError::InvalidJamFactor(tok.to_owned()));
    }
    if tok.len() > 1 && tok.starts_with('0') {
        return Err(CotError::InvalidJamFactor(tok.to_owned()));
    }
    let factor = tok
        .parse::<u32>()
        .map_err(|_| CotError::InvalidJamFactor(tok.to_owned()))?;
    if !is_valid_jam_factor(factor) {
        return Err(CotError::InvalidJamFactor(tok.to_owned()));
    }
    Ok(factor)
}

impl fmt::Display for RewriteAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Jam {
                fn_name,
                loop_idx,
                factor,
            } => write!(f, "jam {fn_name} {loop_idx} {factor}"),
            Self::Fuse {
                fn_name,
                loop_a,
                loop_b,
            } => write!(f, "fuse {fn_name} {loop_a} {loop_b}"),
            Self::Inline { fn_name, callee } => write!(f, "inline {fn_name} {callee}"),
            Self::Lower {
                fn_name,
                loop_idx,
                kernel,
            } => write!(f, "lower {fn_name} {loop_idx} {kernel}"),
            Self::Done => f.write_str("done"),
        }
    }
}

impl FromStr for RewriteAction {
    type Err = CotError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        for (idx, ch) in s.char_indices() {
            if ch.is_control() || matches!(ch, '\u{2028}' | '\u{2029}') {
                return Err(CotError::ControlChar {
                    byte_offset: idx,
                    code: ch as u32,
                });
            }
        }
        let trimmed = s.trim_matches(' ');
        if trimmed.is_empty() {
            return Err(CotError::EmptyAction);
        }
        // Reject non-ASCII whitespace or multiple consecutive spaces.
        if trimmed.contains("  ") || trimmed.chars().any(|c| c.is_whitespace() && c != ' ') {
            return Err(CotError::InvalidActionSyntax(s.to_owned()));
        }
        let parts: Vec<&str> = trimmed.split(' ').collect();
        let action = match parts.as_slice() {
            ["jam", fn_name, loop_idx, factor] => Self::Jam {
                fn_name: (*fn_name).to_owned(),
                loop_idx: parse_loop_idx(loop_idx)?,
                factor: parse_jam_factor(factor)?,
            },
            ["fuse", fn_name, loop_a, loop_b] => Self::Fuse {
                fn_name: (*fn_name).to_owned(),
                loop_a: parse_loop_idx(loop_a)?,
                loop_b: parse_loop_idx(loop_b)?,
            },
            ["inline", fn_name, callee] => Self::Inline {
                fn_name: (*fn_name).to_owned(),
                callee: (*callee).to_owned(),
            },
            ["lower", fn_name, loop_idx, kernel] => Self::Lower {
                fn_name: (*fn_name).to_owned(),
                loop_idx: parse_loop_idx(loop_idx)?,
                kernel: (*kernel).to_owned(),
            },
            ["done"] => Self::Done,
            _ => return Err(CotError::InvalidActionSyntax(s.to_owned())),
        };
        action.validate()?;
        Ok(action)
    }
}
