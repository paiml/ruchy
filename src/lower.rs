//! From the checked tree to the IR.
//!
//! - A local name becomes a register. A `let mut` local has a register of
//!   its own, which each assignment writes; reading it copies it to a new
//!   register, so that a value read earlier is not changed by an
//!   assignment made later in the same expression.
//! - A `fun` becomes a function of the module, named after the function
//!   it is written in (`f$0`, `f$1`, …). The locals it uses from outside
//!   become its first parameters, and the `closure` operation copies
//!   their values when the `fun` is evaluated.
//! - `&&` and `||` become `if`. `match` tries its arms in order: each arm
//!   is a `block` that a failed test leaves.
//! - An assignment to a field or an element rebuilds each value on the
//!   way back to the local (`setfield`, `setindex`).
//! - `e?` returns from the function when `e` is `None` or an `Err`.

use crate::ast::{BinOp, UnOp};
use crate::ir::{Cond, Const, Func, Module, Op, Reg};
use crate::stack;
use crate::typed::{Checked, TArm, TExpr, TFn, TKind, TPat, TStmt};
use crate::types::{Ty, TypeDef, TypeDefBody};
use std::collections::{BTreeMap, HashMap};

/// The index of `Some` in `Option` and of `Ok` in `Result`: what `?`
/// lets through. The other variant of each has the other index.
const SOME: u32 = 1;
const OK: u32 = 0;

/// The IR of a checked program.
pub fn lower(checked: &Checked) -> Module {
    stack::deep(|| lower_here(checked))
}

fn lower_here(checked: &Checked) -> Module {
    let arity = checked
        .fns
        .iter()
        .map(|f| (f.name.as_str(), f.params.len()))
        .collect();
    let mut lw = Lower {
        types: &checked.types,
        arity,
        fallen: checked.fallbacks.iter().map(|b| b.func.as_str()).collect(),
        effects: crate::effect::table(&checked.fns),
        fns: Vec::new(),
        frames: Vec::new(),
        lifted: 0,
        owner: String::new(),
        ret: Ty::unit(),
    };
    for f in &checked.fns {
        lw.function(f);
    }
    Module {
        types: checked.types.clone(),
        fns: lw.fns,
    }
}

/// One function being built: a declared one, or a `fun` inside it.
#[derive(Default)]
struct Frame {
    regs: Vec<Ty>,
    /// The locals in scope, innermost last, each with whether it is
    /// `let mut`.
    locals: Vec<(String, Reg, bool)>,
    /// The locals of enclosing frames used here: the name, its register
    /// in the frame outside, and its register here.
    caps: Vec<(String, Reg, Reg)>,
    /// The operations of each open `if`, `block` or loop, innermost last.
    ops: Vec<Vec<Op>>,
}

struct Lower<'a> {
    types: &'a BTreeMap<String, TypeDef>,
    arity: HashMap<&'a str, usize>,
    /// The `total` functions not proven to end.
    fallen: Vec<&'a str>,
    /// The effects of each declared function.
    effects: crate::effect::Table,
    fns: Vec<Func>,
    frames: Vec<Frame>,
    /// How many `fun`s the declared function has given so far.
    lifted: u32,
    /// The declared function being lowered.
    owner: String,
    /// Its result type: what `?` returns a value of.
    ret: Ty,
}

/// Whether evaluating `e` can assign to a local of the function it is
/// in. A `fun` inside it cannot: it assigns only to its own locals.
fn assigns(e: &TExpr) -> bool {
    match &e.kind {
        TKind::Fun(..) => false,
        TKind::Block(stmts) if stmts.iter().any(|s| matches!(s, TStmt::Assign { .. })) => true,
        _ => parts(e).into_iter().any(assigns),
    }
}

/// The expressions directly inside `e`, but for those of a `fun` and of
/// an assignment.
fn parts(e: &TExpr) -> Vec<&TExpr> {
    let mut out: Vec<&TExpr> = Vec::new();
    match &e.kind {
        TKind::Int(_) | TKind::Float(_) | TKind::Str(_) | TKind::Bool(_) => {}
        TKind::Local(_) | TKind::Global(_) | TKind::Prim(_) | TKind::Fun(..) => {}
        TKind::Ctor { args, .. } | TKind::Tuple(args) | TKind::List(args) => out.extend(args),
        TKind::App(f, args) => {
            out.push(f);
            out.extend(args);
        }
        TKind::Bin(_, a, b) | TKind::Index(a, b) => out.extend([&**a, &**b]),
        TKind::Un(_, a)
        | TKind::Field(a, _)
        | TKind::Len(a)
        | TKind::Proj(a, _)
        | TKind::Try(a) => out.push(a),
        TKind::If(c, then, other) => {
            out.extend([&**c, &**then]);
            out.extend(other.as_deref());
        }
        TKind::Match(scrutinee, arms) => {
            out.push(scrutinee);
            out.extend(arms.iter().map(|a| &a.body));
        }
        TKind::Record(fields) => out.extend(fields.iter().map(|f| &f.1)),
        TKind::Block(stmts) => stmts.iter().for_each(|s| stmt_parts(s, &mut out)),
    }
    out
}

fn stmt_parts<'e>(s: &'e TStmt, out: &mut Vec<&'e TExpr>) {
    match s {
        TStmt::Assign { .. } => {}
        TStmt::Let { value, .. } | TStmt::Open { value, .. } | TStmt::Expr(value) => {
            out.push(value);
        }
        TStmt::For { lo, hi, body, .. } => out.extend([lo, hi, body]),
        TStmt::While { cond, body, .. } => out.extend([cond, body]),
    }
}

/// The type under a `secret`.
fn public(ty: &Ty) -> &Ty {
    match ty {
        Ty::Secret(inner) => inner,
        other => other,
    }
}

impl Lower<'_> {
    fn frame(&mut self) -> &mut Frame {
        self.frames.last_mut().expect("a function is being lowered")
    }

    fn fresh(&mut self, ty: &Ty) -> Reg {
        let regs = &mut self.frame().regs;
        regs.push(ty.clone());
        (regs.len() - 1) as Reg
    }

    fn emit(&mut self, op: Op) {
        let ops = self.frame().ops.last_mut().expect("an open list");
        ops.push(op);
    }

    /// The operations `f` emits, as a list of their own.
    fn nested(&mut self, f: impl FnOnce(&mut Self)) -> Vec<Op> {
        self.frame().ops.push(Vec::new());
        f(self);
        self.frame().ops.pop().expect("the list opened above")
    }

    fn bind(&mut self, name: &str, reg: Reg, mutable: bool) {
        self.frame().locals.push((name.to_string(), reg, mutable));
    }

    /// The register and mutability of a local in the frame at `level`. A
    /// name from an enclosing frame is captured on the way.
    fn local(&mut self, name: &str, level: usize) -> (Reg, bool) {
        let frame = &self.frames[level];
        if let Some((_, reg, mutable)) = frame.locals.iter().rev().find(|l| l.0 == name) {
            return (*reg, *mutable);
        }
        if let Some((_, _, here)) = frame.caps.iter().find(|c| c.0 == name) {
            return (*here, false);
        }
        assert!(level > 0, "the checker resolved `{name}`");
        // The `closure` operation reads this register when the `fun` is
        // evaluated: that is the copy.
        let (outside, _) = self.local(name, level - 1);
        let ty = self.frames[level - 1].regs[outside as usize].clone();
        let frame = &mut self.frames[level];
        frame.regs.push(ty);
        let here = (frame.regs.len() - 1) as Reg;
        frame.caps.push((name.to_string(), outside, here));
        (here, false)
    }

    /// A register holding the value of a local now.
    fn read_local(&mut self, name: &str) -> Reg {
        let level = self.frames.len() - 1;
        let (reg, mutable) = self.local(name, level);
        if !mutable {
            return reg;
        }
        let ty = self.frames[level].regs[reg as usize].clone();
        let copy = self.fresh(&ty);
        self.emit(Op::Move(copy, reg));
        copy
    }

    fn function(&mut self, f: &TFn) {
        self.owner = f.name.clone();
        self.ret = f.ret.clone();
        self.lifted = 0;
        self.frames.push(Frame::default());
        let mut params = Vec::new();
        for (name, ty) in &f.params {
            let reg = self.fresh(ty);
            self.bind(name, reg, false);
            params.push(reg);
        }
        let requires = f.requires.iter().map(|c| self.cond(c)).collect();
        let body = self.nested(|lw| {
            let value = lw.now(&f.body);
            lw.emit(Op::Ret(value));
        });
        let mark = self.frame().locals.len();
        let mut result = None;
        if !f.ensures.is_empty() {
            let reg = self.fresh(&f.ret);
            self.bind("result", reg, false);
            result = Some(reg);
        }
        let ensures = f.ensures.iter().map(|c| self.cond(c)).collect();
        self.frame().locals.truncate(mark);
        let frame = self.frames.pop().expect("pushed above");
        self.fns.push(Func {
            name: f.name.clone(),
            total: f.total && !self.fallen.contains(&f.name.as_str()),
            tool: f.tool,
            export: f.export,
            effects: f.effects,
            params,
            regs: frame.regs,
            ret: f.ret.clone(),
            body,
            requires,
            result,
            ensures,
        });
    }

    fn cond(&mut self, e: &TExpr) -> Cond {
        let mut holds = 0;
        let ops = self.nested(|lw| holds = lw.now(e));
        Cond { ops, holds }
    }

    /// The value of `e` for an operation emitted before anything else is
    /// evaluated: a local is read where it is, with no copy.
    fn now(&mut self, e: &TExpr) -> Reg {
        match &e.kind {
            TKind::Local(name) => self.local(name, self.frames.len() - 1).0,
            _ => self.expr(e),
        }
    }

    /// The operands of one operation, evaluated in order. A local is
    /// copied only when an operand after it holds an assignment, which
    /// could change the local before the operation reads it.
    fn operands(&mut self, es: &[&TExpr]) -> Vec<Reg> {
        let mut later = vec![false; es.len()];
        for i in (0..es.len().saturating_sub(1)).rev() {
            later[i] = later[i + 1] || assigns(es[i + 1]);
        }
        let mut out = Vec::new();
        for (e, later) in es.iter().zip(later) {
            out.push(if later { self.expr(e) } else { self.now(e) });
        }
        out
    }

    fn exprs(&mut self, es: &[TExpr]) -> Vec<Reg> {
        let all: Vec<&TExpr> = es.iter().collect();
        self.operands(&all)
    }

    /// Emits the operations of `e` and gives the register with its value.
    fn expr(&mut self, e: &TExpr) -> Reg {
        match &e.kind {
            TKind::Local(name) => {
                return self.read_local(name);
            }
            TKind::Block(stmts) => return self.block(stmts),
            TKind::If(c, then, other) => return self.if_(c, then, other.as_deref(), &e.ty),
            TKind::Match(scrutinee, arms) => return self.match_(scrutinee, arms, &e.ty),
            TKind::Bin(BinOp::And, a, b) => return self.short(a, b, true),
            TKind::Bin(BinOp::Or, a, b) => return self.short(a, b, false),
            TKind::Try(inner) => return self.try_(inner, &e.ty),
            TKind::Fun(params, body) => return self.fun(params, body, &e.ty),
            TKind::App(f, args) => return self.app(f, args, &e.ty),
            _ => {}
        }
        self.simple(e)
    }

    /// The expressions that are one operation over their parts.
    fn simple(&mut self, e: &TExpr) -> Reg {
        let op: fn(Reg, Vec<Reg>) -> Op;
        let parts: Vec<Reg>;
        match &e.kind {
            TKind::Int(n) => return self.int(*n, &e.ty),
            TKind::Float(x) => return self.float(*x, &e.ty),
            TKind::Str(s) => return self.constant(Const::Str(s.clone()), &e.ty),
            TKind::Bool(b) => return self.constant(Const::Bool(*b), &e.ty),
            TKind::Global(name) => return self.global(name, &e.ty),
            TKind::Prim(name) => {
                let dst = self.fresh(&e.ty);
                self.emit(Op::PrimRef(dst, name.clone()));
                return dst;
            }
            TKind::Bin(bin, a, b) => {
                let p = self.operands(&[a, b]);
                let dst = self.fresh(&e.ty);
                self.emit(Op::Bin(dst, *bin, p[0], p[1]));
                return dst;
            }
            TKind::Un(un, a) => return self.un(*un, a, &e.ty),
            TKind::Field(a, i) | TKind::Proj(a, i) => {
                let a = self.now(a);
                let dst = self.fresh(&e.ty);
                self.emit(Op::Get(dst, a, *i));
                return dst;
            }
            TKind::Ctor { index, args, .. } => {
                let args = self.exprs(args);
                let dst = self.fresh(&e.ty);
                self.emit(Op::Variant(dst, *index, args));
                return dst;
            }
            TKind::Record(fields) => {
                let values: Vec<&TExpr> = fields.iter().map(|f| &f.1).collect();
                let regs = self.operands(&values);
                let mut by_index: Vec<(u32, Reg)> = fields.iter().map(|f| f.0).zip(regs).collect();
                by_index.sort_by_key(|f| f.0);
                parts = by_index.into_iter().map(|f| f.1).collect();
                op = Op::Record;
            }
            TKind::Len(a) => {
                parts = vec![self.now(a)];
                op = |d, p| Op::Len(d, p[0]);
            }
            TKind::Index(a, i) => {
                parts = self.operands(&[a, i]);
                op = |d, p| Op::Index(d, p[0], p[1]);
            }
            TKind::Tuple(items) => {
                parts = self.exprs(items);
                op = Op::Tuple;
            }
            TKind::List(items) => {
                parts = self.exprs(items);
                op = Op::List;
            }
            // Every other kind is lowered by `expr`.
            _ => unreachable!("`expr` lowers this kind"),
        }
        let dst = self.fresh(&e.ty);
        self.emit(op(dst, parts));
        dst
    }

    fn constant(&mut self, c: Const, ty: &Ty) -> Reg {
        let dst = self.fresh(ty);
        self.emit(Op::Const(dst, c));
        dst
    }

    /// An integer literal of type `Int` or `Nat`. The checker has held
    /// that one of type `Int` fits.
    fn int(&mut self, n: u64, ty: &Ty) -> Reg {
        let c = match public(ty) {
            Ty::Nat => Const::Nat(n),
            _ => Const::Int(n as i64),
        };
        self.constant(c, ty)
    }

    /// A float literal. One of type `f32` is the `f64` nearest to what
    /// is written, rounded to the nearest `f32`, ties to even.
    fn float(&mut self, x: f64, ty: &Ty) -> Reg {
        let c = match public(ty) {
            Ty::F32 => Const::F32(x as f32),
            _ => Const::F64(x),
        };
        self.constant(c, ty)
    }

    fn un(&mut self, un: UnOp, a: &TExpr, ty: &Ty) -> Reg {
        // `-9223372036854775808`: the lowest Int, whose digits alone are
        // not an Int.
        if un == UnOp::Neg && a.kind == TKind::Int(1 << 63) && *public(ty) == Ty::Int {
            return self.constant(Const::Int(i64::MIN), ty);
        }
        let a = self.now(a);
        let dst = self.fresh(ty);
        self.emit(Op::Un(dst, un, a));
        dst
    }

    /// A declared function named outside a call: one without parameters
    /// is called, any other is a value.
    fn global(&mut self, name: &str, ty: &Ty) -> Reg {
        let dst = self.fresh(ty);
        if self.arity.get(name) == Some(&0) {
            self.emit(Op::Call(dst, name.to_string(), Vec::new()));
        } else {
            self.emit(Op::FnRef(dst, name.to_string()));
        }
        dst
    }

    fn app(&mut self, f: &TExpr, args: &[TExpr], ty: &Ty) -> Reg {
        let op = match &f.kind {
            TKind::Global(name) if self.arity.get(name.as_str()) != Some(&0) => {
                let args = self.exprs(args);
                let dst = self.fresh(ty);
                Op::Call(dst, name.clone(), args)
            }
            TKind::Prim(name) => {
                let args = self.exprs(args);
                let dst = self.fresh(ty);
                Op::Prim(dst, name.clone(), args)
            }
            _ => {
                let mut all: Vec<&TExpr> = vec![f];
                all.extend(args);
                let mut regs = self.operands(&all);
                let f = regs.remove(0);
                let dst = self.fresh(ty);
                Op::CallReg(dst, f, regs)
            }
        };
        let dst = match &op {
            Op::Call(d, ..) | Op::Prim(d, ..) | Op::CallReg(d, ..) => *d,
            _ => unreachable!("built above"),
        };
        self.emit(op);
        dst
    }

    /// `a && b` (`and`) or `a || b`: `b` is evaluated only when `a` does
    /// not settle the result.
    fn short(&mut self, a: &TExpr, b: &TExpr, and: bool) -> Reg {
        let first = self.now(a);
        let dst = self.fresh(&a.ty);
        self.emit(Op::Move(dst, first));
        let rest = self.nested(|lw| {
            let second = lw.now(b);
            lw.emit(Op::Move(dst, second));
        });
        if and {
            self.emit(Op::If(dst, rest, Vec::new()));
        } else {
            self.emit(Op::If(dst, Vec::new(), rest));
        }
        dst
    }

    fn unit(&mut self) -> Reg {
        let dst = self.fresh(&Ty::unit());
        self.emit(Op::Tuple(dst, Vec::new()));
        dst
    }

    fn if_(&mut self, c: &TExpr, then: &TExpr, other: Option<&TExpr>, ty: &Ty) -> Reg {
        let c = self.now(c);
        let Some(other) = other else {
            let then = self.nested(|lw| {
                lw.expr(then);
            });
            self.emit(Op::If(c, then, Vec::new()));
            return self.unit();
        };
        let dst = self.fresh(ty);
        let branch = |lw: &mut Self, e: &TExpr| {
            lw.nested(|lw| {
                let value = lw.now(e);
                lw.emit(Op::Move(dst, value));
            })
        };
        let (then, other) = (branch(self, then), branch(self, other));
        self.emit(Op::If(c, then, other));
        dst
    }

    fn block(&mut self, stmts: &[TStmt]) -> Reg {
        let mark = self.frame().locals.len();
        let mut value = None;
        for (i, stmt) in stmts.iter().enumerate() {
            let last = i + 1 == stmts.len();
            match stmt {
                TStmt::Expr(e) if last => value = Some(self.expr(e)),
                _ => self.stmt(stmt),
            }
        }
        self.frame().locals.truncate(mark);
        match value {
            Some(reg) => reg,
            None => self.unit(),
        }
    }

    fn stmt(&mut self, stmt: &TStmt) {
        match stmt {
            TStmt::Expr(e) => {
                self.expr(e);
            }
            TStmt::Let {
                mutable: true,
                pat: TPat::Var(name, ty),
                value,
                ..
            } => {
                let value = self.now(value);
                let own = self.fresh(ty);
                self.emit(Op::Move(own, value));
                self.bind(name, own, true);
            }
            TStmt::Let { pat, value, .. } => {
                let reg = self.expr(value);
                self.pattern(pat, reg, &value.ty, false);
            }
            TStmt::Open { name, value, .. } => {
                let reg = self.expr(value);
                self.bind(name, reg, false);
            }
            TStmt::Assign { target, value, .. } => self.assign(target, value),
            TStmt::For {
                var,
                var_ty,
                lo,
                hi,
                body,
                ..
            } => {
                let (lo, hi) = (self.expr(lo), self.expr(hi));
                let counter = self.fresh(var_ty);
                let mark = self.frame().locals.len();
                self.bind(var, counter, false);
                let ops = self.nested(|lw| {
                    lw.expr(body);
                });
                self.frame().locals.truncate(mark);
                self.emit(Op::For(counter, lo, hi, ops));
            }
            TStmt::While { cond, body, .. } => {
                let ops = self.nested(|lw| {
                    let c = lw.now(cond);
                    lw.emit(Op::If(c, Vec::new(), vec![Op::Break(0)]));
                    lw.expr(body);
                });
                self.emit(Op::Loop(ops));
            }
        }
    }

    /// `target = value`. The indexes in the target are evaluated first,
    /// then the value; then each value on the way from the local to the
    /// place is read, and rebuilt on the way back.
    fn assign(&mut self, target: &TExpr, value: &TExpr) {
        // The steps from the local outwards: a field, or an index.
        let mut steps: Vec<(Option<u32>, Reg, &Ty)> = Vec::new();
        let mut evaluated: Vec<&TExpr> = Vec::new();
        let mut at = target;
        let mut path = Vec::new();
        let root = loop {
            match &at.kind {
                TKind::Field(inner, _) | TKind::Index(inner, _) => {
                    path.push(at);
                    at = inner;
                }
                TKind::Local(name) => break name,
                _ => unreachable!("the checker refuses other targets"),
            }
        };
        for step in path.iter().rev() {
            match &step.kind {
                TKind::Field(_, i) => steps.push((Some(*i), 0, &step.ty)),
                TKind::Index(_, index) => {
                    steps.push((None, evaluated.len() as Reg, &step.ty));
                    evaluated.push(index);
                }
                _ => unreachable!("only fields and indexes are on the path"),
            }
        }
        evaluated.push(value);
        let mut regs = self.operands(&evaluated);
        let mut new = regs.pop().expect("the value was pushed");
        for step in &mut steps {
            if step.0.is_none() {
                step.1 = regs[step.1 as usize];
            }
        }
        let level = self.frames.len() - 1;
        let (local, _) = self.local(root, level);
        // The value at each step but the last, from the local outwards.
        let mut held = vec![local];
        for (field, index, ty) in steps.iter().take(steps.len().saturating_sub(1)) {
            let from = *held.last().expect("starts with the local");
            let dst = self.fresh(ty);
            self.emit(match field {
                Some(i) => Op::Get(dst, from, *i),
                None => Op::Index(dst, from, *index),
            });
            held.push(dst);
        }
        for ((field, index, _), from) in steps.iter().zip(&held).rev() {
            // The last write goes to the local itself.
            let dst = if *from == local {
                local
            } else {
                let ty = self.frame().regs[*from as usize].clone();
                self.fresh(&ty)
            };
            self.emit(match field {
                Some(i) => Op::SetField(dst, *from, *i, new),
                None => Op::SetIndex(dst, *from, *index, new),
            });
            new = dst;
        }
        if steps.is_empty() {
            self.emit(Op::Move(local, new));
        }
    }

    fn match_(&mut self, scrutinee: &TExpr, arms: &[TArm], ty: &Ty) -> Reg {
        // The names an arm binds stand for parts of the value matched, so
        // it is copied when an arm could assign to it.
        let value = if arms.iter().any(|a| assigns(&a.body)) {
            self.expr(scrutinee)
        } else {
            self.now(scrutinee)
        };
        let dst = self.fresh(ty);
        let (last, tested) = arms
            .split_last()
            .expect("the grammar gives a `match` at least one arm");
        let arm = |lw: &mut Self, arm: &TArm, test: bool| {
            let mark = lw.frame().locals.len();
            lw.pattern(&arm.pat, value, &scrutinee.ty, test);
            let body = lw.now(&arm.body);
            lw.frame().locals.truncate(mark);
            lw.emit(Op::Move(dst, body));
        };
        let all = self.nested(|lw| {
            for one in tested {
                let ops = lw.nested(|lw| {
                    arm(lw, one, true);
                    lw.emit(Op::Break(1));
                });
                lw.emit(Op::Block(ops));
            }
            // The checker has held that the arms cover every value, so a
            // value that reaches the last arm matches it: no test.
            arm(lw, last, false);
        });
        self.emit(Op::Block(all));
        dst
    }

    /// Leaves the arm when `c` is `leave_on`.
    fn leave_if(&mut self, c: Reg, leave_on: bool) {
        let leave = vec![Op::Break(0)];
        self.emit(if leave_on {
            Op::If(c, leave, Vec::new())
        } else {
            Op::If(c, Vec::new(), leave)
        });
    }

    /// The types of the fields of variant `index` of the type `ty`.
    fn payload_types(&self, ty: &Ty, index: u32) -> Vec<Ty> {
        let Ty::Named(name, args) = public(ty) else {
            unreachable!("the checker gives a variant pattern a declared type");
        };
        let def = &self.types[name];
        let TypeDefBody::Variants(variants) = &def.body else {
            unreachable!("the checker gives a variant pattern a sum type");
        };
        let by_name: HashMap<String, Ty> = def.params.iter().cloned().zip(args.clone()).collect();
        let fields = &variants[index as usize].1;
        fields
            .iter()
            .map(|t| t.subst(&by_name, &HashMap::new()))
            .collect()
    }

    /// Leaves the arm unless `a op b`.
    fn leave_unless(&mut self, op: BinOp, a: Reg, b: Reg) {
        let holds = self.fresh(&Ty::Bool);
        self.emit(Op::Bin(holds, op, a, b));
        self.leave_if(holds, false);
    }

    /// Matches each part of a value against its pattern. `take` gives the
    /// operation that reads part `i` into a register. A part that `_`
    /// takes is not read.
    fn parts(&mut self, pats: &[TPat], types: &[Ty], test: bool, take: impl Fn(Reg, u32) -> Op) {
        for (i, (pat, ty)) in pats.iter().zip(types).enumerate() {
            if matches!(pat, TPat::Wild) {
                continue;
            }
            let part = self.fresh(ty);
            self.emit(take(part, i as u32));
            self.pattern(pat, part, ty, test);
        }
    }

    /// Binds the names of `pat` to the parts of `value`, whose type is
    /// `ty`. With `test`, emits the tests first: a failed one leaves the
    /// enclosing arm (`break 0`). Without, the pattern cannot fail.
    fn pattern(&mut self, pat: &TPat, value: Reg, ty: &Ty, test: bool) {
        match pat {
            TPat::Var(name, _) => self.bind(name, value, false),
            TPat::Int(n, lit_ty) if test => {
                let lit = self.int(*n, lit_ty);
                self.leave_unless(BinOp::Eq, value, lit);
            }
            TPat::Bool(b) if test => self.leave_if(value, !*b),
            TPat::Str(s) if test => {
                let lit = self.constant(Const::Str(s.clone()), &Ty::Str);
                self.leave_unless(BinOp::Eq, value, lit);
            }
            // A pattern that cannot fail tests nothing.
            TPat::Wild | TPat::Int(..) | TPat::Bool(_) | TPat::Str(_) => {}
            TPat::Ctor { index, args, .. } => {
                if test {
                    let is = self.fresh(&Ty::Bool);
                    self.emit(Op::IsVariant(is, value, *index));
                    self.leave_if(is, false);
                }
                let types = self.payload_types(ty, *index);
                let index = *index;
                self.parts(args, &types, test, |part, i| {
                    Op::Payload(part, value, index, i)
                });
            }
            TPat::Tuple(items) => {
                let Ty::Tuple(types) = public(ty) else {
                    unreachable!("the checker gives a tuple pattern a tuple type");
                };
                self.parts(items, types, test, |part, i| Op::Get(part, value, i));
            }
            TPat::Succ(name, k) => {
                let k = self.int(*k, ty);
                if test {
                    self.leave_unless(BinOp::Ge, value, k);
                }
                let rest = self.fresh(ty);
                self.emit(Op::Bin(rest, BinOp::Sub, value, k));
                self.bind(name, rest, false);
            }
        }
    }

    /// `e?`: the value inside a `Some` or an `Ok`; a `None` or an `Err`
    /// is returned from the function, as a value of its result type.
    fn try_(&mut self, inner: &TExpr, ty: &Ty) -> Reg {
        let value = self.now(inner);
        let is_option = matches!(public(&inner.ty), Ty::Named(name, _) if name == "Option");
        let pass = if is_option { SOME } else { OK };
        let fail = 1 - pass;
        let ret = self.ret.clone();
        let is = self.fresh(&Ty::Bool);
        self.emit(Op::IsVariant(is, value, pass));
        let leave = self.nested(|lw| {
            let mut fields = Vec::new();
            if !is_option {
                let err_ty = lw.payload_types(&inner.ty, fail).remove(0);
                let err = lw.fresh(&err_ty);
                lw.emit(Op::Payload(err, value, fail, 0));
                fields.push(err);
            }
            let out = lw.fresh(&ret);
            lw.emit(Op::Variant(out, fail, fields));
            lw.emit(Op::Ret(out));
        });
        self.emit(Op::If(is, Vec::new(), leave));
        let dst = self.fresh(ty);
        self.emit(Op::Payload(dst, value, pass, 0));
        dst
    }

    /// A `fun`: a function of the module, and a `closure` over the
    /// locals it uses from outside.
    fn fun(&mut self, params: &[(String, Ty)], body: &TExpr, ty: &Ty) -> Reg {
        let name = format!("{}${}", self.owner, self.lifted);
        self.lifted += 1;
        self.frames.push(Frame::default());
        let mut own = Vec::new();
        for (param, param_ty) in params {
            let reg = self.fresh(param_ty);
            self.bind(param, reg, false);
            own.push(reg);
        }
        let ops = self.nested(|lw| {
            let value = lw.now(body);
            lw.emit(Op::Ret(value));
        });
        let frame = self.frames.pop().expect("pushed above");
        let mut all: Vec<Reg> = frame.caps.iter().map(|c| c.2).collect();
        all.extend(own);
        self.fns.push(Func {
            name: name.clone(),
            total: false,
            tool: false,
            export: false,
            effects: crate::effect::of(body, &self.effects),
            params: all,
            regs: frame.regs,
            ret: body.ty.clone(),
            body: ops,
            requires: Vec::new(),
            result: None,
            ensures: Vec::new(),
        });
        let captured = frame.caps.iter().map(|c| c.1).collect();
        let dst = self.fresh(ty);
        self.emit(Op::Closure(dst, name, captured));
        dst
    }
}
