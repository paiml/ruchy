//! The effects of each function: what it can do besides compute.
//!
//! A function is `io` if it can read or write outside the program (a
//! file, the standard streams), `exec` if it can spawn OS processes, and
//! `mcp` if it can call an MCP tool. One that is none of these is `pure`. The effects are found, never written:
//!
//! - a built-in has the effects the prelude gives it;
//! - a function has the effects of every built-in and every declared
//!   function its body names, whether it calls them or passes them on.
//!
//! So a function that only calls its parameters is `pure`, and whoever
//! names an `io` function to hand to it is `io`. Each function that can
//! be reached from `main`, by a call or as a value, is named on the way,
//! so `main` is `pure` only if nothing the program can run has an effect.
//!
//! Three rules are checked here: a function that is not `pure` returns a
//! `Result`; a `requires` or an `ensures` is `pure`; and it uses no local
//! that can hold a function, because what a function handed in does is
//! not known where the contract is written.

use crate::ordered::Map;
use crate::prelude;
use crate::typed::{TExpr, TFn, TKind, TStmt};
use crate::types::{Ty, TypeDef};
use crate::Error;
use std::collections::BTreeMap;
use std::fmt;

/// What a function can do besides compute.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Effects {
    pub io: bool,
    pub exec: bool,
    pub mcp: bool,
}

impl Effects {
    pub const PURE: Effects = Effects {
        io: false,
        exec: false,
        mcp: false,
    };
    pub const IO: Effects = Effects {
        io: true,
        exec: false,
        mcp: false,
    };
    pub const EXEC: Effects = Effects {
        io: false,
        exec: true,
        mcp: false,
    };
    pub const MCP: Effects = Effects {
        io: false,
        exec: false,
        mcp: true,
    };

    pub fn is_pure(self) -> bool {
        self == Effects::PURE
    }

    /// Both together.
    #[must_use]
    pub fn with(self, other: Effects) -> Effects {
        Effects {
            io: self.io || other.io,
            exec: self.exec || other.exec,
            mcp: self.mcp || other.mcp,
        }
    }

    /// Whether `other` has every effect this has.
    pub fn within(self, other: Effects) -> bool {
        self.with(other) == other
    }
}

impl fmt::Display for Effects {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match (self.io, self.exec, self.mcp) {
            (false, false, false) => "pure",
            (true, false, false) => "io",
            (false, true, false) => "exec",
            (false, false, true) => "mcp",
            (true, true, false) => "io exec",
            (true, false, true) => "io mcp",
            (false, true, true) => "exec mcp",
            (true, true, true) => "io exec mcp",
        })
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
/// function that is not `pure` returns a `Result`, and a contract is
/// `pure` and uses no local that can hold a function.
pub(crate) fn infer(fns: &mut [TFn], types: &BTreeMap<String, TypeDef>) -> Result<(), Error> {
    let found = {
        let uses: Vec<Uses> = fns.iter().map(|f| Uses::of(&f.body)).collect();
        let mut found: Table = fns
            .iter()
            .map(|f| (f.name.clone(), Effects::PURE))
            .collect();
        // An effect is only ever added, and there are three for each
        // function, so this ends.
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
    let fallible = matches!(&f.ret, Ty::Named(name, _) if name == "Result");
    if !f.effects.is_pure() && !fallible {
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
