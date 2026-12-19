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
use crate::types::Ty;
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
                // The loop may run no times.
                Ok(Some(written))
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
