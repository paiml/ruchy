//! A check of the shape of the IR, for the tests of everything that
//! makes or changes it. It holds that:
//!
//! - every register read has been written on every path to the read;
//! - every `break` names an enclosing `block`, `loop` or `for`;
//! - nothing follows a `ret` or a `break` in its list;
//! - a function body returns on every path, and a contract returns on
//!   none and leaves its register written;
//! - the condition of an `if` is a `Bool`;
//! - a call names a function of the module and gives it as many
//!   arguments as it has parameters, and a `closure` gives no more;
//! - a function names no built-in and no function with an effect it has
//!   not itself, and a contract names none with any;
//! - a contract reads no register written outside it that can hold a
//!   function.
//!
//! It does not check the types of the operands.

use crate::effect::Effects;
use crate::ir::{Cond, Func, Module, Op, Reg};
use crate::stack;
use crate::types::{Size, Ty};
use std::collections::{BTreeMap, HashMap, HashSet};

/// The registers written so far, or `None` where control cannot be.
type Flow = Option<Vec<bool>>;

/// What two paths that meet have both written.
fn meet(a: Flow, b: Flow) -> Flow {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.iter().zip(&b).map(|(x, y)| *x && *y).collect()),
        (a, None) => a,
        (None, b) => b,
    }
}

struct Verify<'a> {
    func: &'a Func,
    /// The number of parameters of each function of the module.
    arity: &'a HashMap<&'a str, usize>,
    /// The effects of each function of the module.
    effects: &'a HashMap<&'a str, Effects>,
    types: &'a BTreeMap<String, crate::types::TypeDef>,
    /// In a contract, the registers written before it.
    outside: Option<Vec<bool>>,
    /// The effects an operation may have where the check is now.
    allowed: Effects,
    /// What was written at the `break`s out of each open `block`, `loop`
    /// or `for`, innermost last.
    exits: Vec<Flow>,
}

/// The register an operation writes, and those it reads.
pub(crate) fn parts(op: &Op) -> (Option<Reg>, Vec<Reg>) {
    let (dst, reads) = match op {
        Op::Const(d, _) | Op::FnRef(d, _) | Op::PrimRef(d, _) => (d, Vec::new()),
        Op::Move(d, a)
        | Op::Un(d, _, a)
        | Op::Get(d, a, _)
        | Op::IsVariant(d, a, _)
        | Op::Payload(d, a, _, _)
        | Op::Len(d, a) => (d, vec![*a]),
        Op::Bin(d, _, a, b) | Op::Index(d, a, b) | Op::SetField(d, a, _, b) => (d, vec![*a, *b]),
        Op::SetIndex(d, a, i, v) => (d, vec![*a, *i, *v]),
        Op::Call(d, _, args)
        | Op::Prim(d, _, args)
        | Op::Closure(d, _, args)
        | Op::Tuple(d, args)
        | Op::Variant(d, _, args)
        | Op::Record(d, args)
        | Op::List(d, args) => (d, args.clone()),
        Op::CallReg(d, f, args) => {
            let mut all = vec![*f];
            all.extend(args);
            (d, all)
        }
        Op::If(c, ..) => return (None, vec![*c]),
        Op::For(_, lo, hi, _) => return (None, vec![*lo, *hi]),
        Op::Ret(a) => return (None, vec![*a]),
        Op::Block(_) | Op::Loop(_) | Op::Break(_) => return (None, Vec::new()),
    };
    (Some(*dst), reads)
}

impl Verify<'_> {
    fn err<T>(&self, msg: String) -> Result<T, String> {
        Err(format!("{}: {msg}", self.func.name))
    }

    fn ops(&mut self, ops: &[Op], mut flow: Flow) -> Result<Flow, String> {
        for op in ops {
            let Some(written) = flow else {
                return self.err("an operation follows a `ret` or a `break`".to_string());
            };
            flow = self.op(op, written)?;
        }
        Ok(flow)
    }

    /// A list that is left only by its `break`s or by its end.
    fn breakable(&mut self, ops: &[Op], written: Vec<bool>) -> Result<(Flow, Flow), String> {
        self.exits.push(None);
        let end = self.ops(ops, Some(written))?;
        let exits = self.exits.pop().expect("pushed above");
        Ok((end, exits))
    }

    fn calls(&self, op: &Op) -> Result<(), String> {
        let (name, given, exact) = match op {
            Op::Call(_, name, args) => (name, args.len(), true),
            Op::Closure(_, name, caps) => (name, caps.len(), false),
            Op::FnRef(_, name) => (name, 0, false),
            _ => return Ok(()),
        };
        match self.arity.get(name.as_str()) {
            None => self.err(format!("`{name}` is not a function of the module")),
            Some(n) if given > *n || (exact && given != *n) => {
                self.err(format!("`{name}` has {n} parameters and is given {given}"))
            }
            Some(_) => Ok(()),
        }
    }

    fn pure_enough(&self, op: &Op) -> Result<(), String> {
        let (name, has) = match op {
            Op::Prim(_, name, _) | Op::PrimRef(_, name) => (name, crate::prelude::effects(name)),
            Op::Call(_, name, _) | Op::FnRef(_, name) | Op::Closure(_, name, _) => {
                let has = self.effects.get(name.as_str()).copied();
                (name, has.unwrap_or_default())
            }
            _ => return Ok(()),
        };
        if has.within(self.allowed) {
            return Ok(());
        }
        self.err(format!(
            "`{name}` is `{has}`, where only `{}` is allowed",
            self.allowed
        ))
    }

    /// The registers of one operation: each is one of the function's,
    /// and each read has been written and may be read here.
    fn reads(&self, reads: &[Reg], dst: Option<Reg>, written: &[bool]) -> Result<(), String> {
        for reg in reads.iter().chain(&dst) {
            if *reg as usize >= written.len() {
                return self.err(format!("register {reg} is not one of the function's"));
            }
        }
        if let Some(reg) = reads.iter().find(|r| !written[**r as usize]) {
            return self.err(format!("register {reg} is read before it is written"));
        }
        let handed_in = |r: &&Reg| {
            let outside = self.outside.as_ref().is_some_and(|o| o[**r as usize]);
            outside && self.func.regs[**r as usize].holds_fn(self.types)
        };
        if let Some(reg) = reads.iter().find(handed_in) {
            return self.err(format!(
                "a contract reads register {reg}, which can hold a function from outside it"
            ));
        }
        Ok(())
    }

    fn op(&mut self, op: &Op, mut written: Vec<bool>) -> Result<Flow, String> {
        let (dst, reads) = parts(op);
        self.reads(&reads, dst, &written)?;
        self.calls(op)?;
        self.pure_enough(op)?;
        if let Some(dst) = dst {
            written[dst as usize] = true;
            return Ok(Some(written));
        }
        match op {
            Op::If(c, then, other) => {
                if self.func.regs[*c as usize] != Ty::Bool {
                    return self.err(format!("register {c}, an `if` condition, is not a Bool"));
                }
                let then = self.ops(then, Some(written.clone()))?;
                let other = self.ops(other, Some(written))?;
                Ok(meet(then, other))
            }
            Op::Block(ops) => {
                let (end, exits) = self.breakable(ops, written)?;
                Ok(meet(end, exits))
            }
            Op::Loop(ops) => Ok(self.breakable(ops, written)?.1),
            Op::For(var, _, _, ops) => {
                if *var as usize >= written.len() {
                    return self.err(format!("register {var} is not one of the function's"));
                }
                let mut inside = written.clone();
                inside[*var as usize] = true;
                self.breakable(ops, inside)?;
                // The loop may run no times, and what its counter holds
                // after it is not said.
                let mut after = written;
                after[*var as usize] = false;
                Ok(Some(after))
            }
            Op::Break(n) => {
                let depth = (*n as usize).checked_add(1);
                let Some(at) = depth.and_then(|d| self.exits.len().checked_sub(d)) else {
                    return self.err(format!("`break {n}` has nothing to leave"));
                };
                let so_far = self.exits[at].take();
                self.exits[at] = meet(so_far, Some(written));
                Ok(None)
            }
            // `ret`: every other operation writes a register.
            _ => Ok(None),
        }
    }

    fn cond(&mut self, cond: &Cond, written: &[bool]) -> Result<(), String> {
        if has_ret(&cond.ops) {
            return self.err("a contract returns".to_string());
        }
        let allowed = std::mem::replace(&mut self.allowed, Effects::PURE);
        self.outside = Some(written.to_vec());
        let end = self.ops(&cond.ops, Some(written.to_vec()));
        self.allowed = allowed;
        self.outside = None;
        let end = end?;
        let holds = cond.holds as usize;
        match end {
            Some(w) if w.get(holds) == Some(&true) && self.func.regs[holds] == Ty::Bool => Ok(()),
            _ => self.err("a contract does not leave a Bool".to_string()),
        }
    }

    fn func(&mut self) -> Result<(), String> {
        let f = self.func;
        let mut written = vec![false; f.regs.len()];
        for p in &f.params {
            match written.get_mut(*p as usize) {
                Some(slot) => *slot = true,
                None => return self.err(format!("register {p} is not one of the function's")),
            }
        }
        for cond in &f.requires {
            self.cond(cond, &written)?;
        }
        if self.ops(&f.body, Some(written.clone()))?.is_some() {
            return self.err("the body can end without a `ret`".to_string());
        }
        if let Some(result) = f.result {
            match written.get_mut(result as usize) {
                Some(slot) => *slot = true,
                None => return self.err(format!("register {result} is not one of the function's")),
            }
        }
        for cond in &f.ensures {
            self.cond(cond, &written)?;
        }
        Ok(())
    }
}

fn has_ret(ops: &[Op]) -> bool {
    ops.iter().any(|op| match op {
        Op::Ret(_) => true,
        Op::If(_, a, b) => has_ret(a) || has_ret(b),
        Op::Block(a) | Op::Loop(a) | Op::For(_, _, _, a) => has_ret(a),
        _ => false,
    })
}

impl Module {
    /// Whether the module has the shape described at the top of this
    /// file, and if not, the first thing found wrong.
    pub fn verify(&self) -> Result<(), String> {
        let arity: HashMap<&str, usize> = self
            .fns
            .iter()
            .map(|f| (f.name.as_str(), f.params.len()))
            .collect();
        if arity.len() != self.fns.len() {
            return Err("two functions have one name".to_string());
        }
        let effects: HashMap<&str, Effects> = self
            .fns
            .iter()
            .map(|f| (f.name.as_str(), f.effects))
            .collect();
        // Operations nest as deep as the source does.
        stack::deep(|| {
            for func in &self.fns {
                let mut v = Verify {
                    func,
                    arity: &arity,
                    effects: &effects,
                    allowed: func.effects,
                    types: &self.types,
                    outside: None,
                    exits: Vec::new(),
                };
                v.func()?;
            }
            Ok(())
        })
    }
}

/// Strip an outer `secret` wrapper for base-type checks in typed IR.
fn unsecret(t: &Ty) -> &Ty {
    match t {
        Ty::Secret(inner) => inner,
        other => other,
    }
}

fn is_numeric(t: &Ty) -> bool {
    match unsecret(t) {
        Ty::Int | Ty::Nat | Ty::F64 | Ty::F32 | Ty::Fin(_) => true,
        Ty::Vec(elem, _) => is_numeric(elem),
        _ => false,
    }
}

fn is_index_ty(t: &Ty) -> bool {
    matches!(unsecret(t), Ty::Int | Ty::Nat | Ty::Fin(_))
}

fn is_int_or_nat(t: &Ty) -> bool {
    matches!(unsecret(t), Ty::Int | Ty::Nat | Ty::Fin(_))
}

/// Whether a value of the type `from` is one of the type `to` also in its
/// size: a `Fin` comes from nothing but a `Fin` of the same size, and a
/// vector of a stated length from none of another.
fn sized(to: &Ty, from: &Ty) -> bool {
    match (unsecret(to), unsecret(from)) {
        (Ty::Fin(n), other) => matches!(other, Ty::Fin(m) if m == n),
        (Ty::Vec(to, n), Ty::Vec(from, m)) => {
            sized(to, from) && !matches!((n, m), (Size::Const(n), Size::Const(m)) if n != m)
        }
        (Ty::Tuple(to), Ty::Tuple(from)) => to.iter().zip(from).all(|(to, from)| sized(to, from)),
        _ => true,
    }
}

fn same_base(a: &Ty, b: &Ty) -> bool {
    match (unsecret(a), unsecret(b)) {
        (Ty::Fin(_), Ty::Nat) | (Ty::Nat, Ty::Fin(_)) | (Ty::Fin(_), Ty::Fin(_)) => true,
        (Ty::Vec(ea, _), Ty::Vec(eb, _)) => same_base(ea, eb),
        (Ty::Tuple(xs), Ty::Tuple(ys)) => {
            xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| same_base(x, y))
        }
        (Ty::Named(nx, xs), Ty::Named(ny, ys)) => {
            nx == ny && xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| same_base(x, y))
        }
        (Ty::Fn(px, rx), Ty::Fn(py, ry)) => {
            px.len() == py.len()
                && px.iter().zip(py).all(|(x, y)| same_base(x, y))
                && same_base(rx, ry)
        }
        (x, y) => x == y,
    }
}

fn is_signed_numeric(t: &Ty) -> bool {
    match unsecret(t) {
        Ty::Int | Ty::F64 | Ty::F32 => true,
        Ty::Vec(elem, _) => is_signed_numeric(elem),
        _ => false,
    }
}

fn verify_op_types(
    func: &Func,
    op: &Op,
    sigs: &HashMap<&str, &Func>,
    types: &BTreeMap<String, crate::types::TypeDef>,
) -> Result<(), String> {
    use crate::ast::{BinOp, UnOp};
    use crate::ir::Const;
    use crate::types::TypeDefBody;
    let err = |m: String| Err(format!("{}: type error: {m}", func.name));
    let reg = |r: Reg| &func.regs[r as usize];

    match op {
        Op::Const(d, c) => {
            let ok = matches!(
                (c, unsecret(reg(*d))),
                (Const::Int(_), Ty::Int)
                    | (Const::Nat(_), Ty::Nat)
                    | (Const::F64(_), Ty::F64)
                    | (Const::F32(_), Ty::F32)
                    | (Const::Bool(_), Ty::Bool)
                    | (Const::Str(_), Ty::Str)
            );
            if !ok {
                return err(format!(
                    "const does not match destination register r{d} ({})",
                    reg(*d)
                ));
            }
        }
        Op::Move(d, a) => {
            if !same_base(reg(*d), reg(*a)) || !sized(reg(*d), reg(*a)) {
                return err(format!(
                    "move r{d} ({}) <- r{a} ({}) mismatch",
                    reg(*d),
                    reg(*a)
                ));
            }
        }
        Op::Bin(d, bop, a, b) => {
            let (ta, tb, td) = (reg(*a), reg(*b), reg(*d));
            if !same_base(ta, tb) {
                return err(format!("binop operands r{a} ({ta}) and r{b} ({tb}) differ"));
            }
            match bop {
                BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => {
                    if !is_numeric(ta) || !same_base(td, ta) || matches!(unsecret(td), Ty::Fin(_)) {
                        return err(format!(
                            "arithmetic binop expects numeric matching dst, got {ta} -> {td}"
                        ));
                    }
                }
                BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                    if !is_numeric(ta) || *unsecret(td) != Ty::Bool {
                        return err(format!(
                            "ordering binop expects numeric -> Bool, got {ta} -> {td}"
                        ));
                    }
                }
                BinOp::Eq | BinOp::Ne => {
                    if *unsecret(td) != Ty::Bool {
                        return err(format!("equality binop expects Bool dst, got {td}"));
                    }
                }
                BinOp::And | BinOp::Or => {
                    return err("`And`/`Or` must be lowered to `If` before IR".to_string());
                }
            }
        }
        Op::Un(d, uop, a) => {
            let (ta, td) = (reg(*a), reg(*d));
            match uop {
                UnOp::Neg => {
                    if !is_signed_numeric(ta) || !same_base(td, ta) {
                        return err(format!(
                            "unary neg expects signed numeric, got {ta} -> {td}"
                        ));
                    }
                }
                UnOp::Not => {
                    if *unsecret(ta) != Ty::Bool || *unsecret(td) != Ty::Bool {
                        return err(format!("unary not expects Bool -> Bool, got {ta} -> {td}"));
                    }
                }
            }
        }
        Op::Call(d, name, args) => {
            if let Some(callee) = sigs.get(name.as_str()) {
                if args.len() != callee.params.len() {
                    return err(format!("call `{name}` arity mismatch"));
                }
                for (arg, param) in args.iter().zip(&callee.params) {
                    if !same_base(reg(*arg), &callee.regs[*param as usize]) {
                        return err(format!(
                            "call `{name}` arg r{arg} ({}) != param ({})",
                            reg(*arg),
                            callee.regs[*param as usize]
                        ));
                    }
                }
                if !same_base(reg(*d), &callee.ret) {
                    return err(format!(
                        "call `{name}` dst r{d} ({}) != return ({})",
                        reg(*d),
                        callee.ret
                    ));
                }
            }
        }
        Op::CallReg(d, f, args) => match unsecret(reg(*f)) {
            Ty::Fn(ps, ret) => {
                if args.len() != ps.len() {
                    return err(format!(
                        "call_reg arity mismatch: {} vs {}",
                        args.len(),
                        ps.len()
                    ));
                }
                for (arg, pt) in args.iter().zip(ps) {
                    if !same_base(reg(*arg), pt) {
                        return err(format!("call_reg arg r{arg} ({}) != ({pt})", reg(*arg)));
                    }
                }
                if !same_base(reg(*d), ret) {
                    return err(format!("call_reg dst r{d} ({}) != ({ret})", reg(*d)));
                }
            }
            other => return err(format!("call_reg target r{f} is {other}, not Fn")),
        },
        Op::FnRef(d, _) | Op::PrimRef(d, _) | Op::Closure(d, _, _) => {
            if !matches!(unsecret(reg(*d)), Ty::Fn(_, _)) {
                return err(format!("function value dst r{d} is {}, not Fn", reg(*d)));
            }
        }
        Op::Tuple(d, args) => match unsecret(reg(*d)) {
            Ty::Tuple(ts) if ts.len() == args.len() => {
                for (a, t) in args.iter().zip(ts) {
                    if !same_base(reg(*a), t) {
                        return err(format!("tuple elem r{a} ({}) != ({t})", reg(*a)));
                    }
                }
            }
            other => {
                return err(format!(
                    "tuple dst r{d} ({other}) does not match {} args",
                    args.len()
                ))
            }
        },
        Op::List(d, args) => match unsecret(reg(*d)) {
            Ty::Vec(elem, size) => {
                if matches!(size, Size::Const(n) if *n != args.len() as u64) {
                    return err(format!("list of {} into r{d} ({})", args.len(), reg(*d)));
                }
                for a in args {
                    if !same_base(reg(*a), elem) {
                        return err(format!("list elem r{a} ({}) != ({elem})", reg(*a)));
                    }
                }
            }
            other => return err(format!("list dst r{d} is {other}, not Vec")),
        },
        Op::Len(d, a) => {
            if !matches!(unsecret(reg(*a)), Ty::Vec(_, _) | Ty::Str) {
                return err(format!("len operand r{a} is {}, not Vec or Str", reg(*a)));
            }
            if *unsecret(reg(*d)) != Ty::Nat {
                return err(format!("len dst r{d} is {}, not Nat", reg(*d)));
            }
        }
        Op::Index(d, a, i) => {
            if !is_index_ty(reg(*i)) {
                return err(format!("index r{i} is {}, not Int/Nat/Fin", reg(*i)));
            }
            match unsecret(reg(*a)) {
                Ty::Vec(elem, _) => {
                    if !same_base(reg(*d), elem) {
                        return err(format!("index dst r{d} ({}) != elem ({elem})", reg(*d)));
                    }
                }
                Ty::Str => {
                    if !same_base(reg(*d), &Ty::Nat) {
                        return err(format!("index dst r{d} ({}) != Nat for Str", reg(*d)));
                    }
                }
                other => return err(format!("index target r{a} is {other}, not Vec or Str")),
            }
        }
        Op::SetIndex(d, a, i, v) => {
            if !is_index_ty(reg(*i)) {
                return err(format!("set_index r{i} is {}, not Int/Nat/Fin", reg(*i)));
            }
            match unsecret(reg(*a)) {
                Ty::Vec(elem, _) => {
                    if !same_base(reg(*v), elem) {
                        return err(format!("set_index val r{v} ({}) != elem ({elem})", reg(*v)));
                    }
                    if !same_base(reg(*d), reg(*a)) {
                        return err(format!(
                            "set_index dst r{d} ({}) != vec ({})",
                            reg(*d),
                            reg(*a)
                        ));
                    }
                }
                other => return err(format!("set_index target r{a} is {other}, not Vec")),
            }
        }
        Op::Get(d, a, idx) => match unsecret(reg(*a)) {
            Ty::Tuple(ts) => match ts.get(*idx as usize) {
                Some(t) if same_base(reg(*d), t) => {}
                Some(t) => return err(format!("tuple get dst r{d} ({}) != ({t})", reg(*d))),
                None => return err(format!("tuple field {idx} out of bounds")),
            },
            Ty::Named(n, _) => {
                if let Some(def) = types.get(n) {
                    if let TypeDefBody::Record(fields) = &def.body {
                        if (*idx as usize) >= fields.len() {
                            return err(format!("record `{n}` field {idx} out of bounds"));
                        }
                    }
                }
            }
            other => return err(format!("get target r{a} is {other}, not Tuple or Record")),
        },
        Op::SetField(d, a, idx, _) => {
            if !same_base(reg(*d), reg(*a)) {
                return err(format!("set_field dst r{d} ({}) != ({})", reg(*d), reg(*a)));
            }
            match unsecret(reg(*a)) {
                Ty::Tuple(ts) if (*idx as usize) < ts.len() => {}
                Ty::Named(n, _) => {
                    if let Some(def) = types.get(n) {
                        if let TypeDefBody::Record(fields) = &def.body {
                            if (*idx as usize) >= fields.len() {
                                return err(format!("record `{n}` set_field {idx} out of bounds"));
                            }
                        }
                    }
                }
                other => return err(format!("set_field target r{a} is {other}")),
            }
        }
        Op::IsVariant(d, a, idx) => {
            if *unsecret(reg(*d)) != Ty::Bool {
                return err(format!("is_variant dst r{d} is {}, not Bool", reg(*d)));
            }
            match unsecret(reg(*a)) {
                Ty::Named(n, _) => {
                    if let Some(def) = types.get(n) {
                        if let TypeDefBody::Variants(vars) = &def.body {
                            if (*idx as usize) >= vars.len() {
                                return err(format!("variant `{n}` tag {idx} out of bounds"));
                            }
                        }
                    }
                }
                other => return err(format!("is_variant target r{a} is {other}, not Named")),
            }
        }
        Op::Payload(_, a, vidx, fidx) => match unsecret(reg(*a)) {
            Ty::Named(n, _) => {
                if let Some(def) = types.get(n) {
                    if let TypeDefBody::Variants(vars) = &def.body {
                        match vars.get(*vidx as usize) {
                            Some((_, fields)) if (*fidx as usize) < fields.len() => {}
                            _ => {
                                return err(format!("payload `{n}` ({vidx},{fidx}) out of bounds"))
                            }
                        }
                    }
                }
            }
            other => return err(format!("payload target r{a} is {other}, not Named")),
        },
        Op::Variant(d, vidx, args) => match unsecret(reg(*d)) {
            Ty::Named(n, _) => {
                if let Some(def) = types.get(n) {
                    if let TypeDefBody::Variants(vars) = &def.body {
                        match vars.get(*vidx as usize) {
                            Some((_, fields)) if fields.len() == args.len() => {}
                            _ => return err(format!("variant `{n}` tag {vidx} arity mismatch")),
                        }
                    }
                }
            }
            other => return err(format!("variant dst r{d} is {other}, not Named")),
        },
        Op::Record(d, args) => match unsecret(reg(*d)) {
            Ty::Named(n, _) => {
                if let Some(def) = types.get(n) {
                    if let TypeDefBody::Record(fields) = &def.body {
                        if fields.len() != args.len() {
                            return err(format!("record `{n}` arity mismatch"));
                        }
                    }
                }
            }
            other => return err(format!("record dst r{d} is {other}, not Named")),
        },
        Op::Prim(d, name, _) => {
            if matches!(unsecret(reg(*d)), Ty::Fin(_)) && name != "fin" {
                return err(format!(
                    "prim `{name}` cannot produce Fin register r{d} ({})",
                    reg(*d)
                ));
            }
        }
        Op::If(c, then, other) => {
            if *unsecret(reg(*c)) != Ty::Bool {
                return err(format!("if cond r{c} is {}, not Bool", reg(*c)));
            }
            for o in then.iter().chain(other) {
                verify_op_types(func, o, sigs, types)?;
            }
        }
        Op::Block(ops) | Op::Loop(ops) => {
            for o in ops {
                verify_op_types(func, o, sigs, types)?;
            }
        }
        Op::For(var, lo, hi, ops) => {
            let (tv, tl, th) = (reg(*var), reg(*lo), reg(*hi));
            if !is_int_or_nat(tv) || !same_base(tv, tl) || !same_base(tv, th) {
                return err(format!("for bounds mismatch: var={tv}, lo={tl}, hi={th}"));
            }
            for o in ops {
                verify_op_types(func, o, sigs, types)?;
            }
        }
        Op::Break(_) => {}
        Op::Ret(a) => {
            if !same_base(reg(*a), &func.ret) {
                return err(format!("ret r{a} ({}) != func ret ({})", reg(*a), func.ret));
            }
        }
    }
    Ok(())
}

fn collect_vec_sizes(t: &Ty, out: &mut HashSet<String>) {
    match t {
        Ty::Vec(elem, Size::Param(s)) => {
            out.insert(s.clone());
            collect_vec_sizes(elem, out);
        }
        Ty::Vec(elem, _) | Ty::Secret(elem) => collect_vec_sizes(elem, out),
        Ty::Tuple(ts) | Ty::Named(_, ts) => {
            for item in ts {
                collect_vec_sizes(item, out);
            }
        }
        Ty::Fn(ps, r) => {
            for p in ps {
                collect_vec_sizes(p, out);
            }
            collect_vec_sizes(r, out);
        }
        _ => {}
    }
}

fn collect_fin_sizes(t: &Ty, out: &mut HashSet<String>) {
    match t {
        Ty::Fin(Size::Param(s)) => {
            out.insert(s.clone());
        }
        Ty::Vec(elem, _) | Ty::Secret(elem) => collect_fin_sizes(elem, out),
        Ty::Tuple(ts) | Ty::Named(_, ts) => {
            for item in ts {
                collect_fin_sizes(item, out);
            }
        }
        Ty::Fn(ps, r) => {
            for p in ps {
                collect_fin_sizes(p, out);
            }
            collect_fin_sizes(r, out);
        }
        _ => {}
    }
}

// Any `Op::Prim(d, "fin", _)` producing `Fin s` witnesses size parameter `s`
// via the runtime `i < v.len()` check (e.g. after `let ⟨n, d⟩ := xs`).
fn collect_fin_witnesses(ops: &[Op], regs: &[Ty], out: &mut HashSet<String>) {
    for op in ops {
        match op {
            Op::Prim(d, name, _) if name == "fin" => {
                if let Some(ty) = regs.get(*d as usize) {
                    if let Ty::Fin(Size::Param(s)) = unsecret(ty) {
                        out.insert(s.clone());
                    }
                }
            }
            Op::If(_, t, e) => {
                collect_fin_witnesses(t, regs, out);
                collect_fin_witnesses(e, regs, out);
            }
            Op::Block(b) | Op::Loop(b) | Op::For(_, _, _, b) => {
                collect_fin_witnesses(b, regs, out);
            }
            _ => {}
        }
    }
}

fn written_by_fin(ops: &[Op], target: u32) -> bool {
    ops.iter().any(|op| match op {
        Op::Prim(d, name, _) if *d == target && name == "fin" => true,
        Op::If(_, t, e) => written_by_fin(t, target) || written_by_fin(e, target),
        Op::Block(b) | Op::Loop(b) | Op::For(_, _, _, b) => written_by_fin(b, target),
        _ => false,
    })
}

fn collect_calls_and_escapes(
    ops: &[Op],
    caller_idx: usize,
    fn_indices: &HashMap<&str, usize>,
    callers: &mut [Vec<(usize, Vec<Reg>)>],
    escaped: &mut HashSet<usize>,
) {
    for op in ops {
        match op {
            Op::Call(_, name, args) => {
                if let Some(&callee_idx) = fn_indices.get(name.as_str()) {
                    callers[callee_idx].push((caller_idx, args.clone()));
                }
            }
            Op::FnRef(_, name) | Op::Closure(_, name, _) => {
                if let Some(&callee_idx) = fn_indices.get(name.as_str()) {
                    escaped.insert(callee_idx);
                }
            }
            Op::If(_, t, e) => {
                collect_calls_and_escapes(t, caller_idx, fn_indices, callers, escaped);
                collect_calls_and_escapes(e, caller_idx, fn_indices, callers, escaped);
            }
            Op::Block(b) | Op::Loop(b) | Op::For(_, _, _, b) => {
                collect_calls_and_escapes(b, caller_idx, fn_indices, callers, escaped);
            }
            _ => {}
        }
    }
}

/// Match `param_ty` against `arg_ty` for a `Fin(Size::Param(size_param))`
/// parameter. Every occurrence of `Fin size_param` in `param_ty` must match a
/// `Fin` argument of the same concrete or parametric size; occurrences inside
/// `Fn` types or mismatched shapes are rejected.
fn bind_fin_size(param_ty: &Ty, arg_ty: &Ty, size_param: &str, bound: &mut Option<Size>) -> bool {
    match (unsecret(param_ty), unsecret(arg_ty)) {
        (Ty::Fin(Size::Param(p)), Ty::Fin(actual)) if p == size_param => {
            if !matches!(actual, Size::Const(_) | Size::Param(_)) {
                return false;
            }
            match bound {
                None => {
                    *bound = Some(actual.clone());
                    true
                }
                Some(prev) => prev == actual,
            }
        }
        (Ty::Fin(Size::Param(p)), _) if p == size_param => false,
        (Ty::Vec(pe, _), Ty::Vec(ae, _)) => bind_fin_size(pe, ae, size_param, bound),
        (Ty::Tuple(ps), Ty::Tuple(as_)) if ps.len() == as_.len() => ps
            .iter()
            .zip(as_)
            .all(|(p, a)| bind_fin_size(p, a, size_param, bound)),
        (Ty::Named(pn, ps), Ty::Named(an, as_)) if pn == an && ps.len() == as_.len() => ps
            .iter()
            .zip(as_)
            .all(|(p, a)| bind_fin_size(p, a, size_param, bound)),
        (Ty::Fn(pps, pr), _) => {
            let mut nested = HashSet::new();
            for p in pps {
                collect_fin_sizes(p, &mut nested);
            }
            collect_fin_sizes(pr, &mut nested);
            !nested.contains(size_param)
        }
        (p, _) => {
            let mut nested = HashSet::new();
            collect_fin_sizes(p, &mut nested);
            !nested.contains(size_param)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum GroundEdge {
    Const,
    Param(usize, String),
}

fn bind_call_site_fin_size(
    callee: &Func,
    caller: &Func,
    caller_idx: usize,
    args: &[Reg],
    size_param: &str,
) -> Option<GroundEdge> {
    if args.len() != callee.params.len() {
        return None;
    }
    let mut bound: Option<Size> = None;
    for (param, arg) in callee.params.iter().zip(args) {
        if !bind_fin_size(
            &callee.regs[*param as usize],
            &caller.regs[*arg as usize],
            size_param,
            &mut bound,
        ) {
            return None;
        }
    }
    match bound {
        Some(Size::Const(_)) => Some(GroundEdge::Const),
        Some(Size::Param(t)) => Some(GroundEdge::Param(caller_idx, t)),
        _ => None,
    }
}

fn collect_caller_fin_edges(
    module: &Module,
    callee: &Func,
    size_param: &str,
    callers: &[(usize, Vec<Reg>)],
) -> Option<Vec<GroundEdge>> {
    let mut edges = Vec::with_capacity(callers.len());
    for (caller_idx, args) in callers {
        let edge = bind_call_site_fin_size(
            callee,
            &module.fns[*caller_idx],
            *caller_idx,
            args,
            size_param,
        )?;
        edges.push(edge);
    }
    Some(edges)
}

fn edge_in_set(edge: &GroundEdge, set: &HashSet<(usize, String)>) -> bool {
    match edge {
        GroundEdge::Const => true,
        GroundEdge::Param(c, t) => set.contains(&(*c, t.clone())),
    }
}

fn prune_ungrounded_fin_sizes(
    local: &[HashSet<String>],
    candidates: &HashMap<(usize, String), Vec<GroundEdge>>,
    valid: &mut HashSet<(usize, String)>,
) {
    loop {
        let to_remove: Vec<(usize, String)> = valid
            .iter()
            .filter(|(i, s)| {
                !local[*i].contains(s)
                    && !candidates[&(*i, s.clone())]
                        .iter()
                        .all(|e| edge_in_set(e, valid))
            })
            .cloned()
            .collect();
        if to_remove.is_empty() {
            break;
        }
        for key in to_remove {
            valid.remove(&key);
        }
    }
}

fn well_founded_fin_sizes(
    local: &[HashSet<String>],
    candidates: &HashMap<(usize, String), Vec<GroundEdge>>,
    valid: &HashSet<(usize, String)>,
) -> HashSet<(usize, String)> {
    let mut reached: HashSet<(usize, String)> = valid
        .iter()
        .filter(|(i, s)| {
            local[*i].contains(s)
                || candidates[&(*i, s.clone())]
                    .iter()
                    .any(|e| matches!(e, GroundEdge::Const))
        })
        .cloned()
        .collect();
    loop {
        let newly: Vec<(usize, String)> = valid
            .iter()
            .filter(|key| {
                !reached.contains(*key) && candidates[*key].iter().any(|e| edge_in_set(e, &reached))
            })
            .cloned()
            .collect();
        if newly.is_empty() {
            break;
        }
        for key in newly {
            reached.insert(key);
        }
    }
    reached
}

fn collect_fin_candidates(
    module: &Module,
    local: &[HashSet<String>],
    callers: &[Vec<(usize, Vec<Reg>)>],
    escaped: &HashSet<usize>,
) -> HashMap<(usize, String), Vec<GroundEdge>> {
    let mut candidates = HashMap::new();
    for (i, f) in module.fns.iter().enumerate() {
        if f.name == "main" || f.export || f.tool || escaped.contains(&i) || callers[i].is_empty() {
            continue;
        }
        let mut needed = HashSet::new();
        for ty in &f.regs {
            collect_fin_sizes(ty, &mut needed);
        }
        for s in needed {
            if !local[i].contains(&s) {
                if let Some(edges) = collect_caller_fin_edges(module, f, &s, &callers[i]) {
                    candidates.insert((i, s), edges);
                }
            }
        }
    }
    candidates
}

/// Compute for every function in `module` the set of `Fin(Size::Param(s))`
/// size parameters that are grounded either locally (by a `Vec(_, Param(s))`
/// or a `fin` call) or interprocedurally (every direct caller supplies
/// consistently sized `Fin` arguments, the function is not an entry point or
/// indirectly referenced, and the caller chain is well-founded).
fn grounded_fin_sizes(module: &Module) -> Vec<HashSet<String>> {
    let n = module.fns.len();
    let fn_indices: HashMap<&str, usize> = module
        .fns
        .iter()
        .enumerate()
        .map(|(i, f)| (f.name.as_str(), i))
        .collect();

    let mut local: Vec<HashSet<String>> = vec![HashSet::new(); n];
    let mut callers: Vec<Vec<(usize, Vec<Reg>)>> = vec![Vec::new(); n];
    let mut escaped: HashSet<usize> = HashSet::new();

    for (i, f) in module.fns.iter().enumerate() {
        for ty in f.regs.iter().chain(std::iter::once(&f.ret)) {
            collect_vec_sizes(ty, &mut local[i]);
        }
        collect_fin_witnesses(&f.body, &f.regs, &mut local[i]);
        collect_calls_and_escapes(&f.body, i, &fn_indices, &mut callers, &mut escaped);
        for c in f.requires.iter().chain(&f.ensures) {
            collect_calls_and_escapes(&c.ops, i, &fn_indices, &mut callers, &mut escaped);
        }
    }

    let candidates = collect_fin_candidates(module, &local, &callers, &escaped);

    let mut valid: HashSet<(usize, String)> = local
        .iter()
        .enumerate()
        .flat_map(|(i, set)| set.iter().map(move |s| (i, s.clone())))
        .chain(candidates.keys().cloned())
        .collect();

    loop {
        prune_ungrounded_fin_sizes(&local, &candidates, &mut valid);
        let reached = well_founded_fin_sizes(&local, &candidates, &valid);
        if reached.len() == valid.len() {
            break;
        }
        valid = reached;
    }

    let mut grounded = vec![HashSet::new(); n];
    for (i, s) in valid {
        grounded[i].insert(s);
    }
    grounded
}

fn verify_fn_fin_scopes(f: &Func, grounded: &HashSet<String>) -> Result<(), String> {
    for (idx, ty) in f.regs.iter().enumerate() {
        let mut fin_sizes = HashSet::new();
        collect_fin_sizes(ty, &mut fin_sizes);
        for s in fin_sizes {
            if !grounded.contains(&s) && !written_by_fin(&f.body, idx as u32) {
                return Err(format!(
                    "{}: register r{idx} has forged Fin size parameter `{s}` with no backing Vec (pass a Vec of length `{s}` as a parameter)",
                    f.name
                ));
            }
        }
    }
    Ok(())
}

impl Module {
    /// Strict proof-carrying typed-IR verifier: runs structural `verify()`
    /// plus operand/result type verification across all 26 `Op` variants
    /// and `Vec T n` / `Fin n` size-parameter scope verification.
    pub fn verify_types(&self) -> Result<(), String> {
        self.verify()?;
        let sigs: HashMap<&str, &Func> = self.fns.iter().map(|f| (f.name.as_str(), f)).collect();
        let grounded = grounded_fin_sizes(self);
        for (fn_idx, f) in self.fns.iter().enumerate() {
            verify_fn_fin_scopes(f, &grounded[fn_idx])?;
            for c in f.requires.iter().chain(&f.ensures) {
                for op in &c.ops {
                    verify_op_types(f, op, &sigs, &self.types)?;
                }
            }
            for op in &f.body {
                verify_op_types(f, op, &sigs, &self.types)?;
            }
        }
        Ok(())
    }
}
