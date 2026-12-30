//! The effects of each function: what it can do besides pure computation.
//!
//! Represented as a 9-effect `u16` bitset matching
//! `ProvableContractsCore.ZeroDep.RuchyEffect`:
//! - `pure` (0): no side effects
//! - `read`: read-only target inspection (requires `Result`)
//! - `change`: mutating target action (requires `Result`)
//! - `io`: file/stdio/args/env/exit host I/O (requires `Result`)
//! - `exec`: OS process execution (requires `Result`)
//! - `mcp`: MCP tool call (requires `Result`)
//! - `shacl`: SHACL graph validation (allows direct-value return)
//! - `compute`: accelerated tensor/kernel compute (allows direct-value return)
//! - `lm`: language model inference (requires `Result`)
//!
//! The effects are found, never written:
//! - a built-in has the effects the prelude gives it;
//! - a function has the effects of every built-in and every declared
//!   function its body names, whether it calls them or passes them on.
//!
//! So a function that only calls its parameters is `pure`, and whoever
//! names an `io` function to hand to it is `io`. Each function that can
//! be reached from `main`, by a call or as a value, is named on the way,
//! so `main` is `pure` only if nothing the program can run has an effect.
//!
//! Three rules are checked here: a function with any fallible effect
//! (`read`, `change`, `io`, `exec`, `mcp`, `lm`) returns a `Result`
//! (while `shacl` and `compute` allow direct-value returns); a `requires`
//! or an `ensures` is `pure`; and it uses no local that can hold a
//! function, because what a function handed in does is not known where
//! the contract is written.

use crate::ordered::Map;
use crate::prelude;
use crate::typed::{TExpr, TFn, TKind, TStmt};
use crate::types::{Ty, TypeDef};
use crate::Error;
use std::collections::BTreeMap;
use std::fmt;

/// What a function can do besides pure computation.
///
/// Backed by a `u16` bitset with 9 canonical effects: `pure` (empty set)
/// plus the 8 atomic effect bits `read`, `change`, `io`, `exec`, `mcp`,
/// `shacl`, `compute`, and `lm`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Effects(u16);

impl Effects {
    pub const PURE: Effects = Effects(0);
    pub const READ: Effects = Effects(1 << 0);
    pub const CHANGE: Effects = Effects(1 << 1);
    pub const IO: Effects = Effects(1 << 2);
    pub const EXEC: Effects = Effects(1 << 3);
    pub const MCP: Effects = Effects(1 << 4);
    pub const SHACL: Effects = Effects(1 << 5);
    pub const COMPUTE: Effects = Effects(1 << 6);
    pub const LM: Effects = Effects(1 << 7);

    /// Fallible/host effects that require a `Result` return type.
    pub const FALLIBLE: Effects = Effects(
        Self::READ.0 | Self::CHANGE.0 | Self::IO.0 | Self::EXEC.0 | Self::MCP.0 | Self::LM.0,
    );

    /// All 8 non-pure effect bits combined.
    pub const ALL: Effects = Effects(Self::FALLIBLE.0 | Self::SHACL.0 | Self::COMPUTE.0);

    /// Raw `u16` bit representation.
    pub const fn bits(self) -> u16 {
        self.0
    }

    /// Construct from raw `u16` bits (masking to defined effect bits).
    pub const fn from_bits(bits: u16) -> Effects {
        Effects(bits & Self::ALL.0)
    }

    pub const fn is_pure(self) -> bool {
        self.0 == 0
    }

    /// Whether every bit in `other` is set in `self`.
    pub const fn contains(self, other: Effects) -> bool {
        (self.0 & other.0) == other.0
    }

    /// Whether any bit in `mask` is set in `self`.
    pub const fn has_any(self, mask: Effects) -> bool {
        (self.0 & mask.0) != 0
    }

    /// Whether this effect set requires a `Result` return type.
    ///
    /// `{read, change, io, exec, mcp, lm}` require `Result`; `pure`, `shacl`,
    /// and `compute` allow direct-value returns.
    pub const fn requires_result(self) -> bool {
        (self.0 & Self::FALLIBLE.0) != 0
    }

    /// Both together.
    #[must_use]
    pub const fn with(self, other: Effects) -> Effects {
        Effects(self.0 | other.0)
    }

    /// Whether `other` has every effect this has.
    pub const fn within(self, other: Effects) -> bool {
        (self.0 & !other.0) == 0
    }

    /// Parse a single canonical effect name.
    pub fn parse_name(name: &str) -> Option<Effects> {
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

const EFFECT_NAMES: [(Effects, &str); 8] = [
    (Effects::READ, "read"),
    (Effects::CHANGE, "change"),
    (Effects::IO, "io"),
    (Effects::EXEC, "exec"),
    (Effects::MCP, "mcp"),
    (Effects::SHACL, "shacl"),
    (Effects::COMPUTE, "compute"),
    (Effects::LM, "lm"),
];

impl fmt::Display for Effects {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_pure() {
            return f.write_str("pure");
        }
        let mut first = true;
        for (bit, name) in EFFECT_NAMES {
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

/// The effects of each declared function, by name.
pub(crate) type Table = Map<String, Effects>;

/// What an expression names: the effects of its built-ins, and its
/// declared functions.
#[derive(Default)]
struct Uses<'a> {
    prims: Effects,
    fns: Vec<&'a str>,
    /// Each use of a local.
    locals: Vec<&'a TExpr>,
}

impl<'a> Uses<'a> {
    fn all(&mut self, items: &'a [TExpr]) {
        for e in items {
            self.expr(e);
        }
    }

    fn expr(&mut self, e: &'a TExpr) {
        match &e.kind {
            TKind::Int(_) | TKind::Float(_) | TKind::Str(_) | TKind::Bool(_) => {}
            TKind::Local(_) => self.locals.push(e),
            TKind::Prim(name) => self.prims = self.prims.with(prelude::effects(name)),
            TKind::Global(name) => self.fns.push(name),
            TKind::App(head, args) => {
                self.expr(head);
                self.all(args);
            }
            TKind::Ctor { args: items, .. } | TKind::Tuple(items) | TKind::List(items) => {
                self.all(items);
            }
            TKind::Bin(_, a, b) | TKind::Index(a, b) => {
                self.expr(a);
                self.expr(b);
            }
            TKind::Un(_, a)
            | TKind::Field(a, _)
            | TKind::Len(a)
            | TKind::Proj(a, _)
            | TKind::Try(a)
            | TKind::Fun(_, a) => self.expr(a),
            TKind::If(cond, then, other) => {
                self.expr(cond);
                self.expr(then);
                if let Some(other) = other {
                    self.expr(other);
                }
            }
            TKind::Match(scrutinee, arms) => {
                self.expr(scrutinee);
                for arm in arms {
                    self.expr(&arm.body);
                }
            }
            TKind::Record(fields) => {
                for (_, e) in fields {
                    self.expr(e);
                }
            }
            TKind::Block(stmts) => {
                for s in stmts {
                    self.stmt(s);
                }
            }
        }
    }

    fn stmt(&mut self, s: &'a TStmt) {
        match s {
            TStmt::Let { value, .. } | TStmt::Open { value, .. } | TStmt::Expr(value) => {
                self.expr(value);
            }
            TStmt::Assign { target, value, .. } => {
                self.expr(target);
                self.expr(value);
            }
            TStmt::For { lo, hi, body, .. } => {
                self.expr(lo);
                self.expr(hi);
                self.expr(body);
            }
            TStmt::While { cond, body, .. } => {
                self.expr(cond);
                self.expr(body);
            }
        }
    }

    fn of(e: &'a TExpr) -> Uses<'a> {
        let mut uses = Uses::default();
        uses.expr(e);
        uses
    }

    /// The effects, where each declared function has those in `table`.
    /// A function not in the table adds none.
    fn effects(&self, table: &Table) -> Effects {
        self.fns
            .iter()
            .filter_map(|name| table.get(*name))
            .fold(self.prims, |all, e| all.with(*e))
    }
}

/// The effects of an expression, where each declared function has those
/// in `table`.
pub(crate) fn of(e: &TExpr, table: &Table) -> Effects {
    Uses::of(e).effects(table)
}

/// The effects of each function, from those written on it.
pub(crate) fn table(fns: &[TFn]) -> Table {
    fns.iter().map(|f| (f.name.clone(), f.effects)).collect()
}

/// Writes on each function its effects, and checks the rules: a
/// function with fallible effects returns a `Result`, and a contract is
/// `pure` and uses no local that can hold a function.
pub(crate) fn infer(fns: &mut [TFn], types: &BTreeMap<String, TypeDef>) -> Result<(), Error> {
    let found = {
        let uses: Vec<Uses> = fns.iter().map(|f| Uses::of(&f.body)).collect();
        let mut found: Table = fns
            .iter()
            .map(|f| (f.name.clone(), Effects::PURE))
            .collect();
        // An effect bit is only ever added, and there are eight for each
        // function, so this fixed-point loop terminates.
        loop {
            let mut changed = false;
            for (f, uses) in fns.iter().zip(&uses) {
                let now = uses.effects(&found);
                if found.get(&f.name) != Some(&now) {
                    found.insert(f.name.clone(), now);
                    changed = true;
                }
            }
            if !changed {
                break found;
            }
        }
    };
    for f in fns.iter_mut() {
        f.effects = found.get(&f.name).copied().unwrap_or_default();
    }
    fns.iter().try_for_each(|f| rules(f, &found, types))
}

fn rules(f: &TFn, table: &Table, types: &BTreeMap<String, TypeDef>) -> Result<(), Error> {
    for (word, conds) in [("a `requires`", &f.requires), ("an `ensures`", &f.ensures)] {
        for c in conds {
            let uses = Uses::of(c);
            // What a function handed in does is not known here.
            if let Some(local) = uses.locals.iter().find(|l| l.ty.holds_fn(types)) {
                return Err(Error::at(
                    local.pos,
                    format!("{word} must be `pure`, and this value can hold a function"),
                ));
            }
            let effects = uses.effects(table);
            if !effects.is_pure() {
                return Err(Error::at(
                    c.pos,
                    format!("{word} must be `pure`, and this one is `{effects}`"),
                ));
            }
        }
    }
    if f.tool {
        crate::mcp::tool_of(f, types)?;
    }
    let returns_result = matches!(&f.ret, Ty::Named(name, _) if name == "Result");
    if f.effects.requires_result() && !returns_result {
        return Err(Error::at(
            f.pos,
            format!(
                "`{}` is `{}`, so it must return a `Result`",
                f.name, f.effects
            ),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lex::Pos;

    #[test]
    fn effects_join_and_print() {
        let io_exec = Effects::IO.with(Effects::EXEC);
        let io_mcp = Effects::IO.with(Effects::MCP);
        let exec_mcp = Effects::EXEC.with(Effects::MCP);
        let all = io_exec.with(Effects::MCP);
        assert_eq!(Effects::PURE.to_string(), "pure");
        assert_eq!(Effects::IO.to_string(), "io");
        assert_eq!(Effects::EXEC.to_string(), "exec");
        assert_eq!(Effects::MCP.to_string(), "mcp");
        assert_eq!(io_exec.to_string(), "io exec");
        assert_eq!(io_mcp.to_string(), "io mcp");
        assert_eq!(exec_mcp.to_string(), "exec mcp");
        assert_eq!(all.to_string(), "io exec mcp");
        assert!(
            Effects::PURE.is_pure()
                && !Effects::IO.is_pure()
                && !Effects::EXEC.is_pure()
                && !Effects::MCP.is_pure()
        );
        assert_eq!(Effects::default(), Effects::PURE);
        assert_eq!(Effects::PURE.with(Effects::IO), Effects::IO);
        assert_eq!(Effects::PURE.with(Effects::EXEC), Effects::EXEC);
        assert!(Effects::PURE.within(Effects::PURE) && Effects::PURE.within(Effects::IO));
        assert!(Effects::IO.within(io_mcp) && Effects::MCP.within(io_mcp));
        assert!(Effects::IO.within(io_exec) && Effects::EXEC.within(io_exec));
        assert!(Effects::EXEC.within(all) && io_exec.within(all));
        assert!(!Effects::IO.within(Effects::PURE) && !Effects::IO.within(Effects::MCP));
        assert!(!Effects::EXEC.within(Effects::IO) && !Effects::IO.within(Effects::EXEC));
        assert!(!io_mcp.within(Effects::IO) && !Effects::MCP.within(Effects::IO));
    }

    #[test]
    fn nine_effect_u16_bitset_and_selective_result() {
        assert_eq!(std::mem::size_of::<Effects>(), std::mem::size_of::<u16>());

        let canonical = [
            ("pure", Effects::PURE, false),
            ("read", Effects::READ, true),
            ("change", Effects::CHANGE, true),
            ("io", Effects::IO, true),
            ("exec", Effects::EXEC, true),
            ("mcp", Effects::MCP, true),
            ("shacl", Effects::SHACL, false),
            ("compute", Effects::COMPUTE, false),
            ("lm", Effects::LM, true),
        ];

        for (name, fx, needs_result) in canonical {
            assert_eq!(Effects::parse_name(name), Some(fx));
            assert_eq!(fx.to_string(), name);
            assert_eq!(fx.requires_result(), needs_result, "effect {name}");
            assert_eq!(Effects::from_bits(fx.bits()), fx);
        }
        assert_eq!(Effects::parse_name("unknown"), None);

        // Non-fallible composition still allows direct-value return.
        let shacl_compute = Effects::SHACL.with(Effects::COMPUTE);
        assert!(!shacl_compute.is_pure());
        assert!(!shacl_compute.requires_result());
        assert_eq!(shacl_compute.to_string(), "shacl compute");

        // Adding any fallible effect requires Result.
        assert!(shacl_compute.with(Effects::LM).requires_result());
        assert!(Effects::ALL.requires_result());
        assert_eq!(
            Effects::ALL.to_string(),
            "read change io exec mcp shacl compute lm"
        );
    }

    #[test]
    fn selective_result_rule_allows_shacl_and_compute_direct_returns() {
        let dummy_fn = |effects: Effects, ret: Ty| TFn {
            name: "f".to_string(),
            pos: Pos::default(),
            total: false,
            tool: false,
            export: false,
            params: Vec::new(),
            ret,
            requires: Vec::new(),
            ensures: Vec::new(),
            effects,
            body: TExpr {
                pos: Pos::default(),
                ty: Ty::Int,
                kind: TKind::Int(0),
            },
        };
        let types = BTreeMap::new();
        let table = Table::new();

        // Direct-value returns are allowed for pure, shacl, compute, and shacl|compute.
        for fx in [
            Effects::PURE,
            Effects::SHACL,
            Effects::COMPUTE,
            Effects::SHACL.with(Effects::COMPUTE),
        ] {
            let f = dummy_fn(fx, Ty::Int);
            assert!(rules(&f, &table, &types).is_ok(), "direct return for {fx}");
        }

        // Fallible effects reject direct-value returns and accept Result.
        let result_ty = Ty::Named("Result".to_string(), vec![Ty::Int, Ty::Str]);
        for fx in [
            Effects::READ,
            Effects::CHANGE,
            Effects::IO,
            Effects::EXEC,
            Effects::MCP,
            Effects::LM,
            Effects::SHACL.with(Effects::READ),
        ] {
            let direct = dummy_fn(fx, Ty::Int);
            let err = rules(&direct, &table, &types).unwrap_err();
            assert!(
                err.to_string().contains("must return a `Result`"),
                "unexpected error for {fx}: {err}"
            );
            let with_result = dummy_fn(fx, result_ty.clone());
            assert!(
                rules(&with_result, &table, &types).is_ok(),
                "Result return for {fx}"
            );
        }
    }

    #[test]
    fn a_function_not_in_the_table_adds_nothing() {
        let uses = Uses {
            prims: Effects::MCP,
            fns: vec!["known", "unknown"],
            locals: Vec::new(),
        };
        let table = Table::from_iter([("known".to_string(), Effects::IO)]);
        assert_eq!(uses.effects(&table), Effects::IO.with(Effects::MCP));
        assert_eq!(uses.effects(&Table::new()), Effects::MCP);
    }
}
