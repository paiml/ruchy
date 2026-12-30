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
use std::collections::{BTreeMap, HashMap};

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

/// Strip outer `secret` wrappers for base-type checks in typed IR.
fn unsecret(mut t: &Ty) -> &Ty {
    while let Ty::Secret(inner) = t {
        t = inner;
    }
    t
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
        (Ty::Tuple(to), Ty::Tuple(from)) => {
            to.len() == from.len() && to.iter().zip(from).all(|(to, from)| sized(to, from))
        }
        (Ty::Named(nx, xs), Ty::Named(ny, ys)) => {
            nx == ny && xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| sized(x, y))
        }
        (Ty::Fn(px, rx), Ty::Fn(py, ry)) => {
            px.len() == py.len() && px.iter().zip(py).all(|(x, y)| sized(x, y)) && sized(rx, ry)
        }
        _ => true,
    }
}

fn contains_fin(t: &Ty, types: &BTreeMap<String, crate::types::TypeDef>) -> bool {
    contains_fin_in(t, types, &mut Vec::new())
}

fn contains_fin_in<'a>(
    t: &'a Ty,
    types: &'a BTreeMap<String, crate::types::TypeDef>,
    seen: &mut Vec<&'a str>,
) -> bool {
    match unsecret(t) {
        Ty::Fin(_) => true,
        Ty::Vec(elem, _) => contains_fin_in(elem, types, seen),
        Ty::Tuple(ts) => ts.iter().any(|x| contains_fin_in(x, types, seen)),
        Ty::Fn(ps, r) => {
            ps.iter().any(|x| contains_fin_in(x, types, seen)) || contains_fin_in(r, types, seen)
        }
        Ty::Named(name, args) => {
            args.iter().any(|x| contains_fin_in(x, types, seen))
                || typedef_contains_fin(name, types, seen)
        }
        _ => false,
    }
}

fn typedef_contains_fin<'a>(
    name: &'a str,
    types: &'a BTreeMap<String, crate::types::TypeDef>,
    seen: &mut Vec<&'a str>,
) -> bool {
    if seen.contains(&name) {
        return false;
    }
    seen.push(name);
    match types.get(name).map(|def| &def.body) {
        Some(crate::types::TypeDefBody::Record(fields)) => fields
            .iter()
            .any(|(_, ft)| contains_fin_in(ft, types, seen)),
        Some(crate::types::TypeDefBody::Variants(vars)) => vars
            .iter()
            .any(|(_, fs)| fs.iter().any(|ft| contains_fin_in(ft, types, seen))),
        None => false,
    }
}

fn bind_size_param<'a>(p: &'a str, actual: &Size, bindings: &mut Vec<(&'a str, Size)>) -> bool {
    if !matches!(actual, Size::Const(_) | Size::Param(_)) {
        return false;
    }
    if let Some((_, prev)) = bindings.iter().find(|(k, _)| *k == p) {
        prev == actual
    } else {
        bindings.push((p, actual.clone()));
        true
    }
}

fn unify_vec_sizes<'a>(cs: &'a Size, as_: &Size, bindings: &mut Vec<(&'a str, Size)>) -> bool {
    match (cs, as_) {
        (Size::Const(cn), Size::Const(an)) => cn == an,
        (Size::Param(p), Size::Const(_) | Size::Param(_)) => bind_size_param(p, as_, bindings),
        _ => true,
    }
}

fn unify_call_fin_sizes<'a>(
    callee_ty: &'a Ty,
    caller_ty: &Ty,
    bindings: &mut Vec<(&'a str, Size)>,
    is_ret: bool,
) -> bool {
    match (unsecret(callee_ty), unsecret(caller_ty)) {
        (Ty::Fin(Size::Const(cn)), Ty::Fin(Size::Const(an))) => cn == an,
        (Ty::Fin(Size::Param(p)), Ty::Fin(actual)) => bind_size_param(p, actual, bindings),
        (Ty::Fin(_), _) => false,
        (_, Ty::Fin(_)) if is_ret => false,
        (Ty::Vec(ce, cs), Ty::Vec(ae, as_)) => {
            unify_vec_sizes(cs, as_, bindings) && unify_call_fin_sizes(ce, ae, bindings, is_ret)
        }
        (Ty::Tuple(cs), Ty::Tuple(as_)) if cs.len() == as_.len() => cs
            .iter()
            .zip(as_)
            .all(|(c, a)| unify_call_fin_sizes(c, a, bindings, is_ret)),
        (Ty::Named(cn, cs), Ty::Named(an, as_)) if cn == an && cs.len() == as_.len() => cs
            .iter()
            .zip(as_)
            .all(|(c, a)| unify_call_fin_sizes(c, a, bindings, is_ret)),
        (Ty::Fn(cps, cr), Ty::Fn(aps, ar)) if cps.len() == aps.len() => {
            cps.iter()
                .zip(aps)
                .all(|(c, a)| unify_call_fin_sizes(c, a, bindings, is_ret))
                && unify_call_fin_sizes(cr, ar, bindings, is_ret)
        }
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

fn verify_fin_prim(
    func: &Func,
    d: Reg,
    args: &[Reg],
    existential_fins: &[String],
) -> Result<(), String> {
    let err = |m: String| Err(format!("{}: type error: {m}", func.name));
    let reg = |r: Reg| &func.regs[r as usize];
    if args.len() != 2 {
        return err(format!("prim `fin` expects 2 args, got {}", args.len()));
    }
    let Ty::Fin(fin_size) = unsecret(reg(d)) else {
        return err(format!("prim `fin` dst r{d} is {}, not Fin", reg(d)));
    };
    if !matches!(fin_size, Size::Const(_) | Size::Param(_)) {
        return err(format!(
            "prim `fin` dst r{d} has non-concrete Fin size {fin_size}"
        ));
    }
    let vec_ok = match unsecret(reg(args[0])) {
        Ty::Vec(_, vec_size) if vec_size == fin_size => true,
        Ty::Vec(_, Size::Unknown) => {
            matches!(fin_size, Size::Param(s) if existential_fins.iter().any(|e| e == s))
        }
        _ => false,
    };
    if !vec_ok {
        return err(format!(
            "prim `fin` vector r{} ({}) does not match dst r{d} ({})",
            args[0],
            reg(args[0]),
            reg(d)
        ));
    }
    if !matches!(unsecret(reg(args[1])), Ty::Nat | Ty::Fin(_)) {
        return err(format!(
            "prim `fin` index r{} is {}, not Nat",
            args[1],
            reg(args[1])
        ));
    }
    Ok(())
}

fn verify_prim_op(
    func: &Func,
    d: Reg,
    name: &str,
    args: &[Reg],
    types: &BTreeMap<String, crate::types::TypeDef>,
    existential_fins: &[String],
) -> Result<(), String> {
    if name == "fin" {
        return verify_fin_prim(func, d, args, existential_fins);
    }
    let dst = &func.regs[d as usize];
    if contains_fin(dst, types) && !prim_preserves_fin(name, dst, args, &func.regs) {
        return Err(format!(
            "{}: type error: prim `{name}` cannot produce Fin register r{d} ({dst})",
            func.name
        ));
    }
    Ok(())
}

fn prim_preserves_fin(name: &str, dst: &Ty, args: &[Reg], regs: &[Ty]) -> bool {
    let reg = |r: Reg| &regs[r as usize];
    match name {
        "map" if args.len() == 2 => {
            matches!(
                (unsecret(reg(args[0])), unsecret(reg(args[1])), unsecret(dst)),
                (Ty::Fn(ps, ret), Ty::Vec(_, in_sz), Ty::Vec(out_el, out_sz))
                    if ps.len() == 1
                        && (in_sz == out_sz || matches!(out_sz, Size::Unknown))
                        && same_base(out_el, ret)
                        && sized(out_el, ret)
            )
        }
        "fold" if args.len() == 3 => matches!(
            unsecret(reg(args[0])),
            Ty::Fn(ps, ret)
                if ps.len() == 2
                    && same_base(dst, reg(args[1]))
                    && sized(dst, reg(args[1]))
                    && same_base(dst, ret)
                    && sized(dst, ret)
        ),
        "fill" if args.len() == 2 => matches!(
            unsecret(dst),
            Ty::Vec(out_el, _)
                if same_base(out_el, reg(args[1])) && sized(out_el, reg(args[1]))
        ),
        _ => false,
    }
}

fn verify_bin_op(
    func: &Func,
    d: Reg,
    bop: &crate::ast::BinOp,
    a: Reg,
    b: Reg,
) -> Result<(), String> {
    use crate::ast::BinOp;
    let err = |m: String| Err(format!("{}: type error: {m}", func.name));
    let (ta, tb, td) = (
        &func.regs[a as usize],
        &func.regs[b as usize],
        &func.regs[d as usize],
    );
    if !same_base(ta, tb) {
        return err(format!("binop operands r{a} ({ta}) and r{b} ({tb}) differ"));
    }
    let ok = match bop {
        BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => {
            is_numeric(ta) && same_base(td, ta) && !matches!(unsecret(td), Ty::Fin(_))
        }
        BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
            is_numeric(ta) && *unsecret(td) == Ty::Bool
        }
        BinOp::Eq | BinOp::Ne => *unsecret(td) == Ty::Bool,
        BinOp::And | BinOp::Or => {
            return err("`And`/`Or` must be lowered to `If` before IR".to_string());
        }
    };
    if !ok {
        return err(format!("binop type mismatch: {ta} -> {td}"));
    }
    Ok(())
}

fn verify_call_op(
    func: &Func,
    d: Reg,
    name: &str,
    args: &[Reg],
    sigs: &HashMap<&str, &Func>,
) -> Result<(), String> {
    let Some(callee) = sigs.get(name) else {
        return Ok(());
    };
    let err = |m: String| Err(format!("{}: type error: {m}", func.name));
    let reg = |r: Reg| &func.regs[r as usize];
    if args.len() != callee.params.len() {
        return err(format!("call `{name}` arity mismatch"));
    }
    let mut size_bindings: Vec<(&str, Size)> = Vec::new();
    for (arg, param) in args.iter().zip(&callee.params) {
        let param_ty = &callee.regs[*param as usize];
        if !same_base(reg(*arg), param_ty)
            || !unify_call_fin_sizes(param_ty, reg(*arg), &mut size_bindings, false)
        {
            return err(format!(
                "call `{name}` arg r{arg} ({}) != param ({param_ty})",
                reg(*arg),
            ));
        }
    }
    if !same_base(reg(d), &callee.ret)
        || !unify_call_fin_sizes(&callee.ret, reg(d), &mut size_bindings, true)
    {
        return err(format!(
            "call `{name}` dst r{d} ({}) != return ({})",
            reg(d),
            callee.ret
        ));
    }
    Ok(())
}

fn verify_call_reg_op(func: &Func, d: Reg, f: Reg, args: &[Reg]) -> Result<(), String> {
    let err = |m: String| Err(format!("{}: type error: {m}", func.name));
    let reg = |r: Reg| &func.regs[r as usize];
    let Ty::Fn(ps, ret) = unsecret(reg(f)) else {
        return err(format!("call_reg target r{f} is {}, not Fn", reg(f)));
    };
    if args.len() != ps.len() {
        return err(format!(
            "call_reg arity mismatch: {} vs {}",
            args.len(),
            ps.len()
        ));
    }
    for (arg, pt) in args.iter().zip(ps) {
        if !same_base(reg(*arg), pt) || !sized(pt, reg(*arg)) {
            return err(format!("call_reg arg r{arg} ({}) != ({pt})", reg(*arg)));
        }
    }
    if !same_base(reg(d), ret) || !sized(reg(d), ret) {
        return err(format!("call_reg dst r{d} ({}) != ({ret})", reg(d)));
    }
    Ok(())
}

fn verify_tuple_op(func: &Func, d: Reg, args: &[Reg]) -> Result<(), String> {
    let err = |m: String| Err(format!("{}: type error: {m}", func.name));
    let reg = |r: Reg| &func.regs[r as usize];
    let Ty::Tuple(ts) = unsecret(reg(d)) else {
        return err(format!(
            "tuple dst r{d} ({}) does not match {} args",
            reg(d),
            args.len()
        ));
    };
    if ts.len() != args.len() {
        return err(format!(
            "tuple dst r{d} ({}) does not match {} args",
            reg(d),
            args.len()
        ));
    }
    for (a, t) in args.iter().zip(ts) {
        if !same_base(reg(*a), t) || !sized(t, reg(*a)) {
            return err(format!("tuple elem r{a} ({}) != ({t})", reg(*a)));
        }
    }
    Ok(())
}

fn verify_list_op(func: &Func, d: Reg, args: &[Reg]) -> Result<(), String> {
    let err = |m: String| Err(format!("{}: type error: {m}", func.name));
    let reg = |r: Reg| &func.regs[r as usize];
    let Ty::Vec(elem, size) = unsecret(reg(d)) else {
        return err(format!("list dst r{d} is {}, not Vec", reg(d)));
    };
    if matches!(size, Size::Const(n) if *n != args.len() as u64) {
        return err(format!("list of {} into r{d} ({})", args.len(), reg(d)));
    }
    for a in args {
        if !same_base(reg(*a), elem) || !sized(elem, reg(*a)) {
            return err(format!("list elem r{a} ({}) != ({elem})", reg(*a)));
        }
    }
    Ok(())
}

fn verify_len_op(func: &Func, d: Reg, a: Reg) -> Result<(), String> {
    let err = |m: String| Err(format!("{}: type error: {m}", func.name));
    let reg = |r: Reg| &func.regs[r as usize];
    if !matches!(unsecret(reg(a)), Ty::Vec(_, _) | Ty::Str) {
        return err(format!("len operand r{a} is {}, not Vec or Str", reg(a)));
    }
    if *unsecret(reg(d)) != Ty::Nat {
        return err(format!("len dst r{d} is {}, not Nat", reg(d)));
    }
    Ok(())
}

fn verify_vec_op(func: &Func, op: &Op) -> Result<(), String> {
    match op {
        Op::Tuple(d, args) => verify_tuple_op(func, *d, args),
        Op::List(d, args) => verify_list_op(func, *d, args),
        Op::Len(d, a) => verify_len_op(func, *d, *a),
        Op::Index(d, a, i) => verify_index_op(func, *d, *a, *i),
        Op::SetIndex(d, a, i, v) => verify_set_index_op(func, *d, *a, *i, *v),
        _ => Ok(()),
    }
}

fn verify_index_op(func: &Func, d: Reg, a: Reg, i: Reg) -> Result<(), String> {
    let err = |m: String| Err(format!("{}: type error: {m}", func.name));
    let reg = |r: Reg| &func.regs[r as usize];
    if !is_index_ty(reg(i)) {
        return err(format!("index r{i} is {}, not Int/Nat/Fin", reg(i)));
    }
    match unsecret(reg(a)) {
        Ty::Vec(elem, _) => {
            if !same_base(reg(d), elem) || !sized(reg(d), elem) {
                return err(format!("index dst r{d} ({}) != elem ({elem})", reg(d)));
            }
        }
        Ty::Str => {
            if !same_base(reg(d), &Ty::Nat) {
                return err(format!("index dst r{d} ({}) != Nat for Str", reg(d)));
            }
        }
        other => return err(format!("index target r{a} is {other}, not Vec or Str")),
    }
    Ok(())
}

fn verify_set_index_op(func: &Func, d: Reg, a: Reg, i: Reg, v: Reg) -> Result<(), String> {
    let err = |m: String| Err(format!("{}: type error: {m}", func.name));
    let reg = |r: Reg| &func.regs[r as usize];
    if !is_index_ty(reg(i)) {
        return err(format!("set_index r{i} is {}, not Int/Nat/Fin", reg(i)));
    }
    let Ty::Vec(elem, _) = unsecret(reg(a)) else {
        return err(format!("set_index target r{a} is {}, not Vec", reg(a)));
    };
    if !same_base(reg(v), elem) || !sized(elem, reg(v)) {
        return err(format!("set_index val r{v} ({}) != elem ({elem})", reg(v)));
    }
    if !same_base(reg(d), reg(a)) || !sized(reg(d), reg(a)) {
        return err(format!(
            "set_index dst r{d} ({}) != vec ({})",
            reg(d),
            reg(a)
        ));
    }
    Ok(())
}

fn check_record_field(
    func: &Func,
    n: &str,
    idx: u32,
    types: &BTreeMap<String, crate::types::TypeDef>,
    label: &str,
) -> Result<(), String> {
    if let Some(def) = types.get(n) {
        if let crate::types::TypeDefBody::Record(fields) = &def.body {
            if (idx as usize) >= fields.len() {
                return Err(format!(
                    "{}: type error: record `{n}` {label} {idx} out of bounds",
                    func.name
                ));
            }
        }
    }
    Ok(())
}

fn verify_get_op(
    func: &Func,
    d: Reg,
    a: Reg,
    idx: u32,
    types: &BTreeMap<String, crate::types::TypeDef>,
) -> Result<(), String> {
    let err = |m: String| Err(format!("{}: type error: {m}", func.name));
    let reg = |r: Reg| &func.regs[r as usize];
    match unsecret(reg(a)) {
        Ty::Tuple(ts) => match ts.get(idx as usize) {
            Some(t) if same_base(reg(d), t) && sized(reg(d), t) => Ok(()),
            Some(t) => err(format!("tuple get dst r{d} ({}) != ({t})", reg(d))),
            None => err(format!("tuple field {idx} out of bounds")),
        },
        Ty::Named(n, _) => check_record_field(func, n, idx, types, "field"),
        other => err(format!("get target r{a} is {other}, not Tuple or Record")),
    }
}

fn verify_set_field_op(
    func: &Func,
    d: Reg,
    a: Reg,
    idx: u32,
    types: &BTreeMap<String, crate::types::TypeDef>,
) -> Result<(), String> {
    let err = |m: String| Err(format!("{}: type error: {m}", func.name));
    let reg = |r: Reg| &func.regs[r as usize];
    if !same_base(reg(d), reg(a)) {
        return err(format!("set_field dst r{d} ({}) != ({})", reg(d), reg(a)));
    }
    match unsecret(reg(a)) {
        Ty::Tuple(ts) if (idx as usize) < ts.len() => Ok(()),
        Ty::Named(n, _) => check_record_field(func, n, idx, types, "set_field"),
        other => err(format!("set_field target r{a} is {other}")),
    }
}

fn verify_variant_op(
    func: &Func,
    op: &Op,
    types: &BTreeMap<String, crate::types::TypeDef>,
) -> Result<(), String> {
    use crate::types::TypeDefBody;
    let err = |m: String| Err(format!("{}: type error: {m}", func.name));
    let reg = |r: Reg| &func.regs[r as usize];
    let (target, vidx, check_fidx, check_arity) = match op {
        Op::IsVariant(d, a, idx) => {
            if *unsecret(reg(*d)) != Ty::Bool {
                return err(format!("is_variant dst r{d} is {}, not Bool", reg(*d)));
            }
            (*a, *idx, None, None)
        }
        Op::Payload(_, a, vidx, fidx) => (*a, *vidx, Some(*fidx), None),
        Op::Variant(d, vidx, args) => (*d, *vidx, None, Some(args.len())),
        _ => return Ok(()),
    };
    let Ty::Named(n, _) = unsecret(reg(target)) else {
        return err(format!(
            "variant target r{target} is {}, not Named",
            reg(target)
        ));
    };
    let Some(TypeDefBody::Variants(vars)) = types.get(n).map(|d| &d.body) else {
        return Ok(());
    };
    let Some((_, fields)) = vars.get(vidx as usize) else {
        return err(format!("variant `{n}` tag {vidx} out of bounds"));
    };
    if let Some(fidx) = check_fidx {
        if (fidx as usize) >= fields.len() {
            return err(format!("payload `{n}` ({vidx},{fidx}) out of bounds"));
        }
    }
    if let Some(arity) = check_arity {
        if fields.len() != arity {
            return err(format!("variant `{n}` tag {vidx} arity mismatch"));
        }
    }
    Ok(())
}

fn verify_adt_op(
    func: &Func,
    op: &Op,
    types: &BTreeMap<String, crate::types::TypeDef>,
) -> Result<(), String> {
    match op {
        Op::Get(d, a, idx) => verify_get_op(func, *d, *a, *idx, types),
        Op::SetField(d, a, idx, _) => verify_set_field_op(func, *d, *a, *idx, types),
        Op::IsVariant(..) | Op::Payload(..) | Op::Variant(..) => verify_variant_op(func, op, types),
        Op::Record(d, args) => {
            let Ty::Named(n, _) = unsecret(&func.regs[*d as usize]) else {
                return Err(format!(
                    "{}: type error: record dst r{d} is {}, not Named",
                    func.name, func.regs[*d as usize]
                ));
            };
            if let Some(crate::types::TypeDefBody::Record(fields)) = types.get(n).map(|d| &d.body) {
                if fields.len() != args.len() {
                    return Err(format!(
                        "{}: type error: record `{n}` arity mismatch",
                        func.name
                    ));
                }
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn verify_const_op(func: &Func, d: Reg, c: &crate::ir::Const) -> Result<(), String> {
    use crate::ir::Const;
    let dst = &func.regs[d as usize];
    let ok = matches!(
        (c, unsecret(dst)),
        (Const::Int(_), Ty::Int)
            | (Const::Nat(_), Ty::Nat)
            | (Const::F64(_), Ty::F64)
            | (Const::F32(_), Ty::F32)
            | (Const::Bool(_), Ty::Bool)
            | (Const::Str(_), Ty::Str)
    );
    if !ok {
        return Err(format!(
            "{}: type error: const does not match destination register r{d} ({dst})",
            func.name
        ));
    }
    Ok(())
}

fn verify_scalar_op(func: &Func, op: &Op) -> Result<(), String> {
    use crate::ast::UnOp;
    let err = |m: String| Err(format!("{}: type error: {m}", func.name));
    let reg = |r: Reg| &func.regs[r as usize];
    match op {
        Op::Const(d, c) => verify_const_op(func, *d, c),
        Op::Move(d, a) => {
            if !same_base(reg(*d), reg(*a)) || !sized(reg(*d), reg(*a)) {
                return err(format!(
                    "move r{d} ({}) <- r{a} ({}) mismatch",
                    reg(*d),
                    reg(*a)
                ));
            }
            Ok(())
        }
        Op::Bin(d, bop, a, b) => verify_bin_op(func, *d, bop, *a, *b),
        Op::Un(d, uop, a) => {
            let (ta, td) = (reg(*a), reg(*d));
            let ok = match uop {
                UnOp::Neg => is_signed_numeric(ta) && same_base(td, ta),
                UnOp::Not => *unsecret(ta) == Ty::Bool && *unsecret(td) == Ty::Bool,
            };
            if !ok {
                return err(format!("unary op type mismatch: {ta} -> {td}"));
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn verify_ops_slice(
    func: &Func,
    ops: &[Op],
    sigs: &HashMap<&str, &Func>,
    types: &BTreeMap<String, crate::types::TypeDef>,
    existential_fins: &[String],
) -> Result<(), String> {
    for o in ops {
        verify_op_types(func, o, sigs, types, existential_fins)?;
    }
    Ok(())
}

fn verify_ctrl_op(
    func: &Func,
    op: &Op,
    sigs: &HashMap<&str, &Func>,
    types: &BTreeMap<String, crate::types::TypeDef>,
    existential_fins: &[String],
) -> Result<(), String> {
    let err = |m: String| Err(format!("{}: type error: {m}", func.name));
    let reg = |r: Reg| &func.regs[r as usize];
    match op {
        Op::If(c, then, other) => {
            if *unsecret(reg(*c)) != Ty::Bool {
                return err(format!("if cond r{c} is {}, not Bool", reg(*c)));
            }
            verify_ops_slice(func, then, sigs, types, existential_fins)?;
            verify_ops_slice(func, other, sigs, types, existential_fins)
        }
        Op::Block(ops) | Op::Loop(ops) => {
            verify_ops_slice(func, ops, sigs, types, existential_fins)
        }
        Op::For(var, lo, hi, ops) => {
            let (tv, tl, th) = (reg(*var), reg(*lo), reg(*hi));
            if !is_int_or_nat(tv) || !same_base(tv, tl) || !same_base(tv, th) {
                return err(format!("for bounds mismatch: var={tv}, lo={tl}, hi={th}"));
            }
            verify_ops_slice(func, ops, sigs, types, existential_fins)
        }
        Op::Ret(a) => {
            if !same_base(reg(*a), &func.ret) || !sized(&func.ret, reg(*a)) {
                return err(format!("ret r{a} ({}) != func ret ({})", reg(*a), func.ret));
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn verify_op_types(
    func: &Func,
    op: &Op,
    sigs: &HashMap<&str, &Func>,
    types: &BTreeMap<String, crate::types::TypeDef>,
    existential_fins: &[String],
) -> Result<(), String> {
    match op {
        Op::Const(..) | Op::Move(..) | Op::Bin(..) | Op::Un(..) => verify_scalar_op(func, op),
        Op::Call(d, name, args) => verify_call_op(func, *d, name, args, sigs),
        Op::CallReg(d, f, args) => verify_call_reg_op(func, *d, *f, args),
        Op::FnRef(d, _) | Op::PrimRef(d, _) | Op::Closure(d, _, _) => {
            if !matches!(unsecret(&func.regs[*d as usize]), Ty::Fn(_, _)) {
                return Err(format!(
                    "{}: type error: function value dst r{d} is {}, not Fn",
                    func.name, func.regs[*d as usize]
                ));
            }
            Ok(())
        }
        Op::Tuple(..) | Op::List(..) | Op::Len(..) | Op::Index(..) | Op::SetIndex(..) => {
            verify_vec_op(func, op)
        }
        Op::Get(..)
        | Op::SetField(..)
        | Op::IsVariant(..)
        | Op::Payload(..)
        | Op::Variant(..)
        | Op::Record(..) => verify_adt_op(func, op, types),
        Op::Prim(d, name, args) => verify_prim_op(func, *d, name, args, types, existential_fins),
        Op::If(..) | Op::Block(..) | Op::Loop(..) | Op::For(..) | Op::Ret(_) => {
            verify_ctrl_op(func, op, sigs, types, existential_fins)
        }
        Op::Break(_) => Ok(()),
    }
}

fn push_unique(out: &mut Vec<String>, s: &str) {
    if !out.iter().any(|x| x == s) {
        out.push(s.to_string());
    }
}

/// Collect size parameters `s` for which a value of type `t` is guaranteed to
/// contain a live `Vec(_, Size::Param(s))` (covariant, non-empty product
/// positions only: never `Ty::Fn`, `Vec(_, Const(0))`, `Vec(_, Unknown)`, or
/// sum types like `Option`).
fn collect_record_vec_sizes(
    name: &str,
    args: &[Ty],
    types: &BTreeMap<String, crate::types::TypeDef>,
    seen: &mut Vec<String>,
    out: &mut Vec<String>,
) {
    if seen.iter().any(|s| s == name) {
        return;
    }
    let Some(def) = types.get(name) else {
        return;
    };
    let crate::types::TypeDefBody::Record(fields) = &def.body else {
        return;
    };
    seen.push(name.to_string());
    let tys: HashMap<String, Ty> = def
        .params
        .iter()
        .cloned()
        .zip(args.iter().cloned())
        .collect();
    let empty_sizes = HashMap::new();
    for (_, fty) in fields {
        let inst = if tys.is_empty() {
            fty.clone()
        } else {
            fty.subst(&tys, &empty_sizes)
        };
        collect_guaranteed_vec_sizes(&inst, types, seen, out);
    }
    seen.pop();
}

fn collect_guaranteed_vec_sizes(
    t: &Ty,
    types: &BTreeMap<String, crate::types::TypeDef>,
    seen: &mut Vec<String>,
    out: &mut Vec<String>,
) {
    match unsecret(t) {
        Ty::Vec(_, Size::Param(s)) => push_unique(out, s),
        Ty::Vec(elem, Size::Const(k)) if *k > 0 => {
            collect_guaranteed_vec_sizes(elem, types, seen, out);
        }
        Ty::Tuple(ts) => {
            for item in ts {
                collect_guaranteed_vec_sizes(item, types, seen, out);
            }
        }
        Ty::Named(name, args) => collect_record_vec_sizes(name, args, types, seen, out),
        _ => {}
    }
}

fn collect_fin_sizes(t: &Ty, out: &mut Vec<String>) {
    match unsecret(t) {
        Ty::Fin(Size::Param(s)) => push_unique(out, s),
        Ty::Vec(elem, _) => collect_fin_sizes(elem, out),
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

fn mentions_fin_size(t: &Ty, size_param: &str) -> bool {
    match unsecret(t) {
        Ty::Fin(Size::Param(s)) => s == size_param,
        Ty::Vec(elem, _) => mentions_fin_size(elem, size_param),
        Ty::Tuple(ts) | Ty::Named(_, ts) => ts.iter().any(|x| mentions_fin_size(x, size_param)),
        Ty::Fn(ps, r) => {
            ps.iter().any(|x| mentions_fin_size(x, size_param)) || mentions_fin_size(r, size_param)
        }
        _ => false,
    }
}

fn collect_written_regs(ops: &[Op], written: &mut [bool]) {
    for op in ops {
        if let (Some(dst), _) = parts(op) {
            if let Some(slot) = written.get_mut(dst as usize) {
                *slot = true;
            }
        }
        match op {
            Op::If(_, t, e) => {
                collect_written_regs(t, written);
                collect_written_regs(e, written);
            }
            Op::Block(b) | Op::Loop(b) | Op::For(_, _, _, b) => {
                collect_written_regs(b, written);
            }
            _ => {}
        }
    }
}

fn collect_calls_and_escapes(
    ops: &[Op],
    caller_idx: usize,
    fn_indices: &HashMap<&str, usize>,
    callers: &mut [Vec<(usize, Reg, Vec<Reg>)>],
    escaped: &mut [bool],
) {
    for op in ops {
        match op {
            Op::Call(dst, name, args) => {
                if let Some(&callee_idx) = fn_indices.get(name.as_str()) {
                    callers[callee_idx].push((caller_idx, *dst, args.clone()));
                }
            }
            Op::FnRef(_, name) | Op::Closure(_, name, _) => {
                if let Some(&callee_idx) = fn_indices.get(name.as_str()) {
                    escaped[callee_idx] = true;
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
/// `Fin` argument of the same non-zero concrete or parametric size; occurrences
/// inside `Fn` types (direct or inside `Named` definitions), mismatched outer
/// `Vec` sizes, or mismatched shapes are rejected.
fn bind_fin_actual(actual: &Size, bound: &mut Option<Size>) -> bool {
    if !matches!(actual, Size::Const(k) if *k > 0) && !matches!(actual, Size::Param(_)) {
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

fn bind_fin_size(
    param_ty: &Ty,
    arg_ty: &Ty,
    size_param: &str,
    types: &BTreeMap<String, crate::types::TypeDef>,
    bound: &mut Option<Size>,
) -> bool {
    match (unsecret(param_ty), unsecret(arg_ty)) {
        (Ty::Fin(Size::Param(p)), Ty::Fin(actual)) if p == size_param => {
            bind_fin_actual(actual, bound)
        }
        (Ty::Fin(Size::Param(p)), _) if p == size_param => false,
        (Ty::Vec(pe, ps), Ty::Vec(ae, as_)) => {
            !matches!((ps, as_), (Size::Const(a), Size::Const(b)) if a != b)
                && bind_fin_size(pe, ae, size_param, types, bound)
        }
        (Ty::Tuple(ps), Ty::Tuple(as_)) if ps.len() == as_.len() => ps
            .iter()
            .zip(as_)
            .all(|(p, a)| bind_fin_size(p, a, size_param, types, bound)),
        (Ty::Named(pn, ps), Ty::Named(an, as_)) if pn == an && ps.len() == as_.len() => {
            !(param_ty.holds_fn(types) && mentions_fin_size(param_ty, size_param))
                && ps
                    .iter()
                    .zip(as_)
                    .all(|(p, a)| bind_fin_size(p, a, size_param, types, bound))
        }
        (p, _) => !mentions_fin_size(p, size_param),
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
    dst: Reg,
    args: &[Reg],
    size_param: &str,
    types: &BTreeMap<String, crate::types::TypeDef>,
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
            types,
            &mut bound,
        ) {
            return None;
        }
    }
    // Never bind solely from `ret`; require an established parameter binding
    // and check `callee.ret` against `caller.regs[dst]` under that binding.
    bound.as_ref()?;
    if !bind_fin_size(
        &callee.ret,
        &caller.regs[dst as usize],
        size_param,
        types,
        &mut bound,
    ) {
        return None;
    }
    match bound {
        Some(Size::Const(k)) if k > 0 => Some(GroundEdge::Const),
        Some(Size::Param(t)) => Some(GroundEdge::Param(caller_idx, t)),
        _ => None,
    }
}

fn collect_caller_fin_edges(
    module: &Module,
    callee: &Func,
    size_param: &str,
    callers: &[(usize, Reg, Vec<Reg>)],
) -> Option<Vec<GroundEdge>> {
    let mut edges = Vec::with_capacity(callers.len());
    for (caller_idx, dst, args) in callers {
        let edge = bind_call_site_fin_size(
            callee,
            &module.fns[*caller_idx],
            *caller_idx,
            *dst,
            args,
            size_param,
            &module.types,
        )?;
        edges.push(edge);
    }
    Some(edges)
}

fn in_key_list(list: &[(usize, String)], idx: usize, s: &str) -> bool {
    list.iter().any(|(i, name)| *i == idx && name == s)
}

fn edge_in_list(edge: &GroundEdge, list: &[(usize, String)]) -> bool {
    match edge {
        GroundEdge::Const => true,
        GroundEdge::Param(c, t) => in_key_list(list, *c, t),
    }
}

fn find_candidate_edges<'a>(
    candidates: &'a [((usize, String), Vec<GroundEdge>)],
    idx: usize,
    s: &str,
) -> Option<&'a [GroundEdge]> {
    candidates
        .iter()
        .find(|((i, name), _)| *i == idx && name == s)
        .map(|(_, edges)| edges.as_slice())
}

fn prune_ungrounded_fin_sizes(
    local: &[Vec<String>],
    candidates: &[((usize, String), Vec<GroundEdge>)],
    valid: &mut Vec<(usize, String)>,
) {
    loop {
        let before = valid.len();
        let snapshot = valid.clone();
        valid.retain(|(i, s)| {
            local[*i].iter().any(|l| l == s)
                || find_candidate_edges(candidates, *i, s)
                    .is_some_and(|edges| edges.iter().all(|e| edge_in_list(e, &snapshot)))
        });
        if valid.len() == before {
            break;
        }
    }
}

fn well_founded_fin_sizes(
    local: &[Vec<String>],
    candidates: &[((usize, String), Vec<GroundEdge>)],
    valid: &[(usize, String)],
) -> Vec<(usize, String)> {
    let mut reached: Vec<(usize, String)> = valid
        .iter()
        .filter(|(i, s)| {
            local[*i].iter().any(|l| l == s)
                || find_candidate_edges(candidates, *i, s)
                    .is_some_and(|edges| edges.iter().any(|e| matches!(e, GroundEdge::Const)))
        })
        .cloned()
        .collect();
    loop {
        let before = reached.len();
        for (i, s) in valid {
            if !in_key_list(&reached, *i, s)
                && find_candidate_edges(candidates, *i, s)
                    .is_some_and(|edges| edges.iter().any(|e| edge_in_list(e, &reached)))
            {
                reached.push((*i, s.clone()));
            }
        }
        if reached.len() == before {
            break;
        }
    }
    reached
}

fn collect_fin_candidates(
    module: &Module,
    local: &[Vec<String>],
    callers: &[Vec<(usize, Reg, Vec<Reg>)>],
    escaped: &[bool],
) -> Vec<((usize, String), Vec<GroundEdge>)> {
    let mut candidates = Vec::new();
    for (i, f) in module.fns.iter().enumerate() {
        if f.name == "main" || f.export || f.tool || escaped[i] || callers[i].is_empty() {
            continue;
        }
        let mut needed = Vec::new();
        for ty in f.regs.iter().chain(std::iter::once(&f.ret)) {
            collect_fin_sizes(ty, &mut needed);
        }
        for s in needed {
            if !local[i].iter().any(|l| l == &s) {
                if let Some(edges) = collect_caller_fin_edges(module, f, &s, &callers[i]) {
                    candidates.push(((i, s), edges));
                }
            }
        }
    }
    candidates
}

/// Compute for every function in `module` the list of `Fin(Size::Param(s))`
/// size parameters that are grounded either locally (by a guaranteed live
/// `Vec(_, Param(s))` parameter, or a body-written existential `Vec` whose
/// size does not appear in a `Fin` parameter) or interprocedurally (every
/// direct caller supplies consistently sized `Fin` arguments and return, the
/// function is not an entry point or indirectly referenced, and the caller
/// chain is well-founded).
/// Collect pure existential size parameters `s` opened from a single
/// `Vec(_, Size::Unknown)` register (as lowered from `let ⟨s, d⟩ := xs`) via
/// `Op::Prim(d, "fin", [v, _])` targeting `Fin s`. Never allows `s` to collide
/// with any parameter's `Vec` or `Fin` size, and rejects if two different
/// `Vec(_, Size::Unknown)` registers claim the same `s`.
fn record_existential_fin(
    d: Reg,
    vec_reg: Reg,
    regs: &[Ty],
    param_sizes: &[String],
    sources: &mut Vec<(String, Option<Reg>)>,
) {
    let (Some(dst_ty), Some(vec_ty)) = (regs.get(d as usize), regs.get(vec_reg as usize)) else {
        return;
    };
    let (Ty::Fin(Size::Param(s)), Ty::Vec(_, Size::Unknown)) = (unsecret(dst_ty), unsecret(vec_ty))
    else {
        return;
    };
    if param_sizes.iter().any(|p| p == s) {
        return;
    }
    if let Some((_, prev)) = sources.iter_mut().find(|(k, _)| k == s) {
        if *prev != Some(vec_reg) {
            *prev = None;
        }
    } else {
        sources.push((s.clone(), Some(vec_reg)));
    }
}

fn collect_existential_fin_ops(
    ops: &[Op],
    regs: &[Ty],
    param_sizes: &[String],
    sources: &mut Vec<(String, Option<Reg>)>,
) {
    for op in ops {
        match op {
            Op::Prim(d, name, args) if name == "fin" && args.len() == 2 => {
                record_existential_fin(*d, args[0], regs, param_sizes, sources);
            }
            Op::If(_, t, e) => {
                collect_existential_fin_ops(t, regs, param_sizes, sources);
                collect_existential_fin_ops(e, regs, param_sizes, sources);
            }
            Op::Block(b) | Op::Loop(b) | Op::For(_, _, _, b) => {
                collect_existential_fin_ops(b, regs, param_sizes, sources);
            }
            _ => {}
        }
    }
}

fn collect_fn_local_fin_sizes(
    f: &Func,
    types: &BTreeMap<String, crate::types::TypeDef>,
    local_out: &mut Vec<String>,
    existential_out: &mut Vec<String>,
) {
    let mut seen = Vec::new();
    let mut param_fins = Vec::new();
    for &p in &f.params {
        let pty = &f.regs[p as usize];
        collect_guaranteed_vec_sizes(pty, types, &mut seen, local_out);
        collect_fin_sizes(pty, &mut param_fins);
    }
    let mut written = vec![false; f.regs.len()];
    collect_written_regs(&f.body, &mut written);
    let mut body_vecs = Vec::new();
    for (r_idx, &is_written) in written.iter().enumerate() {
        if is_written {
            collect_guaranteed_vec_sizes(&f.regs[r_idx], types, &mut seen, &mut body_vecs);
        }
    }
    for s in body_vecs {
        if !param_fins.iter().any(|pf| pf == &s) {
            push_unique(local_out, &s);
        }
    }
    let mut param_sizes = local_out.clone();
    for pf in &param_fins {
        push_unique(&mut param_sizes, pf);
    }
    let mut sources = Vec::new();
    collect_existential_fin_ops(&f.body, &f.regs, &param_sizes, &mut sources);
    for (s, src) in sources {
        if src.is_some() {
            push_unique(existential_out, &s);
            push_unique(local_out, &s);
        }
    }
}

fn grounded_fin_sizes(module: &Module) -> (Vec<Vec<String>>, Vec<Vec<String>>) {
    let n = module.fns.len();
    let fn_indices: HashMap<&str, usize> = module
        .fns
        .iter()
        .enumerate()
        .map(|(i, f)| (f.name.as_str(), i))
        .collect();

    let mut local: Vec<Vec<String>> = vec![Vec::new(); n];
    let mut existential_fins: Vec<Vec<String>> = vec![Vec::new(); n];
    let mut callers: Vec<Vec<(usize, Reg, Vec<Reg>)>> = vec![Vec::new(); n];
    let mut escaped: Vec<bool> = vec![false; n];

    for (i, f) in module.fns.iter().enumerate() {
        collect_fn_local_fin_sizes(f, &module.types, &mut local[i], &mut existential_fins[i]);
        collect_calls_and_escapes(&f.body, i, &fn_indices, &mut callers, &mut escaped);
        for c in f.requires.iter().chain(&f.ensures) {
            collect_calls_and_escapes(&c.ops, i, &fn_indices, &mut callers, &mut escaped);
        }
    }

    let candidates = collect_fin_candidates(module, &local, &callers, &escaped);

    let mut valid: Vec<(usize, String)> = local
        .iter()
        .enumerate()
        .flat_map(|(i, list)| list.iter().map(move |s| (i, s.clone())))
        .chain(candidates.iter().map(|(k, _)| k.clone()))
        .collect();

    loop {
        prune_ungrounded_fin_sizes(&local, &candidates, &mut valid);
        let reached = well_founded_fin_sizes(&local, &candidates, &valid);
        if reached.len() == valid.len() {
            break;
        }
        valid = reached;
    }

    let mut grounded = vec![Vec::new(); n];
    for (i, s) in valid {
        push_unique(&mut grounded[i], &s);
    }
    (grounded, existential_fins)
}

fn verify_fn_fin_scopes(f: &Func, grounded: &[String]) -> Result<(), String> {
    for (idx, ty) in f.regs.iter().enumerate() {
        let mut fin_sizes = Vec::new();
        collect_fin_sizes(ty, &mut fin_sizes);
        for s in fin_sizes {
            if !grounded.iter().any(|g| g == &s) {
                return Err(format!(
                    "{}: register r{idx} has forged Fin size parameter `{s}` with no backing Vec (pass a Vec of length `{s}` as a parameter)",
                    f.name
                ));
            }
        }
    }
    let mut ret_fin_sizes = Vec::new();
    collect_fin_sizes(&f.ret, &mut ret_fin_sizes);
    for s in ret_fin_sizes {
        if !grounded.iter().any(|g| g == &s) {
            return Err(format!(
                "{}: return type has forged Fin size parameter `{s}` with no backing Vec (pass a Vec of length `{s}` as a parameter)",
                f.name
            ));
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
        let (grounded, existential_fins) = grounded_fin_sizes(self);
        for (fn_idx, f) in self.fns.iter().enumerate() {
            verify_fn_fin_scopes(f, &grounded[fn_idx])?;
            for c in f.requires.iter().chain(&f.ensures) {
                for op in &c.ops {
                    verify_op_types(f, op, &sigs, &self.types, &existential_fins[fn_idx])?;
                }
            }
            for op in &f.body {
                verify_op_types(f, op, &sigs, &self.types, &existential_fins[fn_idx])?;
            }
        }
        Ok(())
    }
}
