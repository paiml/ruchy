//! The obligations of a function: each fact that must hold for it not to
//! fault, found by a walk of its IR.
//!
//! The sites are: an index, read or replaced; `+`, `-`, `*` and negation
//! on `Int` or `Nat` (the result fits); `/` and `%` on `Int` or `Nat`
//! (the divisor is not zero, and the result fits); a function declared
//! `total` (it ends); each stated contract; and each use of a built-in
//! that calls aprender (its precondition).
//!
//! An obligation is `Proven`, or it is `Checked`: the run-time check
//! stays, and a failure is a fault. For now the one thing proven is that
//! a `total` function ends, by the rules in `total.rs`.

use crate::ast::{BinOp, UnOp};
use crate::ir::{Func, Module, Op, Reg};
use crate::types::Ty;
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Index,
    Add,
    Sub,
    Mul,
    Neg,
    Div,
    Rem,
    Ends,
    Requires,
    Ensures,
    Prim,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Proven,
    /// Not proven: checked when the program runs.
    Checked,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Obligation {
    /// The function it belongs to.
    pub func: String,
    /// Its number among the obligations of the function, from 0.
    pub number: u32,
    pub kind: Kind,
    /// The built-in, for a `Prim`; which contract, counted from 1, for a
    /// `Requires` or an `Ensures`.
    pub of: String,
    pub status: Status,
}

impl fmt::Display for Obligation {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}#{} ", self.func, self.number)?;
        match self.kind {
            Kind::Index => write!(f, "an index is inside its vector"),
            Kind::Add => write!(f, "the result of a `+` fits"),
            Kind::Sub => write!(f, "the result of a `-` fits"),
            Kind::Mul => write!(f, "the result of a `*` fits"),
            Kind::Neg => write!(f, "the result of a negation fits"),
            Kind::Div => write!(f, "the divisor of a `/` is not zero, and the result fits"),
            Kind::Rem => write!(f, "the divisor of a `%` is not zero, and the result fits"),
            Kind::Ends => write!(f, "the function ends"),
            Kind::Requires => write!(f, "`requires` {} holds at each call", self.of),
            Kind::Ensures => write!(f, "`ensures` {} holds at each return", self.of),
            Kind::Prim => write!(f, "the precondition of `{}` holds", self.of),
        }?;
        match self.status {
            Status::Proven => write!(f, ": proven"),
            Status::Checked => write!(f, ": checked at run time"),
        }
    }
}

/// Whether arithmetic on a value of this type can fault: on a whole
/// number, or on a vector of them, where it is done to each element.
pub fn whole(ty: &Ty) -> bool {
    match ty {
        Ty::Int | Ty::Nat => true,
        Ty::Secret(inner) | Ty::Vec(inner, _) => whole(inner),
        _ => false,
    }
}

struct Walk<'a> {
    func: &'a Func,
    found: Vec<Obligation>,
    /// The operation of each obligation that belongs to one.
    places: Vec<&'a Op>,
}

impl<'a> Walk<'a> {
    fn add(&mut self, kind: Kind, of: String, status: Status) {
        self.found.push(Obligation {
            func: self.func.name.clone(),
            number: self.found.len() as u32,
            kind,
            of,
            status,
        });
    }

    fn site(&mut self, kind: Kind) {
        self.add(kind, String::new(), Status::Checked);
    }

    /// An arithmetic operation that writes `dst`. One on floats has no
    /// obligation: its result is always a float.
    fn arith(&mut self, dst: Reg, kind: Kind) {
        if self.func.regs.get(dst as usize).is_some_and(whole) {
            self.site(kind);
        }
    }

    fn builtin(&mut self, name: &str) {
        if crate::prelude::APRENDER.iter().any(|e| e.name == name) {
            self.add(Kind::Prim, name.to_string(), Status::Checked);
        }
    }

    fn ops(&mut self, ops: &'a [Op]) {
        for op in ops {
            let before = self.found.len();
            self.op(op);
            if self.found.len() > before && !nests(op) {
                self.places.push(op);
            }
        }
    }

    fn op(&mut self, op: &'a Op) {
        match op {
            Op::Bin(dst, BinOp::Add, ..) => self.arith(*dst, Kind::Add),
            Op::Bin(dst, BinOp::Sub, ..) => self.arith(*dst, Kind::Sub),
            Op::Bin(dst, BinOp::Mul, ..) => self.arith(*dst, Kind::Mul),
            Op::Bin(dst, BinOp::Div, ..) => self.arith(*dst, Kind::Div),
            Op::Bin(dst, BinOp::Rem, ..) => self.arith(*dst, Kind::Rem),
            Op::Un(dst, UnOp::Neg, _) => self.arith(*dst, Kind::Neg),
            Op::Index(..) | Op::SetIndex(..) => self.site(Kind::Index),
            // `fin a i` holds that `i` is a place in `a`, as an index does.
            // As a value it is called with what nobody sees here.
            Op::Prim(_, name, _) | Op::PrimRef(_, name) if name == "fin" => self.site(Kind::Index),
            Op::Prim(_, name, _) | Op::PrimRef(_, name) => self.builtin(name),
            Op::If(_, then, other) => {
                self.ops(then);
                self.ops(other);
            }
            Op::Block(body) | Op::Loop(body) | Op::For(_, _, _, body) => self.ops(body),
            _ => {}
        }
    }
}

/// Whether the obligations of `op` are those of operations inside it.
fn nests(op: &Op) -> bool {
    matches!(op, Op::If(..) | Op::Block(..) | Op::Loop(..) | Op::For(..))
}

/// The obligations of `func`. `fell` says that it was declared `total`
/// and was not proven to end.
pub fn of(func: &Func, fell: bool) -> Vec<Obligation> {
    walk(func, fell).found
}

/// The operations of `func` that have an obligation, in the order `of`
/// lists those obligations: the last ones of its list.
pub fn places(func: &Func) -> Vec<&Op> {
    walk(func, false).places
}

fn walk(func: &Func, fell: bool) -> Walk<'_> {
    let mut walk = Walk {
        func,
        found: Vec::new(),
        places: Vec::new(),
    };
    // `fell` comes first: lowering clears `total` on such a function,
    // and a module built by hand may not have.
    if fell {
        walk.site(Kind::Ends);
    } else if func.total {
        walk.add(Kind::Ends, String::new(), Status::Proven);
    }
    for (kind, conds) in [
        (Kind::Requires, &func.requires),
        (Kind::Ensures, &func.ensures),
    ] {
        for n in 1..=conds.len() {
            walk.add(kind, n.to_string(), Status::Checked);
        }
    }
    walk.ops(&func.body);
    for cond in func.requires.iter().chain(&func.ensures) {
        walk.ops(&cond.ops);
    }
    walk
}

/// Whether a fault at `op` could depend on a value that is `secret`:
/// whether what the check reads is one. An element that is `secret`
/// in a vector that is not does not make an index one: the check reads
/// the index and the length.
fn reads_secret(func: &Func, op: &Op) -> bool {
    let ty = |r: &Reg| func.regs.get(*r as usize);
    let top = |r: &Reg| matches!(ty(r), Some(Ty::Secret(_)));
    let inside = |r: &Reg| ty(r).is_some_and(Ty::has_secret);
    match op {
        Op::Bin(dst, _, a, b) => top(dst) || top(a) || top(b),
        Op::Un(dst, _, a) => top(dst) || top(a),
        Op::Index(_, vec, at) | Op::SetIndex(_, vec, at, _) => top(vec) || top(at),
        Op::Prim(_, name, args) if name == "fin" => args.iter().any(top),
        Op::Prim(_, _, args) => args.iter().any(inside),
        _ => false,
    }
}

/// Nothing, when every obligation of `found` whose check reads a
/// `secret` is proven; or the first that is not. A check that stays
/// can fault, and where a program faults can be seen: it would tell of
/// the secret. `found` is `all` of `module`, with what was proven
/// marked.
pub fn secret(module: &Module, found: &[Obligation]) -> Result<(), String> {
    for func in &module.fns {
        let own: Vec<&Obligation> = found.iter().filter(|o| o.func == func.name).collect();
        let places = places(func);
        let conds: Vec<&crate::ir::Cond> = func.requires.iter().chain(&func.ensures).collect();
        let stated = |o: &&&Obligation| matches!(o.kind, Kind::Requires | Kind::Ensures);
        let stated: Vec<&&Obligation> = own.iter().filter(stated).collect();
        let Some(first) = own.len().checked_sub(places.len()) else {
            return Err(format!("`{}`: the obligations are not its own", func.name));
        };
        if stated.len() != conds.len() {
            return Err(format!("`{}`: the obligations are not its own", func.name));
        }
        let holds =
            |c: &&crate::ir::Cond| func.regs.get(c.holds as usize).is_some_and(Ty::has_secret);
        let mut each: Vec<(&Obligation, bool)> = Vec::new();
        for (o, c) in stated.iter().zip(&conds) {
            each.push((**o, holds(c)));
        }
        for (o, op) in own[first..].iter().zip(&places) {
            each.push((*o, reads_secret(func, op)));
        }
        let unproven = |(o, reads): &&(&Obligation, bool)| *reads && o.status == Status::Checked;
        if let Some((o, _)) = each.iter().find(unproven) {
            return Err(format!(
                "{o}, and it reads a `secret`: a fault there would tell of the secret"
            ));
        }
    }
    Ok(())
}

/// The obligations of every function of `module`, in its order. `fell`
/// names the functions declared `total` and not proven to end.
pub fn all(module: &Module, fell: &[String]) -> Vec<Obligation> {
    let fns = module.fns.iter();
    fns.flat_map(|f| of(f, fell.contains(&f.name))).collect()
}

/// The obligation report: a line for each obligation, and the counts.
pub fn report(found: &[Obligation]) -> String {
    let mut text: String = found.iter().map(|o| format!("{o}\n")).collect();
    let proven = found.iter().filter(|o| o.status == Status::Proven).count();
    text.push_str(&format!(
        "{} obligations: {proven} proven, {} checked at run time\n",
        found.len(),
        found.len() - proven
    ));
    text
}

/// The built-ins `ops` use, added to `names`.
fn builtins(ops: &[Op], names: &mut std::collections::BTreeSet<String>) {
    for op in ops {
        match op {
            Op::Prim(_, name, _) | Op::PrimRef(_, name) => {
                names.insert(name.clone());
            }
            Op::If(_, then, other) => {
                builtins(then, names);
                builtins(other, names);
            }
            Op::Block(body) | Op::Loop(body) | Op::For(_, _, _, body) => builtins(body, names),
            _ => {}
        }
    }
}

/// What a verdict on `module` takes as given and does not prove: one
/// line, after the report. A built-in is taken to do what its contract
/// says, so each one the program uses is named.
pub fn assumptions(module: &Module) -> String {
    let mut names = std::collections::BTreeSet::new();
    for f in &module.fns {
        builtins(&f.body, &mut names);
        for cond in f.requires.iter().chain(&f.ensures) {
            builtins(&cond.ops, &mut names);
        }
    }
    let names: Vec<String> = names.iter().map(|n| format!("`{n}`")).collect();
    let used = match names.len() {
        0 => "no built-in".to_string(),
        1 => format!("the contract of the built-in {}", names[0]),
        _ => format!("the contracts of the built-ins {}", names.join(", ")),
    };
    format!("taken as given: the reading of the source into IR, and {used}\n")
}
