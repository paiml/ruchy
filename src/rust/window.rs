//! Runs loops over windows of their vectors where these fit.
//!
//! In `for j in 0..d` an element `x[r * d + j]` is one of the `d` elements
//! from `r * d` on. When nothing proves that these are in the vector, each
//! turn checks the arithmetic and the place, and `rustc` does not vectorize
//! the loop. So such a loop is written twice. Before it the windows are
//! taken as slices, with every check. If all of them are there, no check
//! the loop would have made on those places can fail, and the loop runs on
//! the slices. If one is not, the loop runs as it always did and faults,
//! if it does, at the turn it always did. Neither copy needs `unsafe`.
//!
//! What the first copy leaves out is the check of the arithmetic that
//! gives a place. Arithmetic without the loop's variable was done, with its
//! check, to find where the window starts. For a sum with the variable the
//! reason is `window_part_no_overflow` in `lean/prelude_proofs.lean`. This
//! holds of every program, so it does not wait for `RUCHY_LEAN`. In a loop
//! that takes a number from its variable, as in `a[i - 1]`, windows start
//! at the variable's first value, and the reason for the difference is
//! `window_difference_no_underflow`.
//!
//! A window is taken before the outermost loop at every turn of which it
//! is the same, so a row used by a loop in a loop is taken once.
//!
//! In a loop over rows, as `for r in 0..m` around the one above, the window
//! of each turn is the next `d` elements. If the rows of all turns are in
//! the vector, which is looked at once before that loop, they are taken in
//! turn from `chunks_exact`, and no turn asks whether its window is there:
//! see `chunks`. The reason that no `r * d` overflows then is
//! `window_row_in_bounds`.
//!
//! Elements that are proven need no window. A loop with no loop in it that
//! reads neighbours in a vector, as a stencil does, takes them all the
//! same: from one slice LLVM keeps the elements of a turn for the next one,
//! and moving them between vector registers costs more than loading them
//! again. It still does so if the loop does not count from 0, so a loop
//! with such a difference is written to. A loop that is known to be short
//! takes none, as opening them costs more than they gain there: see
//! `spread`.
//!
//! In any other loop, proven elements of a row, as in `x[r * d + j]`, are
//! reached from a pointer to the start of the row, which is made before the
//! loop: see `rows`. That leaves fewer operations in the loop, and LLVM
//! unrolls a short loop in a loop only if these are few. It also sees that
//! rows next to each other are at fixed distances, and keeps one of them in
//! a register instead of all. Making the pointer is safe whatever it points
//! to, as `wrapping_add` is. Each element is the one it was, read or written
//! under the theorem that it is in the vector, so no check is left out that
//! was there without this. A vector that is written has such pointers only
//! in a loop with no loop in it, as the inner loop could use its slice.

use super::sums::Sums;
use super::{bare, constant, held, inner, reg_ty};
use crate::ast::BinOp;
use crate::ir::{Func, Op, Reg};
use crate::regs::{RegMap, RegSet};
use crate::types::Ty;
use std::collections::{HashMap, HashSet};

/// The longest text of the start of a window.
const LONG: usize = 200;

/// How far apart two elements are that are neighbours.
const NEAR: i128 = 4;

/// The most turns of a loop that takes no windows for neighbours: opening
/// them costs more than they gain there.
const SHORT: i128 = 128;

/// A window: `size` elements of the vector `of` from `from` on, both texts
/// of values that are the same at every turn.
#[derive(Clone, PartialEq)]
pub(super) struct Window {
    of: Reg,
    from: String,
    size: String,
}

/// The windows in use where the program is being written.
#[derive(Clone, Default)]
pub(super) struct Windows {
    /// How many there are.
    count: usize,
    /// The window each read or write of an element uses, and its place.
    at: HashMap<*const Op, (usize, Far)>,
    /// The arithmetic that cannot overflow as the windows are there.
    smooth: HashSet<*const Op>,
    /// The pointer each proven read or write of an element in a row uses,
    /// the vector, and the variable that is added.
    rows: HashMap<*const Op, (usize, Reg, Reg)>,
    /// How many pointers there are.
    pointers: usize,
    /// The windows that a loop around gives at each of its turns.
    chunks: Vec<Window>,
    /// The strip that a read of an element uses, and its place in it.
    strips: HashMap<*const Op, (usize, u64)>,
    /// How many strips there are.
    strip_count: usize,
    /// The comparisons that are true wherever they are made.
    sure: HashSet<*const Op>,
    /// Whether this is the copy of a loop for when they are not.
    pub plain: bool,
}

/// A whole number in a loop: `base`, the text of a value that is the same
/// at every turn, and what moves with the loop, if anything does.
#[derive(Clone)]
struct Number {
    base: String,
    moves: Option<Moves>,
    /// The operations that make it.
    from: Vec<*const Op>,
}

/// How far the variable `var` of a loop is from 0, or from its first
/// value, in the register `lo`.
#[derive(Clone, Copy)]
struct Far {
    var: Reg,
    lo: Option<Reg>,
}

/// What a number has of the variable of a loop, and the text of what that
/// stays below.
#[derive(Clone)]
struct Moves {
    far: Far,
    size: String,
}

/// An element read or written.
struct Seen {
    op: *const Op,
    of: Reg,
    index: Reg,
    write: bool,
    /// Whether it needs no window: it is proven, or has one.
    done: bool,
    proven: bool,
    place: Option<Number>,
}

/// What the program gives `find`.
pub(super) struct Around<'a> {
    pub f: &'a Func,
    /// The vectors held where the loop is.
    pub held: &'a [Reg],
    /// Whether these are known not to overlap.
    pub apart: bool,
    pub proven: &'a dyn Fn(&Op) -> bool,
    pub sums: &'a Sums,
    pub windows: &'a Windows,
}

struct Search<'a> {
    around: &'a Around<'a>,
    /// How many places in the loop write each register.
    wrote: RegMap<u32>,
    seen: Vec<Seen>,
}

pub(super) fn writes(ops: &[Op], all: &mut RegMap<u32>) {
    for op in ops {
        let var = match op {
            Op::For(var, ..) => Some(*var),
            _ => None,
        };
        for r in crate::verify::parts(op).0.into_iter().chain(var) {
            *all.entry(r).or_default() += 1;
        }
        for ops in inner(op) {
            writes(ops, all);
        }
    }
}

/// Every loop in `ops`, not those in another loop.
fn loops<'a>(ops: &'a [Op], out: &mut Vec<&'a Op>) {
    for op in ops {
        if matches!(op, Op::Loop(_) | Op::For(..)) {
            out.push(op);
        } else {
            inner(op).into_iter().for_each(|ops| loops(ops, out));
        }
    }
}

impl Search<'_> {
    fn nat(&self, r: Reg) -> bool {
        matches!(reg_ty(self.around.f, r).map(bare), Ok(Ty::Nat))
    }

    /// What is known of the number in `r`. A register the loop does not
    /// write is the same at every turn.
    fn number(&self, known: &RegMap<Number>, r: Reg) -> Option<Number> {
        if let Some(n) = known.get(&r) {
            return Some(n.clone());
        }
        (self.nat(r) && !self.wrote.contains_key(&r)).then(|| fixed(format!("r{r}")))
    }

    /// The number an operation makes from ones that are known.
    fn made(&self, known: &RegMap<Number>, op: &Op) -> Option<(Reg, Number)> {
        let (d, number) = match op {
            Op::Const(d, c) => (*d, fixed(constant(c))),
            Op::Move(d, a) => (*d, self.number(known, *a)?),
            Op::Bin(d, kind, a, b) => {
                let (a, b) = (self.number(known, *a)?, self.number(known, *b)?);
                // Before the difference comes nothing but the variable: a
                // sum could overflow though the place fits.
                let first = |m: &Moves| m.far.lo.is_some() && a.from.is_empty();
                let word = match (kind, &a.moves, &b.moves) {
                    (BinOp::Add, None, _) | (BinOp::Add, _, None) => "add",
                    (BinOp::Mul, None, None) => "mul",
                    (BinOp::Sub, None, None) => "sub",
                    (BinOp::Sub, Some(m), None) if first(m) => "sub",
                    _ => return None,
                };
                let base = format!("{}.checked_{word}({})?", a.base, b.base);
                let from = a.from.into_iter().chain(b.from);
                let from = from.chain([std::ptr::from_ref(op)]).collect();
                let moves = a.moves.or(b.moves);
                (*d, Number { base, moves, from })
            }
            _ => return None,
        };
        let once = self.wrote.get(&d) == Some(&1);
        (once && self.nat(d) && number.base.len() <= LONG).then_some((d, number))
    }

    /// The variable of a loop in the loop, if what it stays below is the
    /// same at every turn.
    fn variable(&self, known: &RegMap<Number>, op: &Op) -> Option<(Reg, Number)> {
        let Op::For(var, lo, hi, ops) = op else {
            return None;
        };
        let same = |r: &Reg| self.number(known, *r).filter(|n| n.moves.is_none());
        let hi = same(hi)?.base;
        let once = self.nat(*var) && self.wrote.get(var) == Some(&1);
        once.then(|| (*var, turns(*var, *lo, same(lo).map(|n| n.base), hi, ops)))
    }

    /// Goes through `ops` in order. What a branch or a loop finds out
    /// holds only in it.
    fn walk(&mut self, ops: &[Op], known: &mut RegMap<Number>) {
        for op in ops {
            let place = match op {
                Op::Index(_, a, i) => Some((*a, *i, false)),
                Op::SetIndex(_, a, i, _) => Some((*a, *i, true)),
                _ => None,
            };
            if let Some((of, i, write)) = place.filter(|(a, ..)| self.around.held.contains(a)) {
                let id = std::ptr::from_ref(op);
                let proven = (self.around.proven)(op);
                self.seen.push(Seen {
                    op: id,
                    of,
                    index: i,
                    write,
                    done: proven || self.around.windows.at.contains_key(&id),
                    proven,
                    place: self.number(known, i),
                });
            }
            for ops in inner(op) {
                let mut known = known.clone();
                known.extend(self.variable(&known, op));
                self.walk(ops, &mut known);
            }
            known.extend(self.made(known, op));
        }
    }

    /// Has the elements of a vector that is only read take windows, though
    /// they are proven, if they are neighbours. `range` is where the loop
    /// starts and ends.
    fn spread(&mut self, range: [Reg; 2]) {
        let sums = self.around.sums;
        let [lo, hi] = range;
        if sums.apart(hi, lo).is_some_and(|turns| turns <= SHORT) {
            return;
        }
        let written: RegSet = self.seen.iter().filter(|s| s.write).map(|s| s.of).collect();
        let place = |s: &Seen| s.place.as_ref()?.moves.as_ref().map(|m| m.far.var);
        let near = |a: &Seen, b: &Seen| {
            let apart = || sums.apart(a.index, b.index);
            a.of == b.of
                && place(a).is_some()
                && place(a) == place(b)
                && apart().is_some_and(|k| (1..=NEAR).contains(&k.abs()))
        };
        let one = |s: &Seen| {
            !written.contains(&s.of)
                && !self.around.windows.at.contains_key(&s.op)
                && self.seen.iter().any(|other| near(s, other))
        };
        let taken: Vec<bool> = self.seen.iter().map(one).collect();
        for (s, taken) in self.seen.iter_mut().zip(taken) {
            s.done &= !taken;
        }
    }

    /// Gives the element `one` its window, a new one if it is not in
    /// `list`. `None` if it needs one and there is none for it. A vector
    /// the loop writes has one window or none, as two could overlap; with
    /// `whole`, the loop also uses the vector in some other way.
    fn window(&self, one: &Seen, whole: bool, new: &mut New) -> Option<()> {
        let mut of = self.seen.iter().filter(|s| s.of == one.of);
        let written = of.clone().any(|s| s.write);
        if (written && of.all(|s| s.done)) || (!written && one.done) {
            return Some(());
        }
        let place = one.place.as_ref()?;
        let Moves { far, size } = place.moves.clone()?;
        let window = Window {
            of: one.of,
            from: place.base.clone(),
            size,
        };
        let k = (new.list.iter().position(|(w, _)| *w == window)).unwrap_or(new.list.len());
        let first = k == new.list.len();
        if written && (whole || (first && new.list.iter().any(|(w, _)| w.of == one.of))) {
            return None;
        }
        if first {
            new.list.push((window, written));
        }
        new.at.insert(one.op, (k, far));
        new.smooth.extend(&place.from);
        Some(())
    }
}

fn fixed(base: String) -> Number {
    Number {
        base,
        moves: None,
        from: Vec::new(),
    }
}

/// The variable `var` of a loop over `ops` that starts at the value of the
/// register `lo` and stays below `hi`. It is counted from its first value,
/// `start`, only where a number is taken from it: a window from 0 on is the
/// same in more loops.
fn turns(var: Reg, lo: Reg, start: Option<String>, hi: String, ops: &[Op]) -> Number {
    let start = start.filter(|_| lowered(ops, var));
    let lo = start.is_some().then_some(lo);
    let size = match &start {
        Some(start) => format!("{hi}.saturating_sub({start})"),
        None => hi,
    };
    let far = Far { var, lo };
    Number {
        moves: Some(Moves { far, size }),
        ..fixed(start.unwrap_or("0u64".to_string()))
    }
}

/// Whether `ops` take a number from the variable `var`.
fn lowered(ops: &[Op], var: Reg) -> bool {
    ops.iter().any(|op| {
        matches!(op, Op::Bin(_, BinOp::Sub, a, _) if *a == var)
            || inner(op).into_iter().any(|ops| lowered(ops, var))
    })
}

/// The windows to take before one loop, each with whether the loop writes
/// elements of it.
#[derive(Default)]
pub(super) struct New {
    list: Vec<(Window, bool)>,
    at: HashMap<*const Op, (usize, Far)>,
    smooth: HashSet<*const Op>,
}

/// The windows to take before the loop `op`. For one with no loop in it,
/// there are some if it needs any and then no check on an element is left.
/// For another one, there are some if they save a loop in it from taking
/// them at every turn, or if no check on an element is left in it or in the
/// loops in it.
pub(super) fn find(around: &Around, op: &Op) -> Option<New> {
    let Op::For(_, _, _, ops) = op else {
        return None;
    };
    if around.windows.plain {
        return None;
    }
    let mut nested = Vec::new();
    loops(ops, &mut nested);
    if nested.is_empty() {
        return search(around, op, true);
    }
    if !kept(around, &nested) {
        return None;
    }
    let some = search(around, op, false).filter(|new| saves(around, &nested, new));
    some.or_else(|| search(around, op, true))
}

/// Whether no loop in `nested` is written as a closure or holds a vector
/// that is not held yet. Such a loop could not use the windows.
fn kept(around: &Around, nested: &[&Op]) -> bool {
    nested.iter().flat_map(|op| inner(op)).all(|ops| {
        let all = held(around.f, ops);
        let mut deeper = Vec::new();
        loops(ops, &mut deeper);
        all.iter().all(|(r, _)| around.held.contains(r))
            && (around.apart || all.len() < 2 || all.iter().all(|(_, written)| !written))
            && kept(around, &deeper)
    })
}

/// Whether a loop in `nested`, or in one of these, that would take windows
/// of its own finds one of them in `new`.
fn saves(around: &Around, nested: &[&Op], new: &New) -> bool {
    nested.iter().any(|op| {
        let mut deeper = Vec::new();
        inner(op)
            .into_iter()
            .for_each(|ops| loops(ops, &mut deeper));
        if deeper.is_empty() {
            search(around, op, true).is_some_and(|w| w.at.keys().any(|id| new.at.contains_key(id)))
        } else {
            saves(around, &deeper, new)
        }
    })
}

/// What is seen of the elements in the loop `op`.
fn seen<'a>(around: &'a Around<'a>, op: &Op) -> Option<Search<'a>> {
    let Op::For(var, lo, hi, ops) = op else {
        return None;
    };
    let mut wrote = HashMap::default();
    writes(ops, &mut wrote);
    let mut search = Search {
        around,
        wrote,
        seen: Vec::new(),
    };
    let mut known = HashMap::default();
    if search.nat(*var) && !search.wrote.contains_key(var) {
        let start = Some(format!("r{lo}"));
        known.insert(*var, turns(*var, *lo, start, format!("r{hi}"), ops));
    }
    search.walk(ops, &mut known);
    Some(search)
}

/// The vectors that `ops` also use in some way other than an element.
fn wholes(ops: &[Op]) -> impl Fn(Reg) -> bool + '_ {
    let mut used = super::Uses::default();
    super::uses(ops, &mut used);
    move |of| used.other.contains(&of) || measured(ops, of)
}

/// The windows the elements in the loop `op` can have, if any; with `all`,
/// only if every element that needs one has one.
fn search(around: &Around, op: &Op, all: bool) -> Option<New> {
    let mut search = seen(around, op)?;
    if let (true, Op::For(_, lo, hi, _)) = (all, op) {
        search.spread([*lo, *hi]);
    }
    let whole = wholes(inner(op).into_iter().next()?);
    let mut tried = New::default();
    let failed = |s: &&Seen| search.window(s, whole(s.of), &mut tried).is_none();
    let none: Vec<&Seen> = search.seen.iter().filter(failed).collect();
    if all && !none.is_empty() {
        return None;
    }
    // A vector the loop writes is used through its window everywhere or
    // nowhere, and then no arithmetic is safe because of that window.
    let written = |of: Reg| search.seen.iter().any(|s| s.of == of && s.write);
    let out: RegSet = none.iter().map(|s| s.of).filter(|r| written(*r)).collect();
    let mut new = New::default();
    for one in search.seen.iter().filter(|s| !out.contains(&s.of)) {
        let _ = search.window(one, whole(one.of), &mut new);
    }
    (!new.list.is_empty()).then_some(new)
}

/// The windows that every turn of the loop `op` takes for the loops in it,
/// if there are any and each is the next row of a vector `op` only reads:
/// `size` elements from `var * size` on. The size is a register `op` does
/// not write.
pub(super) fn chunks(around: &Around, op: &Op) -> Option<Vec<Window>> {
    let Op::For(var, _, _, ops) = op else {
        return None;
    };
    let mut nested = Vec::new();
    loops(ops, &mut nested);
    let mut wrote = HashMap::default();
    writes(ops, &mut wrote);
    let moved = wrote.contains_key(var) || around.windows.starts_at_first(*var);
    if around.windows.plain || moved || nested.is_empty() || !kept(around, &nested) {
        return None;
    }
    let mut list = Vec::new();
    taken(around, &nested, &mut list)?;
    let vectors = held(around.f, ops);
    let row = |w: &Window| {
        let size = w.size.strip_prefix('r').and_then(|r| r.parse::<Reg>().ok());
        let place = [
            format!("r{var}.checked_mul({})?", w.size),
            format!("{}.checked_mul(r{var})?", w.size),
        ];
        size.is_some_and(|r| !wrote.contains_key(&r))
            && vectors.contains(&(w.of, false))
            && place.iter().any(|p| {
                w.from == format!("{p}.checked_add(0u64)?")
                    || w.from == format!("0u64.checked_add({p})?")
            })
    };
    (!list.is_empty() && list.iter().all(row)).then_some(list)
}

/// Adds the windows the loops in `nested` will take to `list`. `None` if
/// one that takes some would have a loop in it that may take more.
fn taken(around: &Around, nested: &[&Op], list: &mut Vec<Window>) -> Option<()> {
    for op in nested {
        let mut deeper = Vec::new();
        for ops in inner(op) {
            loops(ops, &mut deeper);
        }
        let Some(new) = find(around, op) else {
            taken(around, &deeper, list)?;
            continue;
        };
        if !deeper.is_empty() {
            search(around, op, true)?;
        }
        for (window, _) in new.list {
            if !list.contains(&window) {
                list.push(window);
            }
        }
    }
    Some(())
}

impl Rows {
    /// The element at `op` is at `var` in `row`.
    fn add(&mut self, op: *const Op, var: Reg, row: (Reg, bool, String)) {
        let k = self.list.iter().position(|r| *r == row);
        let k = k.unwrap_or(self.list.len());
        if k == self.list.len() {
            self.list.push(row);
        }
        self.at.push((op, k, var));
    }
}

/// Where the row of a proven element starts and the variable that goes
/// along it, if it is not in a window.
fn from_a_row(around: &Around, s: &Seen) -> Option<(String, Reg)> {
    let n = s.place.as_ref().filter(|_| s.proven)?;
    let far = n.moves.as_ref()?.far;
    let taken = around.windows.at.contains_key(&s.op) || around.windows.rows.contains_key(&s.op);
    let free = far.lo.is_none() && !taken;
    free.then(|| (n.base.clone(), far.var))
}

/// The pointers to take before the loop `op`: for each the vector, whether
/// the loop writes it, and where the row starts.
#[derive(Default)]
pub(super) struct Rows {
    list: Vec<(Reg, bool, String)>,
    at: Vec<(*const Op, usize, Reg)>,
}

/// The rows of proven elements in `op`, if it is a loop that has any. A
/// vector the loop writes is used through pointers alone or not at all: a
/// use of its slice would end what the pointers may reach.
pub(super) fn rows(around: &Around, op: &Op) -> Option<Rows> {
    let ops = inner(op).into_iter().next()?;
    let mut nested = Vec::new();
    loops(ops, &mut nested);
    if around.windows.plain {
        return None;
    }
    let search = seen(around, op)?;
    let whole = wholes(ops);
    let mut new = Rows::default();
    for s in &search.seen {
        let same: Vec<&Seen> = search.seen.iter().filter(|o| o.of == s.of).collect();
        let write = same.iter().any(|o| o.write);
        let places: Vec<_> = same.iter().map(|o| from_a_row(around, o)).collect();
        if write && (!nested.is_empty() || whole(s.of) || places.contains(&None)) {
            continue;
        }
        let Some((from, var)) = from_a_row(around, s) else {
            continue;
        };
        // One that starts at 0 gains nothing by itself.
        let others = || places.iter().flatten().any(|p| p.0 != from);
        if from == "0u64" && !(write && others()) {
            continue;
        }
        new.add(s.op, var, (s.of, write, from));
    }
    (!new.list.is_empty()).then_some(new)
}

/// Whether `ops` read the length of the vector `a`.
fn measured(ops: &[Op], a: Reg) -> bool {
    ops.iter().any(|op| {
        matches!(op, Op::Len(_, b) if *b == a) || inner(op).into_iter().any(|ops| measured(ops, a))
    })
}

impl Windows {
    /// The value of `op` if it is simpler with the windows there; of an element
    /// its place.
    pub(super) fn value(&self, op: &Op) -> Option<(Reg, String)> {
        let id = std::ptr::from_ref(op);
        match op {
            Op::Index(d, ..) => Some((*d, self.element(op)?)),
            Op::Bin(d, ..) if self.sure.contains(&id) => Some((*d, "true".to_string())),
            Op::Bin(d, kind, a, b) if self.smooth.contains(&id) => {
                let word = match kind {
                    BinOp::Add => "add",
                    BinOp::Sub => "sub",
                    _ => "mul",
                };
                Some((*d, format!("/* WINDOW */ r{a}.wrapping_{word}(r{b})")))
            }
            _ => None,
        }
    }

    /// The element that `op` reads or writes, if it is in a window.
    pub(super) fn element(&self, op: &Op) -> Option<String> {
        if let Some((k, at)) = self.strips.get(&std::ptr::from_ref(op)) {
            return Some(format!("s{k}[{at}]"));
        }
        let (k, far) = self.at.get(&std::ptr::from_ref(op))?;
        let Far { var, lo } = far;
        Some(match lo {
            Some(lo) => format!("w{k}[r{var}.wrapping_sub(r{lo}) as usize]"),
            None => format!("w{k}[r{var} as usize]"),
        })
    }

    /// Takes the windows `new` of `chunks`, for the loop from `lo` to `hi`.
    /// The condition under which all its turns have theirs. `v` and a number
    /// is what gives them, and `c` and that number is the one of a turn.
    pub(super) fn split(&mut self, new: Vec<Window>, lo: Reg, hi: Reg) -> String {
        let (mut some, mut all) = (String::new(), String::new());
        for (k, Window { of, size, .. }) in (self.chunks.len()..).zip(&new) {
            some += &format!("Some(v{k}), ");
            all += &format!("rows(h{of}, r{lo}, r{hi}, {size}), ");
        }
        self.chunks.extend(new);
        format!("if let ({some}) = ({all}) {{")
    }

    /// How a loop from `lo` to `hi`, with its count in `_i` and `label`,
    /// goes through the last `n` windows of `split`: what each turn gets,
    /// and from what.
    pub(super) fn zipped(&self, n: usize, label: u32, [lo, hi]: [Reg; 2]) -> [String; 2] {
        let (mut each, mut all) = (format!("_i{label}"), format!("(r{lo}..r{hi})"));
        for k in self.chunks.len() - n..self.chunks.len() {
            each = format!("({each}, c{k})");
            all += &format!(".zip(v{k})");
        }
        [each, all]
    }

    /// Takes `new` too, if a loop around gives all of it. The line before
    /// the loop.
    pub(super) fn given(&mut self, new: &New) -> Option<String> {
        let at = |(w, _): &(Window, bool)| self.chunks.iter().position(|c| c == w);
        let from: Option<Vec<usize>> = new.list.iter().map(at).collect();
        let (mut names, mut values) = (String::new(), String::new());
        for (k, c) in (self.count..).zip(from?) {
            names += &format!("w{k}, ");
            values += &format!("c{c}, ");
        }
        Some(format!("let ({names}) = ({values});"))
    }

    /// Takes `new` too. The lines before the loop that make its pointers.
    /// Those to a vector the loop writes are all made from one, as a second
    /// one from the slice would end what the first may reach.
    pub(super) fn point(&mut self, new: Rows) -> Vec<String> {
        let mut lines = Vec::new();
        let mut made = RegSet::default();
        for (k, (of, write, from)) in (self.pointers..).zip(&new.list) {
            if made.insert(*of) {
                let mark = if *write { "_mut" } else { "" };
                lines.push(format!(
                    "let (m{of}, p{of}) = (h{of}.len(), h{of}.as{mark}_ptr());"
                ));
            }
            let from = from.replace(".checked_", ".wrapping_").replace(")?", ")");
            lines.push(format!("let q{k} = p{of}.wrapping_add(({from}) as usize);"));
        }
        let of = |k: usize| new.list[k].0;
        let first = self.pointers;
        self.rows
            .extend((new.at.iter()).map(|(op, k, var)| (*op, (first + k, of(*k), *var))));
        self.pointers += new.list.len();
        lines
    }

    /// The length of the vector and the place in memory of the element that
    /// `op` reads or writes, if it is in a row.
    pub(super) fn row(&self, op: &Op) -> Option<[String; 2]> {
        let (k, of, var) = self.rows.get(&std::ptr::from_ref(op))?;
        Some([
            format!("m{of}"),
            format!("*q{k}.wrapping_add(r{var} as usize)"),
        ])
    }

    /// Has the loop being written use `count` strips more, whose elements are
    /// read at `at`, with the arithmetic `smooth` and the comparison `test`.
    /// The number of the first strip.
    pub(super) fn strips(
        &mut self,
        count: usize,
        at: Vec<(*const Op, usize, u64)>,
        smooth: Vec<*const Op>,
        test: Option<*const Op>,
    ) -> usize {
        let first = self.strip_count;
        self.strip_count += count;
        let at = at.into_iter().map(|(op, k, at)| (op, (first + k, at)));
        self.strips.extend(at);
        self.smooth.extend(smooth);
        self.sure.extend(test);
        first
    }

    /// Whether a window in use starts at the first value of `var`.
    pub(super) fn starts_at_first(&self, var: Reg) -> bool {
        (self.at.values()).any(|(_, far)| far.var == var && far.lo.is_some())
    }

    /// Has the loop being written use `new`.
    pub(super) fn take(&mut self, new: New) {
        let first = self.count;
        self.at.extend(
            new.at
                .into_iter()
                .map(|(op, (k, far))| (op, (first + k, far))),
        );
        self.smooth.extend(new.smooth);
        self.count += new.list.len();
    }

    /// Takes `new` too. The lines before the two copies of the loop: where
    /// each window starts and its size, and the condition under which the
    /// first copy runs. A number that does not fit is `usize::MAX`, where no
    /// window is: LLVM leaves such numbers before an outer loop, and a branch
    /// for each in this one. It leaves out the bounds checks of the windows
    /// where it sees that their size is that of the loop, so the size is
    /// compared with it once more.
    pub(super) fn open(&mut self, new: New) -> [String; 4] {
        let mut numbers: Vec<(&str, String)> = Vec::new();
        let (mut some, mut all, mut each) = (String::new(), String::new(), String::new());
        for (k, (window, written)) in (self.count..).zip(&new.list) {
            let [from, size] = [(&window.from, 'b'), (&window.size, 'n')].map(|(text, letter)| {
                if text == "0u64" {
                    return "0".to_string();
                }
                let known = numbers.iter().find(|(known, _)| known == text);
                known.map(|(_, name)| name.clone()).unwrap_or_else(|| {
                    numbers.push((text, format!("{letter}{k}")));
                    format!("{letter}{k}")
                })
            });
            let get = if *written { "get_mut" } else { "get" };
            each += &format!("w{k}, ");
            some += &format!("Some(w{k}), ");
            let of = window.of;
            all += &format!("h{of}.{get}({from}..).and_then(|w| w.{get}(..{size})), ");
        }
        let (mut names, mut values, mut sizes) = (String::new(), String::new(), Vec::new());
        for (text, name) in &numbers {
            names += &format!("{name}, ");
            values += &format!("usize::try_from({text}).ok()?, ");
            // Another size may not fit, and is not a number of the loop.
            if let Some(k) = name.strip_prefix('n').filter(|_| !text.contains('?')) {
                sizes.push(format!("w{k}.len() as u64 == {text}"));
            }
        }
        let same = match sizes.is_empty() {
            true => String::new(),
            false => format!("if {} ", sizes.join(" && ")),
        };
        let count = numbers.len();
        self.take(new);
        [
            format!("if let Some(({each})) = {{"),
            format!(
                "    let [{names}] = (|| Some([{values}]))().unwrap_or([usize::MAX; {count}]);"
            ),
            format!("    match ({all}) {{ ({some}) {same}=> Some(({each})), _ => None }}"),
            "} {".to_string(),
        ]
    }
}

#[cfg(test)]
mod tests {
    fn emitted(body: &str) -> String {
        let src = format!("def f (x : Vec f64 n) (d : Nat) (r : Nat) : f64 :=\n{body}\ndef main : f64 := f [1.0, 2.0] 1 0\n");
        let prog = crate::parse::parse(&src).unwrap();
        let module = crate::lower::lower(&crate::check::check(&prog).unwrap());
        crate::rust::emit(&module, "t.ruchy").unwrap()
    }

    #[test]
    fn a_row_is_read_through_a_window() {
        let text =
            emitted("  let mut s := 0.0\n  for j in 0..d do\n    s := s + x[r * d + j]\n  s");
        assert!(text.contains("checked_mul"), "{text}");
        assert!(
            text.contains("(Some(w0), ) if w0.len() as u64 == r"),
            "{text}"
        );
        assert!(text.contains("w0[r"), "{text}");
        // The other copy keeps its checks.
        assert!(text.contains("} else {"), "{text}");
        assert!(text.contains("at(i128::from("), "{text}");
        assert!(!text.contains("unsafe {"), "{text}");
    }

    #[test]
    fn a_place_before_the_variable_has_a_window_from_the_first_turn_on() {
        let text =
            emitted("  let mut s := 0.0\n  for i in 1..d do\n    s := s + x[i - 1] * x[i]\n  s");
        assert!(text.contains(".checked_sub(1u64)?"), "{text}");
        assert!(text.contains(".saturating_sub(r"), "{text}");
        assert!(text.contains("(Some(w0), Some(w1), )"), "{text}");
        // A sum before the difference can overflow though the place fits.
        let text =
            emitted("  let mut s := 0.0\n  for i in 1..d do\n    s := s + x[i + r - 1]\n  s");
        assert!(!text.contains("Some(w0)"), "{text}");
    }

    /// `rustc` leaves out the bounds checks of windows it knows to be as long
    /// as the loop: so no window has a size that is only equal to that.
    #[test]
    fn windows_of_one_size_name_one_number() {
        let text =
            emitted("  let mut s := 0.0\n  for i in 0..d do\n    s := s + x[i] * x[r + i]\n  s");
        assert!(text.contains("let [n0, b1, ] ="), "{text}");
        assert_eq!(text.matches("(..n0)").count(), 2, "{text}");
        // LLVM learns once that it is the number of turns.
        assert_eq!(text.matches(".len() as u64 == ").count(), 1, "{text}");
    }

    #[test]
    fn a_vector_written_at_two_places_has_no_window() {
        let text = emitted("  let mut a := zeros 9\n  for j in 0..d do\n    a[r * d + j] := a[r + j] + 1.0\n  a[0]");
        assert!(!text.contains("Some(w0)"), "{text}");
        let text = emitted("  let mut a := zeros 9\n  for j in 0..d do\n    a[r * d + j] := a[r * d + j] + 1.0\n  a[0]");
        assert!(text.contains("get_mut(..n0)"), "{text}");
    }

    #[test]
    fn a_place_that_is_not_the_variable_plus_a_fixed_number_has_no_window() {
        for place in ["j * d", "j + j", "d - j"] {
            let text = emitted(&format!(
                "  let mut s := 0.0\n  for j in 0..d do\n    s := s + x[{place}]\n  s"
            ));
            assert!(!text.contains("Some(w0)"), "{place}: {text}");
        }
    }

    /// The lines of `text` that take windows, by the variables they name.
    fn taken(text: &str) -> Vec<&str> {
        let lines = text.lines().map(str::trim);
        lines.filter(|l| l.contains("=> Some((w")).collect()
    }

    #[test]
    fn a_window_is_taken_before_the_outermost_loop_it_is_the_same_in() {
        let text = emitted("  let mut s := 0.0\n  for i in 0..d do\n    for j in 0..d do\n      s := s + x[r * d + j]\n  s");
        assert_eq!(taken(&text).len(), 1, "{text}");
        let at = text.find("Some(w0)").unwrap();
        assert!(text[at..].contains("'l0:"), "{text}");
        // One that moves with the outer loop is taken in it.
        let text = emitted("  let mut s := 0.0\n  for i in 0..d do\n    for j in 0..d do\n      s := s + x[i * r + j]\n  s");
        assert_eq!(taken(&text).len(), 1, "{text}");
        assert!(text.find("'l0:") < text.find("Some(w0)"), "{text}");
    }

    #[test]
    fn a_loop_over_rows_looks_once_whether_they_are_there() {
        let text = emitted("  let mut s := 0.0\n  for i in 0..d do\n    for j in 0..d do\n      s := s + x[i * d + j]\n  s");
        assert!(taken(&text).is_empty(), "{text}");
        let at = text.find("if let (Some(v0), ) = (rows(h").unwrap();
        assert!(text[at..].contains("'l0: for (_i0, c0) in"), "{text}");
        assert!(text[at..].contains("let (w0, ) = (c0, );"), "{text}");
        // The other copy keeps its checks.
        assert!(text[at..].contains("} else {"), "{text}");
        assert!(text.contains("at(i128::from("), "{text}");
        // The windows are apart, or overlap, or are of another size: each
        // turn asks for its own.
        for (rows, place) in [
            ("0..d", "i * r + j"),
            ("0..d", "i * d + r + j"),
            ("0..d", "(i + 1) * d + j"),
        ] {
            let text = emitted(&format!(
                "  let mut s := 0.0\n  for i in {rows} do\n    for j in 0..d do\n      s := s + x[{place}]\n  s"
            ));
            assert!(!text.contains("Some(v0)"), "{place}: {text}");
            assert_eq!(taken(&text).len(), 1, "{place}: {text}");
        }
    }

    #[test]
    fn windows_in_windows_have_names_of_their_own() {
        let text = emitted("  let mut s := 0.0\n  for i in 0..d do\n    for j in 0..d do\n      s := s + x[r * d + j] * x[i * d + j]\n  s");
        let lines = taken(&text);
        assert_eq!(lines.len(), 2, "{text}");
        assert!(
            lines[0].contains("Some(w0)") && lines[1].contains("Some(w1)"),
            "{text}"
        );
    }

    #[test]
    fn arithmetic_for_a_vector_that_lost_its_window_keeps_its_checks() {
        // `a` is written at two places in the outer loop.
        let text = emitted("  let mut a := zeros 9\n  for i in 0..d do\n    a[r + i] := 1.0\n    for j in 0..d do\n      a[r * d + j] := x[r + j]\n  a[0]");
        assert!(!text.contains("get_mut(..n0)"), "{text}");
    }

    #[test]
    fn a_loop_with_loops_has_windows_if_no_check_is_left_in_it() {
        let text = emitted("  let mut s := 0.0\n  for i in 0..d do\n    s := s + x[r * d + i]\n    for j in 0..2 do\n      s := s + 1.0\n  s");
        assert_eq!(taken(&text).len(), 1, "{text}");
        assert!(text.find("Some(w0)") < text.find("'l0:"), "{text}");
        // The place in the loop in it moves with both loops' variables.
        let text = emitted("  let mut s := 0.0\n  for i in 0..d do\n    s := s + x[r * d + i]\n    for j in 0..2 do\n      s := s + x[i * j]\n  s");
        assert!(taken(&text).is_empty(), "{text}");
    }
}
