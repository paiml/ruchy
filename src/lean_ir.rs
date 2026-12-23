//! A function as Lean reads it.
//!
//! `lean/Ruchy/Ir.lean` says what the text means, and this module writes
//! it: `program` gives a function and all it calls as a `Ruchy.Prog`. What
//! `Ir.lean` has no meaning for is refused here, so that no theorem is
//! about a program that only gets `stuck` there. `src/lean_ir_tests.rs`
//! holds that meaning to the interpreter's.

use crate::ast::{BinOp, UnOp};
use crate::ir::{Cond, Const, Func, Module, Op, Reg};
use crate::types::Ty;
use std::fmt::Write;

/// The functions `names` and every one they call, which is added to them, as
/// a term of type `Ruchy.Prog`. The error says what is not in `Ir.lean`.
pub fn program(module: &Module, names: &mut Vec<String>) -> Result<String, String> {
    let (mut out, mut done) = (String::from("["), 0);
    while let Some(name) = names.get(done).cloned() {
        let func = module.fns.iter().find(|f| f.name == name);
        let func = func.ok_or_else(|| format!("no function `{name}`"))?;
        let text = function(func, names).map_err(|e| format!("`{name}`: {e}"))?;
        out += if done == 0 { "\n  " } else { ",\n  " };
        out += &text;
        done += 1;
    }
    Ok(out + "]")
}

/// What the operands of an operation can be.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Nat,
    Int,
    Float,
    Bool,
    Str,
    Other,
}

fn kind(ty: &Ty) -> Kind {
    match ty {
        Ty::Nat | Ty::Fin(_) => Kind::Nat,
        Ty::Int => Kind::Int,
        Ty::F64 | Ty::F32 => Kind::Float,
        Ty::Bool => Kind::Bool,
        Ty::Str => Kind::Str,
        Ty::Secret(inner) => kind(inner),
        _ => Kind::Other,
    }
}

struct Print<'a> {
    func: &'a Func,
    /// The functions of the program, in the order they were first called.
    names: &'a mut Vec<String>,
    out: String,
}

fn function(func: &Func, names: &mut Vec<String>) -> Result<String, String> {
    if !func.effects.is_pure() {
        return Err("it does more than compute".to_string());
    }
    let mut p = Print {
        func,
        names,
        out: String::new(),
    };
    let _ = write!(
        p.out,
        "{{ name := {}, params := {}, body := ",
        text(&func.name),
        regs(&func.params)
    );
    p.ops(&func.body, 6)?;
    p.conds("requires", &func.requires)?;
    if let Some(result) = func.result {
        let _ = write!(p.out, ",\n    result := {result}");
    }
    p.conds("ensures", &func.ensures)?;
    Ok(p.out + " }")
}

/// A name in quotes.
fn text(name: &str) -> String {
    let mut out = String::from("\"");
    for c in name.chars() {
        match c {
            ' '..='~' if c != '"' && c != '\\' => out.push(c),
            // Lean reads a letter that is not ASCII as it is.
            _ if !c.is_ascii() => out.push(c),
            _ => {
                let _ = write!(out, "\\x{:02x}", c as u32);
            }
        }
    }
    out + "\""
}

fn regs(regs: &[Reg]) -> String {
    let all: Vec<String> = regs.iter().map(Reg::to_string).collect();
    format!("[{}]", all.join(", "))
}

fn bin(op: BinOp) -> Result<&'static str, String> {
    Ok(match op {
        BinOp::Add => ".add",
        BinOp::Sub => ".sub",
        BinOp::Mul => ".mul",
        BinOp::Div => ".div",
        BinOp::Rem => ".rem",
        BinOp::Eq => ".eq",
        BinOp::Ne => ".ne",
        BinOp::Lt => ".lt",
        BinOp::Le => ".le",
        BinOp::Gt => ".gt",
        BinOp::Ge => ".ge",
        BinOp::And | BinOp::Or => return Err("`and` or `or` as one operation".to_string()),
    })
}

/// A constant, as a `Ruchy.Val`.
fn constant(c: &Const) -> String {
    match c {
        Const::Int(n) => format!(".int ({n})"),
        Const::Nat(n) => format!(".nat {n}"),
        Const::F64(x) => format!(".f64 0x{:016x}", x.to_bits()),
        Const::F32(x) => format!(".f32 0x{:08x}", x.to_bits()),
        Const::Bool(b) => format!(".bool {b}"),
        Const::Str(s) => {
            let bytes: Vec<String> = s.bytes().map(|b| b.to_string()).collect();
            format!(".str [{}]", bytes.join(", "))
        }
    }
}

impl Print<'_> {
    fn conds(&mut self, name: &str, conds: &[Cond]) -> Result<(), String> {
        if conds.is_empty() {
            return Ok(());
        }
        let _ = write!(self.out, ",\n    {name} := [");
        for (n, cond) in conds.iter().enumerate() {
            self.out += if n == 0 {
                "{ ops := "
            } else {
                ",\n      { ops := "
            };
            self.ops(&cond.ops, 8)?;
            let _ = write!(self.out, ", reg := {} }}", cond.holds);
        }
        self.out.push(']');
        Ok(())
    }

    /// A list of operations, one per line.
    fn ops(&mut self, ops: &[Op], depth: usize) -> Result<(), String> {
        self.out.push('[');
        for (n, op) in ops.iter().enumerate() {
            let comma = if n == 0 { "" } else { "," };
            let _ = write!(self.out, "{comma}\n{:depth$}", "");
            self.op(op, depth)?;
        }
        self.out.push(']');
        Ok(())
    }

    fn kind(&self, reg: Reg) -> Kind {
        self.func.regs.get(reg as usize).map_or(Kind::Other, kind)
    }

    /// Whether `Ruchy.bin` has a meaning for the two operands.
    fn known(&self, op: BinOp, a: Reg, b: Reg) -> Result<(), String> {
        let whole = matches!(op, BinOp::Eq | BinOp::Ne);
        let fine = match (self.kind(a), self.kind(b)) {
            (Kind::Nat, Kind::Nat) | (Kind::Int, Kind::Int) => true,
            (Kind::Float, Kind::Float) => op != BinOp::Rem,
            (Kind::Bool, Kind::Bool) | (Kind::Str, Kind::Str) => whole,
            _ => false,
        };
        let ty = &self.func.regs[a as usize];
        fine.then_some(())
            .ok_or_else(|| format!("{} of two `{ty}`", bin(op).unwrap_or("?")))
    }

    fn op(&mut self, op: &Op, depth: usize) -> Result<(), String> {
        let line = match op {
            Op::Const(d, c) => format!(".const {d} ({})", constant(c)),
            Op::Move(d, a) => format!(".move {d} {a}"),
            Op::Bin(d, op, a, b) => {
                self.known(*op, *a, *b)?;
                format!(".bin {d} {} {a} {b}", bin(*op)?)
            }
            Op::Un(d, op, a) => match (op, self.kind(*a)) {
                (UnOp::Not, Kind::Bool) => format!(".un {d} .not {a}"),
                (UnOp::Neg, Kind::Int | Kind::Float) => format!(".un {d} .neg {a}"),
                _ => return Err(format!("`{op:?}` of `{}`", self.func.regs[*a as usize])),
            },
            Op::Call(d, name, args) => {
                if !self.names.contains(name) {
                    self.names.push(name.clone());
                }
                format!(".call {d} {} {}", text(name), regs(args))
            }
            Op::Prim(d, name, args) => format!(".prim {d} {} {}", text(name), regs(args)),
            Op::CallReg(..) | Op::FnRef(..) | Op::PrimRef(..) | Op::Closure(..) => {
                return Err("a function as a value".to_string())
            }
            Op::Tuple(d, items) | Op::Record(d, items) | Op::List(d, items) => {
                format!(".agg {d} {}", regs(items))
            }
            Op::Variant(d, tag, items) => format!(".variant {d} {tag} {}", regs(items)),
            Op::Get(d, a, i) => format!(".get {d} {a} {i}"),
            Op::IsVariant(d, a, tag) => format!(".isVariant {d} {a} {tag}"),
            Op::Payload(d, a, tag, i) => format!(".payload {d} {a} {tag} {i}"),
            Op::Len(d, a) => format!(".len {d} {a}"),
            Op::Index(d, a, i) => format!(".index {d} {a} {i}"),
            Op::SetIndex(d, a, i, v) => format!(".setIndex {d} {a} {i} {v}"),
            Op::SetField(d, a, i, v) => format!(".setField {d} {a} {i} {v}"),
            Op::Break(n) => format!(".brk {n}"),
            Op::Ret(a) => format!(".ret {a}"),
            Op::If(..) | Op::Block(_) | Op::Loop(_) | Op::For(..) => {
                return self.nested(op, depth + 2)
            }
        };
        self.out += &line;
        Ok(())
    }

    /// An operation that holds others.
    fn nested(&mut self, op: &Op, depth: usize) -> Result<(), String> {
        match op {
            Op::If(c, yes, no) => {
                let _ = write!(self.out, ".ite {c} ");
                self.ops(yes, depth)?;
                self.out.push(' ');
                self.ops(no, depth)
            }
            Op::Block(body) => {
                self.out += ".block ";
                self.ops(body, depth)
            }
            Op::Loop(body) => {
                self.out += ".loop ";
                self.ops(body, depth)
            }
            Op::For(i, lo, hi, body) => {
                let int = match self.kind(*i) {
                    Kind::Nat => false,
                    Kind::Int => true,
                    _ => return Err("a `for` that counts something else".to_string()),
                };
                let _ = write!(self.out, ".for_ {int} {i} {lo} {hi} ");
                self.ops(body, depth)
            }
            _ => Err("an operation that holds no others".to_string()),
        }
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
#[path = "lean_ir_tests.rs"]
mod tests;
