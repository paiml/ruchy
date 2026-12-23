//! Faster versions of a function that Lean has proven to give the same.
//!
//! A recipe is a list of rewrites, one per line of its text:
//!
//! ```text
//! -- eight turns at once of the first loop of `rows`
//! jam rows 0 8
//! ```
//!
//! Each is a definition of `lean/Ruchy/Recipe.lean` with a proof that it
//! changes no result. What is here does the same to the IR, and nobody has
//! to trust that it does: [`proof`] has Lean work the recipe out itself
//! and compare what it gets with the function that is compiled.

use crate::ir::{Const, Func, Module, Op, Reg};
use crate::lean_ir;
use crate::rust::inner;
use crate::types::Ty;
use std::collections::HashSet;
use std::fmt::Write;

/// One line of a recipe.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub func: String,
    /// The loop, by its number among the `for`s of the function, in the
    /// order they start.
    pub which: usize,
    /// How many of its turns are done at once.
    pub turns: u32,
}

/// The most turns one step does at once.
pub const MOST_TURNS: u32 = 64;

/// The steps of a recipe's text.
pub fn parse(text: &str) -> Result<Vec<Step>, String> {
    let mut steps = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.split("--").next().unwrap_or("");
        let words: Vec<&str> = line.split_whitespace().collect();
        let step = match words[..] {
            [] => continue,
            ["jam", func, which, turns] => {
                which
                    .parse()
                    .ok()
                    .zip(turns.parse().ok())
                    .map(|(which, turns)| Step {
                        func: func.to_string(),
                        which,
                        turns,
                    })
            }
            _ => None,
        };
        let step = step.filter(|s| (2..=MOST_TURNS).contains(&s.turns));
        steps.push(step.ok_or_else(|| {
            format!(
                "line {}: a step is `jam <function> <loop> <turns>`, with 2 to {MOST_TURNS} turns",
                n + 1
            )
        })?);
    }
    Ok(steps)
}

/// Where an operation is: its place in a list, and which list of it to go
/// on in, `true` for the first.
type Path = Vec<(usize, bool)>;

/// The places of the `for`s in `ops`, in the order they start.
fn loops(ops: &[Op], at: &mut Path, out: &mut Vec<Path>) {
    for (k, op) in ops.iter().enumerate() {
        for (list, first) in inner(op).into_iter().zip([true, false]) {
            at.push((k, first));
            if matches!(op, Op::For(..)) {
                out.push(at.clone());
            }
            loops(list, at, out);
            at.pop();
        }
    }
}

/// What a step came to: what Lean needs to do it again.
#[derive(Clone, Debug, PartialEq)]
pub struct Done {
    func: String,
    path: Path,
    turns: u32,
    /// The first new register.
    new: Reg,
    /// The registers that are the loop's alone.
    dead: Vec<Reg>,
}

/// The module with the recipe applied, and how each step was done.
pub fn apply(module: &Module, steps: &[Step]) -> Result<(Module, Vec<Done>), String> {
    let mut module = module.clone();
    let mut done = Vec::new();
    for step in steps {
        let func = module.fns.iter_mut().find(|f| f.name == step.func);
        let func = func.ok_or_else(|| format!("no function `{}`", step.func))?;
        done.push(
            jam(func, step)
                .map_err(|e| format!("jam {} {} {}: {e}", step.func, step.which, step.turns))?,
        );
    }
    Ok((module, done))
}

/// The operation at the end of `path`.
fn at_mut<'a>(ops: &'a mut [Op], path: &[(usize, bool)]) -> Option<&'a mut Op> {
    let ((k, first), rest) = path.split_first()?;
    let op = ops.get_mut(*k)?;
    if rest.is_empty() {
        return Some(op);
    }
    match op {
        Op::If(_, yes, no) => at_mut(if *first { yes } else { no }, rest),
        Op::Block(b) | Op::Loop(b) | Op::For(_, _, _, b) => at_mut(b, rest),
        _ => None,
    }
}

fn jam(func: &mut Func, step: &Step) -> Result<Done, String> {
    let mut all = Vec::new();
    loops(&func.body, &mut Vec::new(), &mut all);
    let path = all.get(step.which).cloned();
    let path = path.ok_or_else(|| format!("the function has {} loops", all.len()))?;
    let named = crate::rust::named(func);
    let regs = func.regs.clone();
    let op = at_mut(&mut func.body, &path).ok_or("no such loop")?;
    // What is named in the loop alone and written there.
    let mut here = vec![0; regs.len()];
    crate::rust::count_named(std::slice::from_ref(op), &mut here);
    let mut written = HashSet::new();
    writes(std::slice::from_ref(op), &mut written);
    let mut dead: Vec<Reg> = written.into_iter().collect();
    dead.retain(|r| here[*r as usize] == named[*r as usize]);
    dead.sort_unstable();
    let new = u32::try_from(regs.len()).map_err(|_| "too many registers")?;
    if !matches!(op, Op::For(i, ..) if matches!(regs[*i as usize], Ty::Nat)) {
        return Err("the loop does not count `Nat`s".to_string());
    }
    let made = turns(op, step.turns, new, &dead)?;
    let kinds = [
        Ty::Nat,
        Ty::Nat,
        Ty::Bool,
        Ty::Nat,
        Ty::Nat,
        Ty::Nat,
        Ty::Nat,
        Ty::Nat,
        Ty::Nat,
    ];
    // The rounds stand where the loop stood.
    splice(&mut func.body, &path, made);
    func.regs.extend(kinds);
    for _ in 0..step.turns {
        func.regs
            .extend(dead.iter().map(|r| regs[*r as usize].clone()));
    }
    Ok(Done {
        func: func.name.clone(),
        path,
        turns: step.turns,
        new,
        dead,
    })
}

/// Puts `made` in place of the operation at the end of `path`.
fn splice(ops: &mut Vec<Op>, path: &[(usize, bool)], made: Vec<Op>) {
    let Some(((k, first), rest)) = path.split_first() else {
        return;
    };
    if rest.is_empty() {
        ops.splice(*k..=*k, made);
        return;
    }
    match ops.get_mut(*k) {
        Some(Op::If(_, yes, no)) => splice(if *first { yes } else { no }, rest, made),
        Some(Op::Block(b) | Op::Loop(b) | Op::For(_, _, _, b)) => splice(b, rest, made),
        _ => {}
    }
}

/// Adds the registers `ops` writes to `out`.
fn writes(ops: &[Op], out: &mut HashSet<Reg>) {
    for op in ops {
        out.extend(crate::verify::parts(op).0);
        if let Op::For(var, ..) = op {
            out.insert(*var);
        }
        for ops in inner(op) {
            writes(ops, out);
        }
    }
}

/// `ops` with each register `r` called `f(r)`.
fn renamed(ops: &[Op], f: &dyn Fn(Reg) -> Reg) -> Vec<Op> {
    let all = |rs: &[Reg]| rs.iter().map(|r| f(*r)).collect::<Vec<_>>();
    let one = |op: &Op| match op {
        Op::Const(d, c) => Op::Const(f(*d), c.clone()),
        Op::Move(d, a) => Op::Move(f(*d), f(*a)),
        Op::Bin(d, op, a, b) => Op::Bin(f(*d), *op, f(*a), f(*b)),
        Op::Un(d, op, a) => Op::Un(f(*d), *op, f(*a)),
        Op::Call(d, name, args) => Op::Call(f(*d), name.clone(), all(args)),
        Op::Prim(d, name, args) => Op::Prim(f(*d), name.clone(), all(args)),
        Op::CallReg(d, g, args) => Op::CallReg(f(*d), f(*g), all(args)),
        Op::FnRef(d, name) => Op::FnRef(f(*d), name.clone()),
        Op::PrimRef(d, name) => Op::PrimRef(f(*d), name.clone()),
        Op::Closure(d, name, caps) => Op::Closure(f(*d), name.clone(), all(caps)),
        Op::Tuple(d, items) => Op::Tuple(f(*d), all(items)),
        Op::Variant(d, tag, items) => Op::Variant(f(*d), *tag, all(items)),
        Op::Record(d, items) => Op::Record(f(*d), all(items)),
        Op::List(d, items) => Op::List(f(*d), all(items)),
        Op::Get(d, a, i) => Op::Get(f(*d), f(*a), *i),
        Op::IsVariant(d, a, tag) => Op::IsVariant(f(*d), f(*a), *tag),
        Op::Payload(d, a, tag, i) => Op::Payload(f(*d), f(*a), *tag, *i),
        Op::Len(d, a) => Op::Len(f(*d), f(*a)),
        Op::Index(d, a, i) => Op::Index(f(*d), f(*a), f(*i)),
        Op::SetIndex(d, a, i, v) => Op::SetIndex(f(*d), f(*a), f(*i), f(*v)),
        Op::SetField(d, a, i, v) => Op::SetField(f(*d), f(*a), *i, f(*v)),
        Op::If(c, yes, no) => Op::If(f(*c), renamed(yes, f), renamed(no, f)),
        Op::Block(b) => Op::Block(renamed(b, f)),
        Op::Loop(b) => Op::Loop(renamed(b, f)),
        Op::For(i, lo, hi, b) => Op::For(f(*i), f(*lo), f(*hi), renamed(b, f)),
        Op::Break(n) => Op::Break(*n),
        Op::Ret(a) => Op::Ret(f(*a)),
    };
    ops.iter().map(one).collect()
}

/// A turn of the outer loop around its inner one: `pre; for c in lo..hi
/// { body }; post`.
#[derive(Clone)]
struct Turn {
    pre: Vec<Op>,
    lo: Reg,
    hi: Reg,
    body: Vec<Op>,
    post: Vec<Op>,
}

/// `turns` turns at once of the loop `op`, as `Ruchy.jam` does it. The new
/// registers start at `n`.
fn turns(op: &Op, turns: u32, n: Reg, dead: &[Reg]) -> Result<Vec<Op>, String> {
    let Op::For(i, lo, hi, body) = op else {
        return Err("not a `for`".to_string());
    };
    let at = body.iter().position(|op| matches!(op, Op::For(..)));
    let Some((at, Op::For(c, from, to, turn))) = at.and_then(|at| Some((at, body.get(at)?))) else {
        return Err("no `for` directly inside the loop".to_string());
    };
    let c = *c;
    if leaves(body, 0) {
        return Err("a turn can leave the loop".to_string());
    }
    let own = u32::try_from(dead.len()).map_err(|_| "too many registers")?;
    let copy = |j: u32| {
        let f = |r: Reg| match dead.binary_search(&r) {
            Ok(k) if r != c => n + 9 + j * own + k as u32,
            _ => r,
        };
        let mut pre = vec![
            Op::Const(n + 8, Const::Nat(u64::from(j))),
            Op::Bin(f(*i), crate::ast::BinOp::Add, n + 7, n + 8),
        ];
        pre.extend(renamed(&body[..at], &f));
        Turn {
            pre,
            lo: f(*from),
            hi: f(*to),
            body: renamed(turn, &f),
            post: renamed(&body[at + 1..], &f),
        }
    };
    let mut all = copy(turns - 1);
    for j in (0..turns - 1).rev() {
        all = join(copy(j), &all, c)?;
    }
    let mut round = all.pre;
    round.push(Op::For(c, all.lo, all.hi, all.body));
    round.extend(all.post);
    Ok(rounds(n, u64::from(turns), [*i, *lo, *hi], body, round))
}

/// The loop `for i in lo..hi { body }` in rounds of `turns`, and then the
/// turns that are left.
fn rounds(n: Reg, turns: u64, [i, lo, hi]: [Reg; 3], body: &[Op], round: Vec<Op>) -> Vec<Op> {
    use crate::ast::BinOp::{Add, Div, Le, Mul, Sub};
    let mut one = vec![
        Op::Bin(n + 6, Mul, n + 5, n),
        Op::Bin(n + 7, Add, lo, n + 6),
    ];
    one.extend(round);
    let some = vec![
        Op::Bin(n + 3, Sub, hi, lo),
        Op::Bin(n + 4, Div, n + 3, n),
        Op::For(n + 5, n + 1, n + 4, one),
        Op::Bin(n + 6, Mul, n + 4, n),
        Op::Bin(n + 7, Add, lo, n + 6),
        Op::For(i, n + 7, hi, body.to_vec()),
    ];
    vec![
        Op::Const(n, Const::Nat(turns)),
        Op::Const(n + 1, Const::Nat(0)),
        Op::Bin(n + 2, Le, lo, hi),
        Op::Bin(n + 3, Add, hi, n + 1),
        Op::If(n + 2, some, vec![Op::Bin(n + 3, Add, lo, n + 1)]),
    ]
}

/// Two copies as one, `y` of the later turns. An error says why the order
/// of what they do matters.
fn join(x: Turn, y: &Turn, c: Reg) -> Result<Turn, String> {
    let first = [Op::For(c, x.lo, x.hi, x.body.clone())];
    let mut later = y.pre.clone();
    later.push(Op::For(c, y.lo, y.hi, y.body.clone()));
    if !apart(&first, &y.pre) || !apart(&x.post, &later) || !apart(&x.body, &y.body) {
        return Err("a turn uses what an earlier turn wrote".to_string());
    }
    let mut pre = x.pre;
    pre.extend(y.pre.iter().cloned());
    let same = |a: Reg, b: Reg| match (src(&pre, a), src(&pre, b)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    };
    if !same(x.lo, y.lo) || !same(x.hi, y.hi) {
        return Err("the inner loop does not run over the same numbers in each turn".to_string());
    }
    let (mut body, mut post) = (x.body, x.post);
    body.extend(y.body.iter().cloned());
    post.extend(y.post.iter().cloned());
    Ok(Turn {
        pre,
        lo: x.lo,
        hi: x.hi,
        body,
        post,
    })
}

/// Whether neither names a register the other writes.
fn apart(a: &[Op], b: &[Op]) -> bool {
    let names = |ops: &[Op], other: &HashSet<Reg>| {
        let mut found = false;
        names(ops, &mut |r| found |= other.contains(&r));
        found
    };
    let (mut wa, mut wb) = (HashSet::new(), HashSet::new());
    writes(a, &mut wa);
    writes(b, &mut wb);
    !names(b, &wa) && !names(a, &wb)
}

/// Calls `f` with each register `ops` names.
fn names(ops: &[Op], f: &mut dyn FnMut(Reg)) {
    for op in ops {
        let (dst, read) = crate::verify::parts(op);
        read.into_iter().chain(dst).for_each(&mut *f);
        if let Op::For(var, ..) = op {
            f(*var);
        }
        for ops in inner(op) {
            names(ops, f);
        }
    }
}

/// How a value was made from what registers held before some operations:
/// `Ruchy.Src`.
#[derive(Clone, PartialEq)]
enum Src {
    Nat(u64),
    Reg(Reg),
    Len(Box<Src>),
    Get(Box<Src>, u32),
    Bin(crate::ast::BinOp, Box<Src>, Box<Src>),
}

impl Src {
    /// The same value from what registers held before `op`.
    fn over(self, op: &Op) -> Option<Src> {
        let reg = |r: &Reg| Box::new(Src::Reg(*r));
        Some(match self {
            Src::Nat(n) => Src::Nat(n),
            Src::Len(a) => Src::Len(Box::new(a.over(op)?)),
            Src::Get(a, i) => Src::Get(Box::new(a.over(op)?), i),
            Src::Bin(o, a, b) => Src::Bin(o, Box::new(a.over(op)?), Box::new(b.over(op)?)),
            Src::Reg(r) => {
                let mut wrote = HashSet::new();
                writes(std::slice::from_ref(op), &mut wrote);
                match op {
                    _ if !wrote.contains(&r) => Src::Reg(r),
                    Op::Const(_, Const::Nat(n)) => Src::Nat(*n),
                    Op::Move(_, a) => Src::Reg(*a),
                    Op::Len(_, a) => Src::Len(reg(a)),
                    Op::Get(_, a, i) => Src::Get(reg(a), *i),
                    Op::Bin(_, o, a, b) => Src::Bin(*o, reg(a), reg(b)),
                    _ => return None,
                }
            }
        })
    }
}

fn src(ops: &[Op], r: Reg) -> Option<Src> {
    ops.iter().rev().try_fold(Src::Reg(r), |s, op| s.over(op))
}

/// Whether `ops`, inside `depth` things a `break` can leave, can go
/// anywhere but to their end or to a fault.
fn leaves(ops: &[Op], depth: u32) -> bool {
    ops.iter().any(|op| match op {
        Op::Ret(_) => true,
        Op::Break(n) => *n >= depth,
        Op::If(..) => inner(op).into_iter().any(|ops| leaves(ops, depth)),
        _ => inner(op).into_iter().any(|ops| leaves(ops, depth + 1)),
    })
}

/// The Lean file whose theorem `same` says that `fast`, which the steps
/// `done` made of `plain`, gives what `plain` gives, for `root` and all it
/// calls.
pub fn proof(plain: &Module, fast: &Module, done: &[Done], root: &str) -> Result<String, String> {
    // A long program is a deep term.
    let mut out = String::from("import Ruchy.Recipe\nopen Ruchy\nset_option maxRecDepth 100000\n");
    let _ = write!(
        out,
        "\ndef plain : Prog := {}\n",
        lean_ir::program(plain, root)?
    );
    let _ = write!(
        out,
        "\ndef fast : Prog := {}\n",
        lean_ir::program(fast, root)?
    );
    let steps: Vec<String> = done.iter().map(Done::lean).collect();
    let _ = write!(out, "\ndef recipe : Recipe := [{}]\n", steps.join(",\n  "));
    out += "\ntheorem same : plain.Eqv fast :=\n  Recipe.makes_eqv (r := recipe) (by decide +kernel)\n";
    out += "\n#print axioms same\n";
    Ok(out)
}

impl Done {
    /// The step as a term of type `Ruchy.Step`.
    fn lean(&self) -> String {
        let path: Vec<String> = self
            .path
            .iter()
            .map(|(k, first)| format!("({k}, {first})"))
            .collect();
        let dead: Vec<String> = self.dead.iter().map(Reg::to_string).collect();
        let (path, dead) = (path.join(", "), dead.join(", "));
        format!(
            ".jam \"{}\" [{path}] {} {} [{dead}]",
            self.func, self.turns, self.new
        )
    }
}

/// The loops of each function that have a loop directly inside.
pub fn nests(module: &Module) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    for func in &module.fns {
        let mut all = Vec::new();
        loops(&func.body, &mut Vec::new(), &mut all);
        for (which, path) in all.iter().enumerate() {
            if let Some(Op::For(_, _, _, body)) = at(&func.body, path) {
                if body.iter().any(|op| matches!(op, Op::For(..))) {
                    out.push((func.name.clone(), which));
                }
            }
        }
    }
    out
}

/// The operation at the end of `path`.
fn at<'a>(ops: &'a [Op], path: &[(usize, bool)]) -> Option<&'a Op> {
    let ((k, first), rest) = path.split_first()?;
    let op = ops.get(*k)?;
    if rest.is_empty() {
        return Some(op);
    }
    let lists = inner(op);
    at(lists.get(usize::from(!*first))?, rest)
}

#[cfg(all(test, not(target_family = "wasm")))]
#[path = "recipe_tests.rs"]
mod tests;
