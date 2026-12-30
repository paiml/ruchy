//! 9-effect `u16` bitset matching `ProvableContractsCore.ZeroDep.RuchyEffect`.

use std::fmt;

/// Effect bitset for embedded Ruchy execution slots and host functions.
///
/// Matches the 9 canonical effects: `pure` (0), `read`, `change`, `io`,
/// `exec`, `mcp`, `shacl`, `compute`, and `lm`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EffectSet(u16);

impl EffectSet {
    pub const PURE: EffectSet = EffectSet(0);
    pub const READ: EffectSet = EffectSet(1 << 0);
    pub const CHANGE: EffectSet = EffectSet(1 << 1);
    pub const IO: EffectSet = EffectSet(1 << 2);
    pub const EXEC: EffectSet = EffectSet(1 << 3);
    pub const MCP: EffectSet = EffectSet(1 << 4);
    pub const SHACL: EffectSet = EffectSet(1 << 5);
    pub const COMPUTE: EffectSet = EffectSet(1 << 6);
    pub const LM: EffectSet = EffectSet(1 << 7);

    /// Fallible/host effects that require `Result` returns.
    pub const FALLIBLE: EffectSet = EffectSet(
        Self::READ.0 | Self::CHANGE.0 | Self::IO.0 | Self::EXEC.0 | Self::MCP.0 | Self::LM.0,
    );

    /// All 8 non-pure effect bits combined.
    pub const ALL: EffectSet = EffectSet(Self::FALLIBLE.0 | Self::SHACL.0 | Self::COMPUTE.0);

    pub const fn bits(self) -> u16 {
        self.0
    }

    pub const fn from_bits(bits: u16) -> EffectSet {
        EffectSet(bits & Self::ALL.0)
    }

    pub const fn is_pure(self) -> bool {
        self.0 == 0
    }

    pub const fn contains(self, other: EffectSet) -> bool {
        (self.0 & other.0) == other.0
    }

    pub const fn requires_result(self) -> bool {
        (self.0 & Self::FALLIBLE.0) != 0
    }

    #[must_use]
    pub const fn with(self, other: EffectSet) -> EffectSet {
        EffectSet(self.0 | other.0)
    }

    pub const fn within(self, allowed: EffectSet) -> bool {
        (self.0 & !allowed.0) == 0
    }

    pub fn parse_name(name: &str) -> Option<EffectSet> {
        match name {
            "pure" => Some(Self::PURE),
            "read" => Some(Self::READ),
            "change" => Some(Self::CHANGE),
            "io" => Some(Self::IO),
            "exec" => Some(Self::EXEC),
            "mcp" => Some(Self::MCP),
            "shacl" => Some(Self::SHACL),
            "compute" => Some(Self::COMPUTE),
            "lm" => Some(Self::LM),
            _ => None,
        }
    }
}

const NAMES: [(EffectSet, &str); 8] = [
    (EffectSet::READ, "read"),
    (EffectSet::CHANGE, "change"),
    (EffectSet::IO, "io"),
    (EffectSet::EXEC, "exec"),
    (EffectSet::MCP, "mcp"),
    (EffectSet::SHACL, "shacl"),
    (EffectSet::COMPUTE, "compute"),
    (EffectSet::LM, "lm"),
];

impl fmt::Display for EffectSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_pure() {
            return f.write_str("pure");
        }
        let mut first = true;
        for (bit, name) in NAMES {
            if self.contains(bit) {
                if !first {
                    f.write_str(" ")?;
                }
                f.write_str(name)?;
                first = false;
            }
        }
        Ok(())
    }
}
