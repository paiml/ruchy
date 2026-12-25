//! The rewrites of a recipe on the IR: what `lean/Ruchy/Recipe.lean` proves
//! to change no result, done in the same way. Nothing here has to be
//! trusted: Lean does each again and compares.

use crate::ir::{Const, Func, Module, Op, Reg};
use crate::ordered::Set;
use crate::recipe::{Step, What};
use crate::regs::RegSet;
use crate::rust::inner;
use crate::types::{Size, Ty};
use std::collections::{HashMap, HashSet};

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
#[derive(Clone, PartialEq)]
#[cfg_attr(test, derive(Debug))]
pub struct Done {
    func: String,
    path: Path,
    how: How,
}

#[derive(Clone, PartialEq)]
#[cfg_attr(test, derive(Debug))]
enum How {
    /// The turns, the first new register, and those that are the loop's
    /// alone.
    Jam(u32, Reg, Vec<Reg>),
    /// The place of the other loop in the same list, and the first new
    /// register.
    Fuse(usize, Reg),
    /// The first new register.
    Inline(Reg),
}

impl Done {
    /// The step as a term of type `Ruchy.Step`.
    pub fn lean(&self) -> String {
        let Done { func, path, how } = self;
        // The last place is one in the list that the others lead to.
        let (last, way) = path
            .split_last()
            .map_or((0, &[][..]), |(l, way)| (l.0, way));
        let way: Vec<String> = way.iter().map(|(k, w)| format!("({k}, {w})")).collect();
        let at = format!("\"{func}\" [{}] {last}", way.join(", "));
        match how {
            How::Jam(turns, new, dead) => {
                let dead: Vec<String> = dead.iter().map(Reg::to_string).collect();
                format!(".jam {at} {turns} {new} [{}]", dead.join(", "))
            }
            How::Fuse(other, new) => format!(".fuse {at} {other} {new}"),
            How::Inline(new) => format!(".inline {at} {new}"),
        }
    }
}

/// `module` with one step done, and how.
pub fn apply(module: &mut Module, step: &Step) -> Result<Done, String> {
    let find = |name: &str| {
        let at = module.fns.iter().position(|f| f.name == name);
        at.ok_or_else(|| format!("no function `{name}`"))
    };
    let at = find(&step.func)?;
    let (path, how) = match &step.what {
        What::Jam(which, turns) => jam(&mut module.fns[at], *which, *turns)?,
        What::Fuse(which, other) => fuse(&mut module.fns[at], *which, *other)?,
        What::Inline(name) => {
            let called = module.fns[find(name)?].clone();
            inline(&mut module.fns[at], &called)?
        }
    };
    let func = step.func.clone();
    Ok(Done { func, path, how })
}

/// The place of the loop with the number `which`.
fn place(func: &Func, which: usize) -> Result<Path, String> {
    let mut all = Vec::new();
    loops(&func.body, &mut Vec::new(), &mut all);
    let path = all.get(which).cloned();
    path.ok_or_else(|| format!("the function has {} loops", all.len()))
}

/// The first register after those the function has.
fn next(func: &Func) -> Result<Reg, String> {
    u32::try_from(func.regs.len()).map_err(|_| "too many registers".to_string())
}

/// The list of operations that `path` goes to the end of.
fn list<'a>(ops: &'a mut Vec<Op>, path: &[(usize, bool)]) -> Option<&'a mut Vec<Op>> {
    let ((k, first), rest) = path.split_first()?;
    if rest.is_empty() {
        return Some(ops);
    }
    match ops.get_mut(*k)? {
        Op::If(_, yes, no) => list(if *first { yes } else { no }, rest),
        Op::Block(b) | Op::Loop(b) | Op::For(_, _, _, b) => list(b, rest),
        _ => None,
    }
}

fn jam(func: &mut Func, which: usize, many: u32) -> Result<(Path, How), String> {
    let path = place(func, which)?;
    let named = crate::rust::named(func);
    let new = next(func)?;
    let regs = func.regs.clone();
    let k = path[path.len() - 1].0;
    let ops = list(&mut func.body, &path).ok_or("no such loop")?;
    // What is named in the loop alone and written there.
    let one = std::slice::from_ref(&ops[k]);
    let mut here = vec![0; regs.len()];
    crate::rust::count_named(one, &mut here);
    let mut written = HashSet::default();
    writes(one, &mut written);
    let mut dead: Vec<Reg> = written.into_iter().collect();
    dead.retain(|r| here[*r as usize] == named[*r as usize]);
    dead.sort();
    if !matches!(ops[k], Op::For(i, ..) if matches!(regs[i as usize], Ty::Nat)) {
        return Err("the loop does not count `Nat`s".to_string());
    }
    let made = turns(&ops[k], many, &regs, &dead)?;
    // The rounds stand where the loop stood.
    ops.splice(k..=k, made);
    let (n, b) = (Ty::Nat, Ty::Bool);
    let kinds = [&n, &n, &b, &n, &n, &n, &n, &n, &n];
    func.regs.extend(kinds.into_iter().cloned());
    for _ in 0..many {
        let own = dead.iter().map(|r| regs[*r as usize].clone());
        func.regs.extend(own);
    }
    Ok((path, How::Jam(many, new, dead)))
}

/// Two loops as one, as `Ruchy.fuse` does it. Where only the run tells
/// whether they run over the same numbers, the program asks.
fn fuse(func: &mut Func, which: usize, other: usize) -> Result<(Path, How), String> {
    let (path, to) = (place(func, which)?, place(func, other)?);
    let (last, end) = (path.len() - 1, to.len() - 1);
    let (k, m) = (path[last].0, to[end].0);
    if path[..last] != to[..end] || k >= m {
        return Err("the second loop does not follow the first in the same list".to_string());
    }
    let new = next(func)?;
    let regs = &func.regs;
    let int = |r: Reg| matches!(regs[r as usize], Ty::Int);
    let ops = list(&mut func.body, &path).ok_or("no such loop")?;
    let (x, y) = ops.split_at(k + 1);
    let to = m - (k + 1);
    let near = Near::new(x, k, y, to);
    *ops = match near.apart(&int) {
        None => {
            let both = near.both(DEEP, &int, &mut Joined::default());
            [near.pre, both].concat()
        }
        Some(Apart::Uses) => return Err("one of the two uses what the other wrote".to_string()),
        Some(Apart::Kinds) => return Err("one counts `Nat`s and the other `Int`s".to_string()),
        Some(Apart::Numbers) => {
            let near = Near::new(x, k, &y[..=to], to);
            [near.asked(new, &int), y[to + 1..].to_vec()].concat()
        }
    };
    if ops.iter().any(|op| crate::verify::parts(op).0 == Some(new)) {
        func.regs.extend([Ty::Bool, Ty::Bool]);
    }
    Ok((path, How::Fuse(m, new)))
}

/// The operations `ops` that follow `held`, in two parts: those that may go
/// before `held`, and those that stay behind it with what they need. It is
/// `Ruchy.settle`.
fn settle(held: &[Op], ops: Vec<Op>) -> (Vec<Op>, Vec<Op>) {
    let mut held = held.to_vec();
    let (mut front, mut behind) = (Vec::new(), Vec::new());
    for op in ops {
        if apart(&held, std::slice::from_ref(&op)) {
            front.push(op);
        } else {
            held.push(op.clone());
            behind.push(op);
        }
    }
    (front, behind)
}

/// The body of `called` in place of the first call of it, as
/// `Ruchy.inline` does it: its parameters are the arguments, and its other
/// registers new ones.
fn inline(func: &mut Func, called: &Func) -> Result<(Path, How), String> {
    let mut path = Vec::new();
    if !call(&func.body, &called.name, &mut path) {
        return Err("the function does not call it".to_string());
    }
    if !called.ensures.is_empty() {
        return Err("it has `ensures`, which a call checks too".to_string());
    }
    let new = next(func)?;
    let Some((Op::Ret(r), body)) = called.body.split_last() else {
        return Err("it does not end with its value".to_string());
    };
    let Some(Op::Call(d, name, args)) = at(&func.body, &path) else {
        return Err("no such call".to_string());
    };
    if leaves(body, 0) || args.len() != called.params.len() {
        return Err("it can end before its last operation".to_string());
    }
    let types: Vec<&Ty> = args.iter().map(|a| &func.regs[*a as usize]).collect();
    let types = types_of(func, called, &types, path.len() == 1)?;
    let f = |r: Reg| match called.params.iter().position(|p| *p == r) {
        Some(at) => args[at],
        None => new + r,
    };
    let mut made = Vec::new();
    for cond in &called.requires {
        made.extend(renamed(&cond.ops, &f));
        // The call says what does not hold, and nothing follows it.
        let fails = Op::Call(*d, name.clone(), args.clone());
        made.push(Op::If(
            f(cond.holds),
            Vec::new(),
            vec![fails, Op::Loop(Vec::new())],
        ));
    }
    made.extend(renamed(body, &f));
    made.push(Op::Move(*d, f(*r)));
    let k = path[path.len() - 1].0;
    let ops = list(&mut func.body, &path).ok_or("no such call")?;
    ops.splice(k..=k, made);
    func.regs.extend(types);
    Ok((path, How::Inline(new)))
}

/// The place of the first call of `name`, but for one that only says what
/// does not hold: see `inline`.
fn call(ops: &[Op], name: &str, at: &mut Path) -> bool {
    for (k, op) in ops.iter().enumerate() {
        let fails = matches!(ops.get(k + 1), Some(Op::Loop(b)) if b.is_empty());
        if matches!(op, Op::Call(_, g, _) if g == name) && !fails {
            at.push((k, true));
            return true;
        }
        for (list, first) in inner(op).into_iter().zip([true, false]) {
            at.push((k, first));
            if call(list, name, at) {
                return true;
            }
            at.pop();
        }
    }
    false
}

/// The types of the registers of `called` where `func` calls it with
/// arguments of the types `args`: `outer` if that is in no loop and no
/// branch.
fn types_of(func: &Func, called: &Func, args: &[&Ty], outer: bool) -> Result<Vec<Ty>, String> {
    let mut names = Names::default();
    for (p, a) in called.params.iter().zip(args) {
        if !names.fits(&called.regs[*p as usize], a) {
            return Err("an argument is of another type than its parameter".to_string());
        }
    }
    let (mut own, mut used) = (Used::default(), Used::default());
    called.regs.iter().for_each(|t| own.add(t));
    func.regs.iter().for_each(|t| used.add(t));
    if own.types.iter().any(|t| !names.types.contains_key(t)) {
        return Err("it has a type that no argument tells".to_string());
    }
    own.sizes.retain(|n| !names.sizes.contains_key(n));
    if !outer && !own.sizes.is_empty() {
        return Err("it opens a vector, and the call is in a loop or a branch".to_string());
    }
    // The length of a vector that it opens has a name of its own here too.
    for name in own.sizes {
        let mut new = format!("{name}_{}", func.regs.len());
        while used.sizes.contains(&new) {
            new.push('_');
        }
        names.sizes.insert(name, Size::Param(new));
    }
    let here = |t: &Ty| t.subst(&names.types, &names.sizes);
    Ok(called.regs.iter().map(here).collect())
}

/// What the names in the types of a function stand for at a call of it.
#[derive(Default)]
struct Names {
    types: HashMap<String, Ty>,
    sizes: HashMap<String, Size>,
}

impl Names {
    /// Whether an argument of the type `a` fits a parameter of the type `p`
    /// with each name for one thing.
    fn fits(&mut self, p: &Ty, a: &Ty) -> bool {
        match (p, a) {
            (Ty::Param(name), a) => bind(&mut self.types, name, a),
            (Ty::Vec(p, m), Ty::Vec(a, n)) => self.fit(m, n) && self.fits(p, a),
            (Ty::Fin(m), Ty::Fin(n)) => self.fit(m, n),
            (Ty::Secret(p), Ty::Secret(a)) => self.fits(p, a),
            (Ty::Tuple(p), Ty::Tuple(a)) => self.all(p, a),
            (Ty::Named(f, p), Ty::Named(g, a)) => f == g && self.all(p, a),
            (Ty::Fn(p, r), Ty::Fn(a, s)) => self.all(p, a) && self.fits(r, s),
            _ => p == a,
        }
    }

    fn all(&mut self, p: &[Ty], a: &[Ty]) -> bool {
        p.len() == a.len() && p.iter().zip(a).all(|(p, a)| self.fits(p, a))
    }

    fn fit(&mut self, p: &Size, a: &Size) -> bool {
        match p {
            Size::Param(name) => bind(&mut self.sizes, name, a),
            Size::Unknown => true,
            _ => p == a,
        }
    }
}

/// Gives `name` the meaning `to`; whether it has no other.
fn bind<T: Clone + PartialEq>(names: &mut HashMap<String, T>, name: &str, to: &T) -> bool {
    let has = names.entry(name.to_string());
    has.or_insert_with(|| to.clone()) == to
}

/// The names in types.
#[derive(Default)]
struct Used {
    types: Set<String>,
    sizes: Set<String>,
}

impl Used {
    fn add(&mut self, t: &Ty) {
        if let Ty::Vec(_, Size::Param(name)) | Ty::Fin(Size::Param(name)) = t {
            self.sizes.insert(name.clone());
        }
        match t {
            Ty::Param(name) => {
                self.types.insert(name.clone());
            }
            Ty::Vec(t, _) | Ty::Secret(t) => self.add(t),
            Ty::Tuple(ts) | Ty::Named(_, ts) => ts.iter().for_each(|t| self.add(t)),
            Ty::Fn(ts, r) => ts.iter().chain([&**r]).for_each(|t| self.add(t)),
            Ty::Int | Ty::Nat | Ty::Fin(_) | Ty::F64 | Ty::F32 => {}
            Ty::Bool | Ty::Str | Ty::Var(_) => {}
        }
    }
}

/// Adds the registers `ops` writes to `out`.
pub(crate) fn writes(ops: &[Op], out: &mut RegSet) {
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

/// `turns` turns at once of the loop `op`, as `Ruchy.jam` does it: their
/// operations one turn after the other, each turn in registers of its own,
/// and the loops in them that may be one as one. The new registers start
/// after those of `regs`.
fn turns(op: &Op, turns: u32, regs: &[Ty], dead: &[Reg]) -> Result<Vec<Op>, String> {
    let Op::For(i, lo, hi, body) = op else {
        return Err("not a `for`".to_string());
    };
    if !body.iter().any(|op| matches!(op, Op::For(..))) {
        return Err("no `for` directly inside the loop".to_string());
    }
    if leaves(body, 0) {
        return Err("a turn can leave the loop".to_string());
    }
    let size = |n: usize| u32::try_from(n).map_err(|_| "too many registers");
    let (n, own) = (size(regs.len())?, size(dead.len())?);
    let copy = |j: u32| {
        let f = |r: Reg| match dead.binary_search(&r) {
            Ok(k) => n + 9 + j * own + k as u32,
            Err(_) => r,
        };
        let mut turn = vec![
            Op::Const(n + 8, Const::Nat(u64::from(j))),
            Op::Bin(f(*i), crate::ast::BinOp::Add, n + 7, n + 8),
        ];
        turn.extend(renamed(body, &f));
        turn
    };
    // Whether a counter of an inner loop, in one of the copies, is an `Int`.
    let int = |r: Reg| {
        let old = r.checked_sub(n + 9).map_or(r, |k| dead[(k % own) as usize]);
        matches!(regs[old as usize], Ty::Int)
    };
    let mut round = copy(turns - 1);
    for j in (0..turns - 1).rev() {
        let mut said = Joined::default();
        round = join(DEEP, copy(j), round, &int, &mut said);
        if said.loops == 0 {
            return Err(match said.why {
                Some(Apart::Numbers) => {
                    "the inner loop does not run over the same numbers in each turn"
                }
                _ => "a turn uses what an earlier turn wrote",
            }
            .to_string());
        }
    }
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

/// How many loops in loops are looked at: `Ruchy.deep`.
const DEEP: u32 = 32;

/// How many loops became one with another, and why the first did not.
#[derive(Default)]
struct Joined {
    loops: usize,
    why: Option<Apart>,
}

/// Why two loops stay two.
#[derive(Clone, Copy, PartialEq)]
enum Apart {
    /// One uses what the other wrote.
    Uses,
    /// One counts `Nat`s and the other `Int`s.
    Kinds,
    /// The operations do not tell that they run over the same numbers.
    Numbers,
}

/// `x` and then `y`, with the loops of the two that may be one as one, as
/// `Ruchy.join` does it: the first with the first, what is in them in the
/// same way, and then the next. `int` tells of a counter whether it is one
/// of `Int`s.
fn join(
    deep: u32,
    x: Vec<Op>,
    y: Vec<Op>,
    int: &dyn Fn(Reg) -> bool,
    said: &mut Joined,
) -> Vec<Op> {
    let first = |ops: &[Op]| ops.iter().position(|op| matches!(op, Op::For(..)));
    let (Some(at), Some(to), true) = (first(&x), first(&y), deep > 0) else {
        return [x, y].concat();
    };
    let near = Near::new(&x, at, &y, to);
    match near.apart(int) {
        None => {
            said.loops += 1;
            [near.pre.clone(), near.both(deep - 1, int, said)].concat()
        }
        why => {
            said.why = said.why.or(why);
            [x, y].concat()
        }
    }
}

/// Two loops and what stands around them, next to each other as far as that
/// goes: `Ruchy.Nest.near`.
struct Near<'a> {
    /// What stands before them.
    pre: Vec<Op>,
    /// The first loop and what stands between them.
    held: Vec<Op>,
    /// The second loop and what follows it.
    next: &'a [Op],
}

impl<'a> Near<'a> {
    fn new(x: &[Op], at: usize, y: &'a [Op], to: usize) -> Near<'a> {
        // What stands between the two goes before them, or behind the first.
        let (front, behind) = settle(&x[at..], y[..to].to_vec());
        Near {
            pre: [&x[..at], &front].concat(),
            held: [&x[at..], &behind].concat(),
            next: &y[to..],
        }
    }

    /// The counters, the bounds and the bodies of the two.
    fn loops(&self) -> [([Reg; 3], &[Op]); 2] {
        [&self.held[0], &self.next[0]].map(|op| match op {
            Op::For(i, lo, hi, body) => ([*i, *lo, *hi], &body[..]),
            _ => unreachable!("`new` is given the places of loops"),
        })
    }

    /// Why they cannot be one: `Ruchy.Nest.joins` and `Ruchy.Nest.level`.
    fn apart(&self, int: &dyn Fn(Reg) -> bool) -> Option<Apart> {
        let [([c, lo, hi], body), ([d, from, end], more)] = self.loops();
        let turn = [&[Op::Move(d, c)], more].concat();
        let same = |a: Reg, b: Reg| match (src(&self.pre, a), src(&self.pre, b)) {
            (Some(a), Some(b)) => a == b,
            _ => false,
        };
        if !apart(&self.held[1..], &self.next[..1])
            || !crate::place::fusable([c, hi], body, [from, end], &turn)
        {
            Some(Apart::Uses)
        } else if int(c) != int(d) {
            Some(Apart::Kinds)
        } else if !same(lo, from) || !same(hi, end) {
            Some(Apart::Numbers)
        } else {
            None
        }
    }

    /// The two as one, and what follows: `Ruchy.Nest.both`.
    fn both(&self, deep: u32, int: &dyn Fn(Reg) -> bool, said: &mut Joined) -> Vec<Op> {
        let [([c, lo, hi], body), ([d, ..], more)] = self.loops();
        let turn = [&[Op::Move(d, c)], more].concat();
        let turn = join(deep, body.to_vec(), turn, int, said);
        let zero = match int(d) {
            true => Const::Int(0),
            false => Const::Nat(0),
        };
        let mut out = vec![Op::For(c, lo, hi, turn), Op::Const(d, zero)];
        let (behind, rest) = (self.held[1..].to_vec(), self.next[1..].to_vec());
        out.extend(join(deep, behind, rest, int, said));
        out
    }

    /// The one or the two, by what the run says of the bounds, with two new
    /// registers from `n` on: `Ruchy.guard`.
    fn asked(self, n: Reg, int: &dyn Fn(Reg) -> bool) -> Vec<Op> {
        use crate::ast::BinOp::Eq;
        let [([_, lo, hi], _), ([_, from, end], _)] = self.loops();
        let one = self.both(DEEP, int, &mut Joined::default());
        let two = [&self.held, self.next].concat();
        let mut out = self.pre;
        out.extend([
            Op::Bin(n, Eq, lo, from),
            Op::Bin(n + 1, Eq, hi, end),
            Op::If(n, vec![Op::If(n + 1, one, two.clone())], two),
        ]);
        out
    }
}

/// Whether neither names a register the other writes, and both go on to
/// what follows: `Ruchy.apart`.
fn apart(a: &[Op], b: &[Op]) -> bool {
    if leaves(a, 0) || leaves(b, 0) {
        return false;
    }
    let names = |ops: &[Op], other: &RegSet| {
        let mut found = false;
        names(ops, &mut |r| found |= other.contains(&r));
        found
    };
    let (mut wa, mut wb) = (HashSet::default(), HashSet::default());
    writes(a, &mut wa);
    writes(b, &mut wb);
    !names(b, &wa) && !names(a, &wb)
}

/// Calls `f` with each register `ops` names.
pub(crate) fn names(ops: &[Op], f: &mut dyn FnMut(Reg)) {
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
pub(crate) enum Src {
    Nat(u64),
    Int(i64),
    Reg(Reg),
    Len(Box<Src>),
    Get(Box<Src>, u32),
    Bin(crate::ast::BinOp, Box<Src>, Box<Src>),
}

impl Src {
    /// The same made of what `facts` tells of each register: `Ruchy.Src.subst`.
    pub(crate) fn subst(&self, facts: &dyn Fn(Reg) -> Option<Src>) -> Option<Src> {
        let new = |a: &Src| a.subst(facts).map(Box::new);
        Some(match self {
            Src::Nat(_) | Src::Int(_) => self.clone(),
            Src::Reg(r) => return facts(*r),
            Src::Len(a) => Src::Len(new(a)?),
            Src::Get(a, i) => Src::Get(new(a)?, *i),
            Src::Bin(o, a, b) => Src::Bin(*o, new(a)?, new(b)?),
        })
    }

    /// Whether it is made of `r`: `Ruchy.Src.uses`.
    pub(crate) fn uses(&self, r: Reg) -> bool {
        match self {
            Src::Nat(_) | Src::Int(_) => false,
            Src::Reg(x) => *x == r,
            Src::Len(a) | Src::Get(a, _) => a.uses(r),
            Src::Bin(_, a, b) => a.uses(r) || b.uses(r),
        }
    }

    /// The same value from what registers held before `op`.
    pub(crate) fn over(self, op: &Op) -> Option<Src> {
        let reg = |r: &Reg| Box::new(Src::Reg(*r));
        Some(match self {
            Src::Nat(_) | Src::Int(_) => self,
            Src::Len(a) => Src::Len(Box::new(a.over(op)?)),
            Src::Get(a, i) => Src::Get(Box::new(a.over(op)?), i),
            Src::Bin(o, a, b) => Src::Bin(o, Box::new(a.over(op)?), Box::new(b.over(op)?)),
            Src::Reg(r) => {
                let mut wrote = HashSet::default();
                writes(std::slice::from_ref(op), &mut wrote);
                match op {
                    _ if !wrote.contains(&r) => Src::Reg(r),
                    Op::Const(_, Const::Nat(n)) => Src::Nat(*n),
                    Op::Const(_, Const::Int(n)) => Src::Int(*n),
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
pub(crate) fn leaves(ops: &[Op], depth: u32) -> bool {
    ops.iter().any(|op| match op {
        Op::Ret(_) => true,
        Op::Break(n) => *n >= depth,
        Op::If(..) => inner(op).into_iter().any(|ops| leaves(ops, depth)),
        _ => inner(op).into_iter().any(|ops| leaves(ops, depth + 1)),
    })
}

/// The functions that a search looks at: those with a loop, and `main` only
/// if no other has one.
fn busy(module: &Module) -> Vec<&Func> {
    let all = module.fns.iter().filter(|f| loops_in(&f.body));
    let (main, others): (Vec<_>, Vec<_>) = all.partition(|f| f.name == "main");
    if others.is_empty() {
        main
    } else {
        others
    }
}

fn loops_in(ops: &[Op]) -> bool {
    let one = |op: &Op| matches!(op, Op::For(..)) || inner(op).into_iter().any(loops_in);
    ops.iter().any(one)
}

/// The loops that have a loop directly inside.
#[cfg(test)]
pub fn nests(module: &Module) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    for func in busy(module) {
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

/// Whether `ops` is the `then`-branch emitted by `rounds()` (jammed main loop
/// at index 2, scalar tail loop at index 5). Alpha-renaming invariant.
fn is_jam_pair_branch(ops: &[Op]) -> bool {
    use crate::ast::BinOp::{Add, Div, Mul, Sub};
    let [Op::Bin(d, Sub, hi, lo), Op::Bin(q, Div, d2, t), Op::For(_, _, q2, _), Op::Bin(m, Mul, q3, t2), Op::Bin(rem_lo, Add, lo2, m2), Op::For(_, rem_lo2, hi2, _)] =
        ops
    else {
        return false;
    };
    d2 == d
        && q2 == q
        && q3 == q
        && t2 == t
        && lo2 == lo
        && m2 == m
        && rem_lo2 == rem_lo
        && hi2 == hi
}

/// Whether the loop at `path` is itself an already-jammed outer loop (index 2
/// of a `rounds()` branch) or sits at/inside a generated scalar tail loop
/// (index 5 of a `rounds()` branch). Inner loops inside index 2 remain
/// eligible for 2D unroll-and-jam on 3-deep loop nests.
fn is_jammed_or_in_tail(mut ops: &[Op], path: &[(usize, bool)]) -> bool {
    for (depth, &(k, first)) in path.iter().enumerate() {
        if is_jam_pair_branch(ops) && (k == 5 || (k == 2 && depth + 1 == path.len())) {
            return true;
        }
        let Some(op) = ops.get(k) else {
            return false;
        };
        let mut kids = inner(op).into_iter();
        ops = if first {
            kids.next().unwrap_or(&[])
        } else {
            kids.nth(1).unwrap_or(&[])
        };
    }
    false
}

/// Like [`nests`], but skips already-jammed outer loops and scalar tail loops
/// (and nests inside scalar tail loops) emitted by `rounds()`, while preserving
/// independent sibling nests and inner nests for 2D unroll-and-jam.
pub(crate) fn unjammed_nests(module: &Module) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    for func in busy(module) {
        let mut all = Vec::new();
        loops(&func.body, &mut Vec::new(), &mut all);
        for (which, path) in all.iter().enumerate() {
            if is_jammed_or_in_tail(&func.body, path) {
                continue;
            }
            if let Some(Op::For(_, _, _, body)) = at(&func.body, path) {
                if body.iter().any(|op| matches!(op, Op::For(..))) {
                    out.push((func.name.clone(), which));
                }
            }
        }
    }
    out
}

/// The steps that put a function with a loop in place of a call, but not of
/// one in `main`: it calls what is to be made faster.
pub fn calls(module: &Module) -> Vec<Step> {
    let mut out = Vec::new();
    for func in module.fns.iter().filter(|f| f.name != "main") {
        for called in busy(module) {
            let found = call(&func.body, &called.name, &mut Vec::new());
            if found && !returns_to(module, called) {
                out.push(Step {
                    func: func.name.clone(),
                    what: What::Inline(called.name.clone()),
                });
            }
        }
    }
    out
}

/// Whether calls can pile up to the limits of the language, which a version
/// can reach sooner or later than the plain program.
pub fn can_pile(module: &Module) -> bool {
    let regs: usize = module.fns.iter().map(|f| f.regs.len()).sum();
    regs > crate::vm::MAX_STACK_REGISTERS || module.fns.iter().any(|f| returns_to(module, f))
}

/// Whether a call of `func` can lead to another.
fn returns_to(module: &Module, func: &Func) -> bool {
    let mut names = vec![func.name.clone()];
    let mut done = 0;
    while let Some(name) = names.get(done) {
        let next = module.fns.iter().find(|f| f.name == *name);
        let called = next.into_iter().flat_map(|f| {
            let claims = f.requires.iter().chain(&f.ensures).map(|c| &c.ops);
            claims.chain([&f.body]).flat_map(|ops| called(ops))
        });
        for name in called {
            if name == func.name {
                return true;
            }
            if !names.contains(&name) {
                names.push(name);
            }
        }
        done += 1;
    }
    false
}

/// The functions that `ops` call.
fn called(ops: &[Op]) -> Vec<String> {
    let mut out = Vec::new();
    for op in ops {
        if let Op::Call(_, name, _) = op {
            out.push(name.clone());
        }
        out.extend(inner(op).into_iter().flat_map(called));
    }
    out
}

/// The steps that make one loop of two: first those where the operations
/// tell that both run over the same numbers, then those that have to ask.
pub fn pairs(module: &Module) -> Vec<Step> {
    let (mut sure, mut ask) = (Vec::new(), Vec::new());
    for func in busy(module) {
        let int = |r: Reg| matches!(func.regs[r as usize], Ty::Int);
        let mut all = Vec::new();
        loops(&func.body, &mut Vec::new(), &mut all);
        for (which, a) in all.iter().enumerate() {
            for (other, b) in all.iter().enumerate().skip(which + 1) {
                let (last, end) = (a.len() - 1, b.len() - 1);
                let Some(ops) = list_at(&func.body, a).filter(|_| a[..last] == b[..end]) else {
                    continue;
                };
                let (k, m) = (a[last].0, b[end].0);
                let near = Near::new(&ops[..=k], k, &ops[k + 1..=m], m - (k + 1));
                let to = match near.apart(&int) {
                    None => &mut sure,
                    Some(Apart::Numbers) => &mut ask,
                    _ => continue,
                };
                let func = func.name.clone();
                let what = What::Fuse(which, other);
                to.push(Step { func, what });
            }
        }
    }
    sure.extend(ask);
    sure
}

/// The list that `path` goes to the end of, unless it is one of two loops
/// that `Near::asked` has left as they are.
fn list_at<'a>(ops: &'a [Op], path: &[(usize, bool)]) -> Option<&'a [Op]> {
    let ((k, first), rest) = path.split_first()?;
    if rest.is_empty() {
        return Some(ops);
    }
    let op = ops.get(*k)?;
    if matches!(op, Op::If(n, yes, _) if matches!(yes[..], [Op::If(m, ..)] if m == n + 1)) {
        return None;
    }
    list_at(inner(op).get(usize::from(!*first))?, rest)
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
