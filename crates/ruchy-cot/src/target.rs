use core::fmt;
use core::str::FromStr;

use crate::error::CotError;

/// Hardware target profile for multi-target kernel optimization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TargetProfile {
    Aarch64X925Sve2,
    Aarch64A78aeNeon,
    X86_64Zen4Avx512,
    X86_64ClxAvx512,
    X86_64RplAvx2,
    PtxSm89,
    Wasm32Simd128,
}

impl TargetProfile {
    /// All supported target profiles in canonical order.
    pub const ALL: &'static [Self] = &[
        Self::Aarch64X925Sve2,
        Self::Aarch64A78aeNeon,
        Self::X86_64Zen4Avx512,
        Self::X86_64ClxAvx512,
        Self::X86_64RplAvx2,
        Self::PtxSm89,
        Self::Wasm32Simd128,
    ];

    /// Canonical wire name of the target profile.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Aarch64X925Sve2 => "aarch64-x925-sve2",
            Self::Aarch64A78aeNeon => "aarch64-a78ae-neon",
            Self::X86_64Zen4Avx512 => "x86_64-zen4-avx512",
            Self::X86_64ClxAvx512 => "x86_64-clx-avx512",
            Self::X86_64RplAvx2 => "x86_64-rpl-avx2",
            Self::PtxSm89 => "ptx-sm89",
            Self::Wasm32Simd128 => "wasm32-simd128",
        }
    }

    /// Formats the canonical `[TARGET <profile>]` header line.
    #[must_use]
    pub fn format_header(self) -> String {
        format!("[TARGET {}]", self.as_str())
    }

    /// Strictly parses a `[TARGET <profile>]` header line.
    ///
    /// Rejects leading/trailing whitespace, extra tokens, control characters,
    /// and unknown target profiles.
    pub fn parse_header(line: &str) -> Result<Self, CotError> {
        for (idx, ch) in line.char_indices() {
            if ch.is_control() || matches!(ch, '\u{2028}' | '\u{2029}') {
                return Err(CotError::ControlChar {
                    byte_offset: idx,
                    code: ch as u32,
                });
            }
        }
        let Some(inner) = line
            .strip_prefix("[TARGET ")
            .and_then(|s| s.strip_suffix(']'))
        else {
            return Err(CotError::MalformedTargetHeader(line.to_owned()));
        };
        if inner.is_empty() || inner.contains(char::is_whitespace) {
            return Err(CotError::MalformedTargetHeader(line.to_owned()));
        }
        inner.parse()
    }
}

impl fmt::Display for TargetProfile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for TargetProfile {
    type Err = CotError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "aarch64-x925-sve2" => Ok(Self::Aarch64X925Sve2),
            "aarch64-a78ae-neon" => Ok(Self::Aarch64A78aeNeon),
            "x86_64-zen4-avx512" => Ok(Self::X86_64Zen4Avx512),
            "x86_64-clx-avx512" => Ok(Self::X86_64ClxAvx512),
            "x86_64-rpl-avx2" => Ok(Self::X86_64RplAvx2),
            "ptx-sm89" => Ok(Self::PtxSm89),
            "wasm32-simd128" => Ok(Self::Wasm32Simd128),
            _ => Err(CotError::UnknownTargetProfile(s.to_owned())),
        }
    }
}
