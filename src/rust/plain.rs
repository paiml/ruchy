//! One function written as the body of an ordinary Rust function: what
//! `ruchy replace` puts into a Rust file.
//!
//! [`super::emit`] writes a whole program with its own values and faults.
//! This file writes what a person would write by hand: numbers are
//! numbers, a vector parameter is a slice, a value used once is written
//! where it is used, and there is no `unsafe`. A fault of the interpreter
//! is a panic here. A NaN may be any NaN.
//!
//! What it cannot write it refuses, by name: records, sum types, strings,
//! function values, calls of other functions, `ensures`, and vectors that
//! are returned or whose length is not known here.

mod blocks;
mod lanes;

use super::plain_expr::{Expr, UNARY};
use super::plain_prims::PrimCx;
use super::{inner, R};
use crate::ast::{BinOp, UnOp};
use crate::ir::{Func, Op, Reg};
use crate::ordered::{Map, Set};
use crate::regs::RegSet;
use crate::types::Ty;
use std::collections::HashSet;

/// How a loop over parts of slices is to be written.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Lanes {
    /// As any other loop.
    #[default]
    Plain,
    /// Over `chunks_exact`.
    Chunks,
    /// Over `chunks_exact`, in a function of its own.
    Apart,
    /// Over `chunks_exact`, and the sums go through `black_box` after it.
    Held,
    /// A sum of small whole numbers, by blocks that a small type can add.
    Blocks,
}

/// How a body is to be written.
#[derive(Clone, Default)]
pub(crate) struct Style {
    /// `min`, `max` and `clamp` by constants as plain comparisons.
    pub fixed_bounds: bool,
    pub lanes: Lanes,
    /// Attributes a function of the body needs, whole lines.
    pub attributes: String,
    /// Built-ins the Rust file already has: the name here, the name there.
    pub have: Map<String, String>,
    /// The parameters that are, or hold, a smaller whole number than the
    /// `u64` of a `Nat`: the name, and the type in Rust.
    pub small: Map<String, &'static str>,
    /// Whether the function returns a `usize` for a `Nat`.
    pub to_usize: bool,
}

/// The body of `f` without its braces, its parameters called `params`.
pub(crate) fn body(f: &Func, params: &[String], style: &Style) -> R<String> {
    if !f.ensures.is_empty() {
        return Err("`ensures` cannot be written as plain Rust yet".into());
    }
    let mut w = Writer::new(f, params, style);
    for (k, ty) in f.regs.iter().enumerate() {
        let reg = k as Reg;
        let vector = f.params.contains(&reg) && slice(ty)
            || only_param(f, reg)
            || w.arrays.contains_key(&reg);
        if !(scalar(ty) || *ty == Ty::unit() || vector) {
            return Err(format!(
                "a value of type `{ty}` cannot be written as plain Rust yet"
            ));
        }
    }
    for (reg, name) in f.params.iter().zip(params) {
        if let (true, Some(item)) = (scalar(w.ty(*reg)), style.small.get(name)) {
            let wide = Expr::name(name).widened(item);
            w.line(&format!("let {name} = {};", wide.text));
        }
    }
    for cond in &f.requires {
        w.list(&cond.ops, &Tail::None)?;
        let holds = w.take(cond.holds);
        w.line(&format!(
            "assert!({}, \"`requires` does not hold\");",
            holds.text
        ));
    }
    w.list(&f.body, &Tail::Result)?;
    let mut out = w.prims.helpers()?;
    out += &w.helpers;
    out += &w.out;
    for name in &w.still {
        let is = |word: &str| format!("{word} {name}: u64 = ");
        out = out.replace(&is("let mut"), &is("let"));
    }
    Ok(out)
}

pub(crate) fn scalar(ty: &Ty) -> bool {
    matches!(ty, Ty::Int | Ty::Nat | Ty::F64 | Ty::F32 | Ty::Bool)
}

pub(crate) fn slice(ty: &Ty) -> bool {
    matches!(ty, Ty::Vec(item, _) if scalar(item))
}

/// Whether every write of a vector register is a move of a parameter, so
/// that it is another name for it.
fn only_param(f: &Func, reg: Reg) -> bool {
    fn ok(ops: &[Op], f: &Func, reg: Reg) -> bool {
        ops.iter().all(|op| {
            let writes = crate::verify::parts(op).0 == Some(reg);
            let named = matches!(op, Op::Move(_, from) if f.params.contains(from));
            (!writes || named) && inner(op).into_iter().all(|ops| ok(ops, f, reg))
        })
    }
    slice(&f.regs[reg as usize]) && ok(&f.body, f, reg)
}

/// The name of a scalar type in Rust.
pub(crate) fn rust_type(ty: &Ty) -> &'static str {
    match ty {
        Ty::Int => "i64",
        Ty::Nat => "u64",
        Ty::F64 => "f64",
        Ty::F32 => "f32",
        _ => "bool",
    }
}

/// What the end of a list of operations is for.
enum Tail {
    /// Nothing: statements only.
    None,
    /// The end of the function: a `ret` there needs no `return`.
    Result,
    /// The value of an `if`, which goes to this register.
    Value(Reg),
}

struct Writer<'a> {
    f: &'a Func,
    writes: Vec<u32>,
    reads: Vec<u32>,
    /// The registers written where they are read, and only there.
    inline: RegSet,
    names: Map<Reg, Expr>,
    /// Expressions not written yet, in the order they were computed.
    pending: Vec<(Reg, Expr)>,
    declared: RegSet,
    taken: Set<String>,
    count: u32,
    /// The register the next operation passes on as it is.
    passed: Option<Reg>,
    /// The blocks and loops around: the label, and whether it is a loop.
    around: Vec<(String, bool)>,
    /// The registers only one `if` writes, as its value.
    single: RegSet,
    /// The registers written once, as this number.
    numbers: Map<Reg, u64>,
    /// The registers that are arrays, and their lengths.
    arrays: Map<Reg, u64>,
    /// The registers that are a `usize` and only the place of an element.
    places: RegSet,
    window: Option<lanes::Window>,
    /// The sum of a block, in a loop over blocks.
    block: Option<blocks::Sum>,
    /// The places in a slice that no operation left in the body moves on.
    still: Vec<String>,
    /// What is read after each of the lists around, or on their next turn.
    live: Vec<Set<Reg>>,
    /// Functions for loops, and how many.
    helpers: String,
    helpers_made: u32,
    /// The name of the last one.
    helper: String,
    prims: PrimCx<'a>,
    out: String,
}

impl<'a> Writer<'a> {
    fn new(f: &'a Func, params: &[String], style: &'a Style) -> Self {
        let mut w = Writer {
            f,
            writes: vec![0; f.regs.len()],
            reads: vec![0; f.regs.len()],
            inline: HashSet::default(),
            names: Map::new(),
            pending: Vec::new(),
            declared: HashSet::default(),
            taken: params.iter().chain(style.have.values()).cloned().collect(),
            count: 0,
            passed: None,
            around: Vec::new(),
            single: HashSet::default(),
            numbers: Map::new(),
            arrays: Map::new(),
            places: HashSet::default(),
            window: None,
            block: None,
            still: Vec::new(),
            live: Vec::new(),
            helpers: String::new(),
            helpers_made: 0,
            helper: String::new(),
            prims: PrimCx::new(style),
            out: String::new(),
        };
        for (reg, name) in f.params.iter().zip(params) {
            w.names.insert(*reg, Expr::name(name));
        }
        for cond in &f.requires {
            w.tally(&cond.ops);
            w.reads[cond.holds as usize] += 1;
        }
        w.tally(&f.body);
        w.numbers = lanes::constants(f, &w.writes);
        w.arrays = lanes::arrays(f, &w.numbers);
        for cond in &f.requires {
            w.pick(&cond.ops, Some(cond.holds));
        }
        w.pick(&f.body, None);
        w
    }

    fn tally(&mut self, ops: &[Op]) {
        for op in ops {
            let (dst, read) = crate::verify::parts(op);
            if let Some(reg) = dst {
                self.writes[reg as usize] += 1;
            }
            for reg in read {
                self.reads[reg as usize] += 1;
            }
            for ops in inner(op) {
                self.tally(ops);
            }
        }
    }

    /// Finds the registers written once and read once, in the same list.
    fn pick(&mut self, ops: &[Op], last: Option<Reg>) {
        let mut here = RegSet::default();
        for op in ops {
            let (dst, read) = crate::verify::parts(op);
            self.inline
                .extend(read.into_iter().filter(|r| here.contains(r)));
            let value = self.value_of(op);
            if let Some(d) = value.filter(|d| self.tails(op, *d) == self.writes[*d as usize]) {
                self.single.insert(d);
            }
            if let Some(reg) = dst.or(value) {
                let once = self.writes[reg as usize] == 1 || self.single.contains(&reg);
                if once && self.reads[reg as usize] == 1 {
                    here.insert(reg);
                }
            }
            for ops in inner(op) {
                self.pick(ops, None);
            }
        }
        self.inline.extend(last.filter(|r| here.contains(r)));
    }

    fn ty(&self, reg: Reg) -> &'a Ty {
        &self.f.regs[reg as usize]
    }

    fn line(&mut self, text: &str) {
        self.out += text;
        self.out.push('\n');
    }

    fn fresh(&mut self) -> String {
        loop {
            self.count += 1;
            let name = format!("v{}", self.count);
            if self.taken.insert(name.clone()) {
                return name;
            }
        }
    }

    /// The expression for a register that is read.
    fn take(&mut self, reg: Reg) -> Expr {
        if let Some(k) = self.pending.iter().position(|(r, _)| *r == reg) {
            return self.pending.remove(k).1;
        }
        self.names
            .get(&reg)
            .cloned()
            .unwrap_or_else(|| Expr::name("()"))
    }

    /// The expression for a register that is written at more than one
    /// place: a name or a constant.
    fn atom(&mut self, reg: Reg) -> Expr {
        let e = self.take(reg);
        if e.atom() {
            return e;
        }
        self.bind(reg, &e);
        self.names[&reg].clone()
    }

    /// Writes `let` for a register written once.
    fn bind(&mut self, reg: Reg, e: &Expr) {
        let name = self.fresh();
        let ty = if e.untyped || e.block {
            format!(": {}", self.type_text(reg))
        } else {
            String::new()
        };
        self.line(&format!("let {name}{ty} = {};", e.text));
        self.names.insert(reg, Expr::name(&name));
    }

    /// Writes the expressions that `now` picks out of those not written.
    fn flush(&mut self, now: impl Fn(&Expr) -> bool) {
        let (out, keep) = std::mem::take(&mut self.pending)
            .into_iter()
            .partition(|(_, e)| now(e));
        self.pending = keep;
        let out: Vec<(Reg, Expr)> = out;
        for (reg, e) in out {
            self.bind(reg, &e);
        }
    }

    /// Gives a register its value.
    fn set(&mut self, reg: Reg, e: Expr) {
        if *self.ty(reg) == Ty::unit() {
            return;
        }
        if self.writes[reg as usize] > 1 {
            self.assign(reg, &e);
        } else if self.declared.contains(&reg) {
            let line = format!("{} = {};", self.names[&reg].text, e.text);
            self.line(&line);
        } else if self.reads[reg as usize] == 0 {
            if e.panics {
                self.line(&format!("let _ = {};", e.text));
            }
        } else if e.atom() && e.vars.is_empty() {
            self.names.insert(reg, e);
        } else if self.inline.contains(&reg) && (!e.block || self.passed == Some(reg)) {
            self.pending.push((reg, e));
        } else {
            self.bind(reg, &e);
        }
    }

    /// Writes to a register that is written at several places.
    fn assign(&mut self, reg: Reg, e: &Expr) {
        self.flush(|e| e.vars.contains(&reg));
        if self.declared.insert(reg) {
            let name = self.fresh();
            let ty = self.type_text(reg);
            self.line(&format!("let mut {name}: {ty} = {};", e.text));
            self.names.insert(reg, Expr::variable(&name, reg));
            return;
        }
        let name = self.names[&reg].text.clone();
        match &e.step {
            Some((var, op, by)) if *var == reg => self.line(&format!("{name} {op}= {by};")),
            _ => self.line(&format!("{name} = {};", e.text)),
        }
    }

    fn list(&mut self, ops: &'a [Op], tail: &Tail) -> R<()> {
        for (k, op) in ops.iter().enumerate() {
            self.passed = match ops.get(k + 1) {
                Some(Op::Move(_, from) | Op::Ret(from)) => Some(*from),
                _ => None,
            };
            let last = k + 1 == ops.len();
            match (op, tail) {
                (Op::Ret(reg), _) => {
                    let e = self.take(*reg);
                    self.flush(|e| e.panics);
                    match tail {
                        Tail::Result if last => self.line(&self.result(&e)),
                        _ => self.line(&format!("return {};", self.result(&e))),
                    }
                    self.pending.clear();
                }
                (Op::Move(d, from), Tail::Value(to)) if last && d == to => {
                    let e = self.take(*from);
                    self.flush(|e| e.panics);
                    self.line(&e.text);
                }
                (Op::If(cond, then, other), Tail::Result | Tail::Value(_)) if last => {
                    let text = self.choice(*cond, then, other, tail)?;
                    self.line(&text.text);
                }
                _ => self.op(op, &ops[k + 1..])?,
            }
        }
        Ok(())
    }

    fn op(&mut self, op: &'a Op, rest: &'a [Op]) -> R<()> {
        match op {
            Op::Const(d, c) => {
                let e = Expr::constant(c).ok_or("a string cannot be written as plain Rust yet")?;
                self.set(*d, e);
            }
            Op::Move(d, _) if self.block.as_ref().is_some_and(|b| b.sum == *d) => {}
            Op::Move(d, a) => {
                let e = self.take(*a);
                self.set(*d, e);
            }
            Op::Tuple(d, parts) if parts.is_empty() => self.set(*d, Expr::name("()")),
            Op::Bin(_, BinOp::Add, a, b) if self.block_step(*a, *b) => {}
            Op::Bin(d, BinOp::Add, a, b) if self.place_sum(*d, *a, *b) => {}
            Op::Bin(d, op, a, b) => {
                let ty = self.ty(*a);
                let (a, b) = (self.take(*a), self.take(*b));
                let e = binary(*op, ty, &a, &b)?;
                self.set(*d, e);
            }
            Op::Un(d, op, a) => {
                let ty = self.ty(*a);
                let a = self.take(*a);
                self.set(*d, unary(*op, ty, &a));
            }
            Op::Prim(d, name, args) => self.prim(*d, name, args)?,
            Op::List(d, items) if self.arrays.contains_key(d) => {
                let items: Vec<Expr> = items.iter().map(|r| self.take(*r)).collect();
                self.set(*d, Expr::list(&items));
            }
            Op::SetIndex(d, a, i, v) if d == a && self.arrays.contains_key(d) => {
                self.element(*d, *i, *v);
            }
            Op::Len(d, a) if self.arrays.contains_key(a) => {
                let n = crate::ir::Const::Nat(self.arrays[a]);
                self.set(*d, Expr::constant(&n).ok_or("a length")?);
            }
            Op::Len(d, a) => {
                let len = Expr::length(&self.take(*a));
                self.set(*d, len);
            }
            Op::Index(d, a, i) => {
                let (a, i) = (self.take(*a), self.take(*i));
                let part = self.window.as_ref().and_then(|w| w.index(&a, &i));
                let e = part.unwrap_or_else(|| Expr::index(&a, &i));
                let small = self.prims.style().small.get(&a.text);
                self.set(*d, small.map_or(e.clone(), |item| e.widened(item)));
            }
            Op::If(..) | Op::Block(_) | Op::Loop(_) | Op::For(..) => self.control(op, rest)?,
            Op::Break(n) => self.leave(*n),
            _ => {
                return Err(
                    "a call, a function value, a record, a list or a write into a vector \
                            cannot be written as plain Rust yet"
                        .into(),
                )
            }
        }
        Ok(())
    }

    /// The value a function returns, in the type it has in Rust.
    fn result(&self, e: &Expr) -> String {
        match &e.place {
            _ if !self.prims.style().to_usize || e.untyped => e.text.clone(),
            Some(place) => place.clone(),
            None => format!("usize::try_from({}).expect(\"a result that fits\")", e.text),
        }
    }

    /// Writes one element of an array.
    fn element(&mut self, d: Reg, i: Reg, v: Reg) {
        let (i, v) = (self.take(i), self.take(v));
        self.flush(|e| e.vars.contains(&d));
        let to = Expr::index(&self.names[&d], &i).text;
        match &v.update {
            Some((from, op, by)) if *from == to => self.line(&format!("{to} {op}= {by};")),
            _ => self.line(&format!("{to} = {};", v.text)),
        }
    }

    fn prim(&mut self, d: Reg, name: &str, args: &[Reg]) -> R<()> {
        if let (Some(n), "fill", [_, x]) = (self.arrays.get(&d).copied(), name, args) {
            let x = self.take(*x);
            self.set(d, Expr::filled(&x, n));
            return Ok(());
        }
        let mut given = Vec::new();
        for (k, reg) in args.iter().enumerate() {
            given.push(if self.prims.reads_twice(name, k) {
                self.atom(*reg)
            } else {
                self.take(*reg)
            });
        }
        let e = self.prims.call(name, &given)?;
        self.set(d, e);
        Ok(())
    }

    fn leave(&mut self, n: u32) {
        self.flush(|e| e.panics);
        let at = self.around.len().saturating_sub(1 + n as usize);
        let nearest = self.around.iter().rposition(|(_, is_loop)| *is_loop);
        let line = match self.around.get(at) {
            Some((label, _)) if nearest != Some(at) => format!("break {label};"),
            _ => "break;".to_string(),
        };
        self.line(&line);
    }

    /// Runs `write` into a text of its own.
    fn apart(&mut self, write: impl FnOnce(&mut Self) -> R<()>) -> R<String> {
        let before = std::mem::take(&mut self.out);
        let done = write(self);
        let text = std::mem::replace(&mut self.out, before);
        done.map(|()| text)
    }

    /// Writes a list that is inside another.
    fn inside(&mut self, ops: &'a [Op], tail: &Tail) -> R<String> {
        self.apart(|w| {
            let outer = std::mem::take(&mut w.pending);
            w.list(ops, tail)?;
            w.flush(|e| e.panics);
            w.pending = outer;
            Ok(())
        })
    }

    fn control(&mut self, op: &'a Op, rest: &'a [Op]) -> R<()> {
        self.live.push(read_first(rest));
        let done = self.control_of(op, rest);
        self.live.pop();
        done
    }

    fn control_of(&mut self, op: &'a Op, rest: &'a [Op]) -> R<()> {
        let value = self.value_of(op);
        self.declare(op, rest, value);
        if let (Some(d), Op::If(cond, then, other)) = (value, op) {
            let passed = self.passed;
            let e = self.choice(*cond, then, other, &Tail::Value(d))?;
            // The lists inside have set it for themselves.
            self.passed = passed;
            if self.single.contains(&d) {
                self.writes[d as usize] = 1;
            }
            self.set(d, e);
            return Ok(());
        }
        match op {
            Op::If(cond, then, other) => {
                let e = self.choice(*cond, then, other, &Tail::None)?;
                self.line(&e.text);
                Ok(())
            }
            Op::Block(ops) => self.around(ops, false, "", |_| Ok(())),
            Op::Loop(ops) => self.repeat(ops),
            Op::For(var, lo, hi, ops) => self.count_up(*var, *lo, *hi, ops),
            _ => Ok(()),
        }
    }

    /// The register an `if` gives its value to, when it can be written
    /// `let v = if …`: every way out of it ends in a write of it.
    fn value_of(&self, op: &Op) -> Option<Reg> {
        fn last(ops: &[Op]) -> Option<Reg> {
            match ops.last()? {
                Op::Move(d, _) => Some(*d),
                Op::If(_, then, other) => last(then).or_else(|| last(other)),
                _ => None,
            }
        }
        let Op::If(_, then, other) = op else {
            return None;
        };
        let d = last(then).or_else(|| last(other))?;
        let here = self.count_writes(op, d);
        let ok = *self.ty(d) != Ty::unit()
            && !self.declared.contains(&d)
            && ends(then, d)
            && ends(other, d)
            && self.tails(op, d) == here;
        ok.then_some(d)
    }

    /// The writes of `d` that are the last operation of a branch.
    fn tails(&self, op: &Op, d: Reg) -> u32 {
        match op {
            Op::Move(to, _) => u32::from(*to == d),
            Op::If(_, then, other) => [then, other]
                .into_iter()
                .filter_map(|ops| ops.last())
                .map(|op| self.tails(op, d))
                .sum(),
            _ => 0,
        }
    }

    fn count_writes(&self, op: &Op, d: Reg) -> u32 {
        let here = u32::from(crate::verify::parts(op).0 == Some(d));
        let lists = inner(op).into_iter().flatten();
        here + lists.map(|op| self.count_writes(op, d)).sum::<u32>()
    }

    /// Declares the registers first written inside `op` and used after it.
    fn declare(&mut self, op: &Op, rest: &[Op], value: Option<Reg>) {
        let (mut inside, mut after) = (Set::new(), Set::new());
        for ops in inner(op) {
            written(ops, &mut inside);
        }
        used(rest, &mut after);
        for reg in inside.intersection(&after) {
            if self.names.contains_key(reg) || *self.ty(*reg) == Ty::unit() || value == Some(*reg) {
                continue;
            }
            let name = self.fresh();
            let word = if most_writes(std::slice::from_ref(op), *reg) > 1
                || self.writes[*reg as usize] > self.count_writes(op, *reg)
            {
                "let mut"
            } else {
                "let"
            };
            let ty = self.type_text(*reg);
            self.line(&format!("{word} {name}: {ty};"));
            self.names.insert(*reg, Expr::variable(&name, *reg));
            self.declared.insert(*reg);
            self.inline.remove(reg);
        }
    }

    /// An `if`, with a value or without one.
    fn choice(&mut self, cond: Reg, then: &'a [Op], other: &'a [Op], tail: &Tail) -> R<Expr> {
        let cond = self.take(cond);
        self.flush(|e| e.panics);
        // What a branch writes, an expression computed before it must not see.
        let mut changed = Set::new();
        written(then, &mut changed);
        written(other, &mut changed);
        self.flush(|e| e.vars.iter().any(|r| changed.contains(r)));
        let mut read = Set::new();
        used(then, &mut read);
        used(other, &mut read);
        let then = self.inside(then, tail)?;
        let other = self.inside(other, tail)?;
        let mut e = Expr::choice(&cond, &then, &other, matches!(tail, Tail::Value(_)));
        e.vars
            .extend(read.iter().filter(|r| self.writes[**r as usize] > 1));
        Ok(e)
    }

    fn around(
        &mut self,
        ops: &'a [Op],
        is_loop: bool,
        head: &str,
        first: impl FnOnce(&mut Self) -> R<()>,
    ) -> R<()> {
        self.settle(ops);
        if is_loop {
            self.live.push(read_first(ops));
        }
        let label = format!("'at{}", self.around.len() + 1);
        self.around.push((label.clone(), is_loop));
        let text = self.apart(|w| {
            first(w)?;
            let body = w.inside(ops, &Tail::None)?;
            w.out += &body;
            Ok(())
        });
        self.around.pop();
        if is_loop {
            self.live.pop();
        }
        let text = text?;
        let label = if text.contains(&format!("break {label};")) {
            format!("{label}: ")
        } else {
            String::new()
        };
        self.line(&format!("{label}{head}{{\n{text}}}"));
        Ok(())
    }

    /// Writes what a loop would compute again, or see changed.
    fn settle(&mut self, ops: &[Op]) {
        let mut changed = Set::new();
        written(ops, &mut changed);
        self.flush(|e| e.panics || e.vars.iter().any(|r| changed.contains(r)));
    }

    fn repeat(&mut self, ops: &'a [Op]) -> R<()> {
        self.settle(ops);
        if self.prims.style().lanes != Lanes::Plain {
            if let Some(stride) = self.stride(ops) {
                return self.strided(&stride);
            }
        }
        // The next turn begins with the test, which `around` is not given.
        self.live.push(read_first(ops));
        let done = self.turns(ops);
        self.live.pop();
        done
    }

    /// A `loop`; `while` when it begins with its test.
    fn turns(&mut self, ops: &'a [Op]) -> R<()> {
        let test = ops.iter().position(|op| !inner(op).is_empty());
        let Some((k, cond)) = test.and_then(|k| match &ops[k] {
            Op::If(cond, then, other) if then.is_empty() && *other == [Op::Break(0)] => {
                Some((k, *cond))
            }
            _ => None,
        }) else {
            return self.around(ops, true, "loop ", |_| Ok(()));
        };
        let outer = std::mem::take(&mut self.pending);
        let mut holds = Expr::name("true");
        let before = self.apart(|w| {
            w.list(&ops[..k], &Tail::None)?;
            holds = w.take(cond);
            Ok(())
        })?;
        if before.is_empty() && self.pending.is_empty() {
            self.pending = outer;
            return self.around(
                &ops[k + 1..],
                true,
                &format!("while {} ", holds.text),
                |_| Ok(()),
            );
        }
        let first = self.apart(|w| {
            w.flush(|_| true);
            Ok(())
        })?;
        self.pending = outer;
        self.around(&ops[k + 1..], true, "loop ", |w| {
            w.out += &before;
            w.out += &first;
            w.line(&Expr::choice(&holds, "", "break;\n", false).text);
            Ok(())
        })
    }

    fn count_up(&mut self, var: Reg, lo: Reg, hi: Reg, ops: &'a [Op]) -> R<()> {
        let block = match self.prims.style().lanes {
            Lanes::Blocks => self.block(var, lo, ops),
            _ => None,
        };
        let (lo, hi) = (self.take(lo), self.take(hi));
        if let (Some(block), Some(end), false) = (block, &hi.place, hi.far) {
            return self.blocks(&block, var, end, ops);
        }
        let name = self.fresh();
        let range = match (&lo.place, &hi.place) {
            // A slice ends long before a sum of its places could wrap.
            (Some(lo), Some(place)) if self.only_place(ops, var, !hi.far) => {
                self.names.insert(var, Expr::place(&name));
                self.places.insert(var);
                format!("{lo}..{place}")
            }
            _ => {
                self.names.insert(var, Expr::name(&name));
                let ty = if lo.literal() {
                    rust_type(self.ty(var))
                } else {
                    ""
                };
                let gap = if ty.is_empty() { "" } else { "_" };
                format!("{}{gap}{ty}..{}", lo.operand(UNARY), hi.operand(UNARY))
            }
        };
        let name = match self.reads[var as usize] {
            0 => "_",
            _ => &name,
        };
        let head = format!("for {name} in {range} ");
        self.around(ops, true, &head, |_| Ok(()))
    }
}

/// What `ops` reads that has its value from before them.
fn read_first(ops: &[Op]) -> Set<Reg> {
    let (mut out, mut given) = (Set::new(), Set::new());
    for op in ops {
        let (dst, read) = crate::verify::parts(op);
        let mut read: Set<Reg> = read.into_iter().collect();
        for ops in inner(op) {
            read.extend(read_first(ops));
        }
        out.extend(read.difference(&given));
        // Not what a list inside gives: it may not run.
        given.extend(dst);
    }
    out
}

/// Whether every way through `ops` ends in a write of `d` or leaves.
fn ends(ops: &[Op], d: Reg) -> bool {
    match ops.last() {
        Some(Op::Move(to, _)) => *to == d,
        Some(Op::If(_, then, other)) => ends(then, d) && ends(other, d),
        Some(Op::Ret(_) | Op::Break(_)) => true,
        _ => false,
    }
}

/// The most writes of `reg` on one way through `ops`, 2 for any in a loop.
fn most_writes(ops: &[Op], reg: Reg) -> u32 {
    let one = |op: &Op| match op {
        Op::If(_, then, other) => most_writes(then, reg).max(most_writes(other, reg)),
        Op::Loop(ops) | Op::For(_, _, _, ops) => 2 * most_writes(ops, reg),
        Op::Block(ops) => most_writes(ops, reg),
        _ => u32::from(crate::verify::parts(op).0 == Some(reg)),
    };
    ops.iter().map(one).sum()
}

fn written(ops: &[Op], out: &mut Set<Reg>) {
    for op in ops {
        out.extend(crate::verify::parts(op).0);
        for ops in inner(op) {
            written(ops, out);
        }
    }
}

fn used(ops: &[Op], out: &mut Set<Reg>) {
    for op in ops {
        let (dst, read) = crate::verify::parts(op);
        out.extend(dst);
        out.extend(read);
        for ops in inner(op) {
            used(ops, out);
        }
    }
}

fn unary(op: UnOp, ty: &Ty, a: &Expr) -> Expr {
    match (op, ty) {
        (UnOp::Not, _) => a.negated(),
        (UnOp::Neg, Ty::F64 | Ty::F32) => a.minus(),
        (UnOp::Neg, _) if a.literal() => a.minus(),
        (UnOp::Neg, _) => Expr::checked("checked_neg", rust_type(ty), &[a]),
    }
}

/// `x != x` and `0.0 / 0.0`, which Rust has names for.
fn nan(op: BinOp, ty: &Ty, a: &Expr, b: &Expr) -> Option<Expr> {
    let ty = match ty {
        Ty::F64 | Ty::F32 => rust_type(ty),
        _ => return None,
    };
    let zeros = a.float == Some(0.0) && b.float == Some(0.0);
    let same = a.atom() && a.text == b.text;
    match op {
        BinOp::Ne if same => Some(Expr::method("is_nan", ty, &[a])),
        BinOp::Eq if same => Some(Expr::method("is_nan", ty, &[a]).negated()),
        BinOp::Div if zeros => Some(Expr::nan(ty)),
        _ => None,
    }
}

fn binary(op: BinOp, ty: &Ty, a: &Expr, b: &Expr) -> R<Expr> {
    let whole = matches!(ty, Ty::Int | Ty::Nat);
    if let Some(e) = nan(op, ty, a, b) {
        return Ok(e);
    }
    let checked = |name| Ok(Expr::checked(name, rust_type(ty), &[a, b]));
    let compare = |sign, opposite| Ok(compare(op, ty, (a, b), sign, opposite));
    let sign = match (op, whole) {
        (BinOp::Add, true) => return checked("checked_add"),
        (BinOp::Sub, true) => return checked("checked_sub"),
        (BinOp::Mul, true) => return checked("checked_mul"),
        (BinOp::Eq, _) => return compare("==", "!="),
        (BinOp::Ne, _) => return compare("!=", "=="),
        (BinOp::Lt, _) => return compare("<", ">="),
        (BinOp::Le, _) => return compare("<=", ">"),
        (BinOp::Gt, _) => return compare(">", "<="),
        (BinOp::Ge, _) => return compare(">=", "<"),
        (BinOp::Add, _) => "+",
        (BinOp::Sub, _) => "-",
        (BinOp::Mul, _) => "*",
        (BinOp::Div, _) => "/",
        (BinOp::Rem, true) => "%",
        _ => {
            return Err(format!(
                "`{op:?}` on `{ty}` cannot be written as plain Rust yet"
            ))
        }
    };
    let mut e = Expr::arithmetic(sign, a, b);
    // Rust's own `/` and `%` panic where the interpreter faults.
    e.panics |= whole;
    Ok(e)
}

/// `opposite` is the sign for the negated comparison.
fn compare(op: BinOp, ty: &Ty, (a, b): (&Expr, &Expr), sign: &str, opposite: &str) -> Expr {
    // A NaN makes the opposite of `<` something else than `>=`.
    let whole = matches!(ty, Ty::Int | Ty::Nat);
    let sure = whole || matches!(op, BinOp::Eq | BinOp::Ne);
    // Between two literals Rust would choose a type of its own.
    let known = !(a.untyped && b.untyped) || *ty == Ty::F64;
    let left = if known { a } else { &a.typed(rust_type(ty)) };
    Expr::compare(sign, sure.then_some(opposite), left, b)
}
