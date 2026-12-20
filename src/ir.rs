//! The typed IR: what every back end reads.
//!
//! A function is a list of operations over typed registers. Each
//! operation takes registers and writes at most one. Control flow is
//! structured: `if`, `block`, `loop` and `for` hold operations, and
//! `break` leaves an enclosing `block`, `loop` or `for`. A register may be
//! written more than once: that is how a `let mut` local and the result
//! of an `if` or a `match` are held.
//!
//! The dump is the canonical text of a module: one operation per line,
//! registers numbered in the order they first appear (in a module that
//! `verify` accepts, the order they are defined), no source positions
//! and no local names.

use crate::ast::{BinOp, UnOp};
use crate::stack;
use crate::types::{Ty, TypeDef, TypeDefBody};
use std::collections::BTreeMap;
use std::fmt::Write;

pub type Reg = u32;

#[derive(Clone, Debug, PartialEq)]
pub struct Module {
    pub types: BTreeMap<String, TypeDef>,
    /// The functions declared, each after the `fun`s lifted out of it.
    pub fns: Vec<Func>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Func {
    pub name: String,
    pub total: bool,
    pub tool: bool,
    pub export: bool,
    /// What it can do besides compute. Written in the dump, in brackets
    /// after the header, unless it is `pure`.
    pub effects: crate::effect::Effects,
    /// The registers that hold the arguments, in order. For a lifted
    /// `fun` the captured values come first.
    pub params: Vec<Reg>,
    /// The type of each register.
    pub regs: Vec<Ty>,
    pub ret: Ty,
    /// Each ends in `Ret` on every path.
    pub body: Vec<Op>,
    pub requires: Vec<Cond>,
    /// The register that stands for the value returned in `ensures`.
    pub result: Option<Reg>,
    pub ensures: Vec<Cond>,
}

/// A contract: operations, and the `Bool` register they leave it in.
#[derive(Clone, Debug, PartialEq)]
pub struct Cond {
    pub ops: Vec<Op>,
    pub holds: Reg,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Const {
    Int(i64),
    Nat(u64),
    F64(f64),
    /// Written in the dump with `f32` after it.
    F32(f32),
    Bool(bool),
    Str(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    Const(Reg, Const),
    Move(Reg, Reg),
    /// Never `And` or `Or`: those are lowered to `If`.
    Bin(Reg, BinOp, Reg, Reg),
    Un(Reg, UnOp, Reg),
    /// A call of a declared or lifted function, by name.
    Call(Reg, String, Vec<Reg>),
    /// A call of a built-in, by name.
    Prim(Reg, String, Vec<Reg>),
    /// A call of a function value.
    CallReg(Reg, Reg, Vec<Reg>),
    /// A declared function as a value.
    FnRef(Reg, String),
    /// A built-in as a value.
    PrimRef(Reg, String),
    /// A lifted `fun` with the values it captured.
    Closure(Reg, String, Vec<Reg>),
    Tuple(Reg, Vec<Reg>),
    /// A variant, by its index in the type of the register written.
    Variant(Reg, u32, Vec<Reg>),
    /// A record, fields in the order declared.
    Record(Reg, Vec<Reg>),
    List(Reg, Vec<Reg>),
    /// A field of a tuple or a record.
    Get(Reg, Reg, u32),
    /// Whether the value is the variant with this index.
    IsVariant(Reg, Reg, u32),
    /// A field of the variant with this index, which the value is.
    Payload(Reg, Reg, u32, u32),
    Len(Reg, Reg),
    Index(Reg, Reg, Reg),
    /// The vector with one element replaced.
    SetIndex(Reg, Reg, Reg, Reg),
    /// The tuple or record with one field replaced.
    SetField(Reg, Reg, u32, Reg),
    If(Reg, Vec<Op>, Vec<Op>),
    Block(Vec<Op>),
    /// Runs its operations again and again, until a `Break`.
    Loop(Vec<Op>),
    /// Counts the first register from the second up to the third, which
    /// is not reached.
    For(Reg, Reg, Reg, Vec<Op>),
    /// Leaves the enclosing `Block`, `Loop` or `For` with this number,
    /// counted outwards from 0.
    Break(u32),
    Ret(Reg),
}

fn bin_name(op: BinOp) -> &'static str {
    match op {
        BinOp::Add => "add",
        BinOp::Sub => "sub",
        BinOp::Mul => "mul",
        BinOp::Div => "div",
        BinOp::Rem => "rem",
        BinOp::Eq => "eq",
        BinOp::Ne => "ne",
        BinOp::Lt => "lt",
        BinOp::Le => "le",
        BinOp::Gt => "gt",
        BinOp::Ge => "ge",
        BinOp::And => "and",
        BinOp::Or => "or",
    }
}

/// Writes one function, numbering its registers as they appear.
struct Dump<'a> {
    func: &'a Func,
    /// The number given to each register so far.
    seen: Vec<Option<u32>>,
    next: u32,
    out: String,
}

impl Dump<'_> {
    /// A register that is read.
    fn r(&mut self, reg: Reg) -> String {
        let slot = &mut self.seen[reg as usize];
        let n = *slot.get_or_insert(self.next);
        if n == self.next {
            self.next += 1;
        }
        format!("r{n}")
    }

    /// A register that is written: with its type the first time.
    fn w(&mut self, reg: Reg) -> String {
        let first = self.seen[reg as usize].is_none();
        let name = self.r(reg);
        if first {
            format!("{name}: {}", self.func.regs[reg as usize])
        } else {
            name
        }
    }

    fn rs(&mut self, regs: &[Reg]) -> String {
        let mut out = String::new();
        for reg in regs {
            out.push(' ');
            out += &self.r(*reg);
        }
        out
    }

    fn line(&mut self, depth: usize, text: &str) {
        let _ = writeln!(self.out, "{:depth$}{text}", "");
    }

    /// `dst = word args`, the arguments read before the result is written.
    fn set(&mut self, depth: usize, dst: Reg, word: &str, args: &[Reg]) {
        let args = self.rs(args);
        let dst = self.w(dst);
        self.line(depth, &format!("{dst} = {word}{args}"));
    }

    fn ops(&mut self, ops: &[Op], depth: usize) {
        for op in ops {
            self.op(op, depth);
        }
    }

    fn op(&mut self, op: &Op, depth: usize) {
        match op {
            Op::Const(d, c) => {
                let text = match c {
                    Const::Int(n) => n.to_string(),
                    Const::Nat(n) => n.to_string(),
                    Const::F64(x) => format!("{x:?}"),
                    Const::F32(x) => format!("{x:?}f32"),
                    Const::Bool(b) => b.to_string(),
                    Const::Str(s) => format!("{s:?}"),
                };
                self.set(depth, *d, &format!("const {text}"), &[]);
            }
            Op::Move(d, a) => self.set(depth, *d, "move", &[*a]),
            Op::Bin(d, op, a, b) => self.set(depth, *d, bin_name(*op), &[*a, *b]),
            Op::Un(d, UnOp::Neg, a) => self.set(depth, *d, "neg", &[*a]),
            Op::Un(d, UnOp::Not, a) => self.set(depth, *d, "not", &[*a]),
            Op::Call(d, name, args) => self.set(depth, *d, &format!("call {name}"), args),
            Op::Prim(d, name, args) => self.set(depth, *d, &format!("prim {name}"), args),
            Op::CallReg(d, f, args) => {
                let all: Vec<Reg> = std::iter::once(*f).chain(args.iter().copied()).collect();
                self.set(depth, *d, "callreg", &all);
            }
            Op::FnRef(d, name) => self.set(depth, *d, &format!("fnref {name}"), &[]),
            Op::PrimRef(d, name) => self.set(depth, *d, &format!("primref {name}"), &[]),
            Op::Closure(d, name, caps) => self.set(depth, *d, &format!("closure {name}"), caps),
            Op::Tuple(d, items) => self.set(depth, *d, "tuple", items),
            Op::Variant(d, index, items) => self.set(depth, *d, &format!("variant {index}"), items),
            Op::Record(d, items) => self.set(depth, *d, "record", items),
            Op::List(d, items) => self.set(depth, *d, "list", items),
            Op::Get(d, a, i) => self.set(depth, *d, &format!("get {i}"), &[*a]),
            Op::IsVariant(d, a, v) => self.set(depth, *d, &format!("isvariant {v}"), &[*a]),
            Op::Payload(d, a, v, i) => self.set(depth, *d, &format!("payload {v} {i}"), &[*a]),
            Op::Len(d, a) => self.set(depth, *d, "len", &[*a]),
            Op::Index(d, a, i) => self.set(depth, *d, "index", &[*a, *i]),
            Op::SetIndex(d, a, i, v) => self.set(depth, *d, "setindex", &[*a, *i, *v]),
            Op::SetField(d, a, i, v) => self.set(depth, *d, &format!("setfield {i}"), &[*a, *v]),
            _ => self.control(op, depth),
        }
    }

    fn control(&mut self, op: &Op, depth: usize) {
        match op {
            Op::If(c, then, other) => {
                let c = self.r(*c);
                self.line(depth, &format!("if {c}"));
                self.ops(then, depth + 2);
                if !other.is_empty() {
                    self.line(depth, "else");
                    self.ops(other, depth + 2);
                }
            }
            Op::Block(ops) => {
                self.line(depth, "block");
                self.ops(ops, depth + 2);
            }
            Op::Loop(ops) => {
                self.line(depth, "loop");
                self.ops(ops, depth + 2);
            }
            Op::For(var, lo, hi, ops) => {
                let bounds = self.rs(&[*lo, *hi]);
                let var = self.w(*var);
                self.line(depth, &format!("for {var} in{bounds}"));
                self.ops(ops, depth + 2);
            }
            Op::Break(n) => self.line(depth, &format!("break {n}")),
            Op::Ret(a) => {
                let a = self.r(*a);
                self.line(depth, &format!("ret {a}"));
            }
            // Every other operation is written by `op`.
            _ => {}
        }
    }

    fn func(&mut self) {
        let f = self.func;
        let mut head = String::new();
        for (word, on) in [("total ", f.total), ("tool ", f.tool)] {
            if on {
                head += word;
            }
        }
        let params: Vec<String> = f.params.iter().map(|p| self.w(*p)).collect();
        let _ = write!(head, "fn {}({}) -> {}", f.name, params.join(", "), f.ret);
        if !f.effects.is_pure() {
            let _ = write!(head, " [{}]", f.effects);
        }
        self.line(0, &head);
        for cond in &f.requires {
            self.cond("requires", cond);
        }
        self.line(1, "body");
        self.ops(&f.body, 2);
        for cond in &f.ensures {
            let result = f.result.map(|r| self.w(r)).unwrap_or_default();
            self.cond(&format!("ensures {result}"), cond);
        }
    }

    fn cond(&mut self, head: &str, cond: &Cond) {
        self.line(1, head.trim_end());
        self.ops(&cond.ops, 2);
        let holds = self.r(cond.holds);
        self.line(2, &format!("holds {holds}"));
    }
}

fn dump_type(name: &str, def: &TypeDef, out: &mut String) {
    let _ = write!(out, "type {name}");
    for p in &def.params {
        let _ = write!(out, " {p}");
    }
    out.push_str(" =");
    match &def.body {
        TypeDefBody::Record(fields) => {
            let fields: Vec<String> = fields.iter().map(|(n, t)| format!("{n}: {t}")).collect();
            let _ = write!(out, " {{{}}}", fields.join(", "));
        }
        TypeDefBody::Variants(vs) => {
            for (name, fields) in vs {
                let _ = write!(out, " | {name}");
                for t in fields {
                    let _ = write!(out, " ({t})");
                }
            }
        }
    }
    out.push('\n');
}

impl Func {
    /// The canonical text of the function.
    pub fn dump(&self) -> String {
        let mut d = Dump {
            func: self,
            seen: vec![None; self.regs.len()],
            next: 0,
            out: String::new(),
        };
        d.func();
        d.out
    }
}

impl Module {
    /// The canonical text of the module: its types by name, then its
    /// functions in order.
    pub fn dump(&self) -> String {
        let mut out = String::new();
        for (name, def) in &self.types {
            dump_type(name, def, &mut out);
        }
        // Operations nest as deep as the source does.
        out += &stack::deep(|| self.fns.iter().map(Func::dump).collect::<String>());
        out
    }
}
