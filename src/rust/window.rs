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
//! Elements that are proven need no window. A loop with no loop in it that
//! reads a vector at two or more distances from its variable, as a stencil
//! does, takes them all the same: from one slice LLVM keeps the elements
//! of a turn for the next one, and moving them between vector registers
//! costs more than loading them again. It still does so if the loop does
//! not count from 0, so a loop with such a difference is written to.

use super::{bare, constant, held, inner, reg_ty};
use crate::ast::BinOp;
use crate::ir::{Func, Op, Reg};
use crate::types::Ty;
use std::collections::{HashMap, HashSet};

/// The longest text of the start of a window.
const LONG: usize = 200;

/// A window: `size` elements of the vector `of` from `from` on, both texts
/// of values that are the same at every turn.
#[derive(Clone, PartialEq)]
struct Window {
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
    write: bool,
    /// Whether it needs no window: it is proven, or has one.
    done: bool,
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
    pub windows: &'a Windows,
}

struct Search<'a> {
    around: &'a Around<'a>,
    /// How many places in the loop write each register.
    wrote: HashMap<Reg, u32>,
    seen: Vec<Seen>,
}

fn writes(ops: &[Op], all: &mut HashMap<Reg, u32>) {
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
    fn number(&self, known: &HashMap<Reg, Number>, r: Reg) -> Option<Number> {
        if let Some(n) = known.get(&r) {
            return Some(n.clone());
        }
        (self.nat(r) && !self.wrote.contains_key(&r)).then(|| fixed(format!("r{r}")))
    }

    /// The number an operation makes from ones that are known.
    fn made(&self, known: &HashMap<Reg, Number>, op: &Op) -> Option<(Reg, Number)> {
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
    fn variable(&self, known: &HashMap<Reg, Number>, op: &Op) -> Option<(Reg, Number)> {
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
    fn walk(&mut self, ops: &[Op], known: &mut HashMap<Reg, Number>) {
        for op in ops {
            let place = match op {
                Op::Index(_, a, i) => Some((*a, *i, false)),
                Op::SetIndex(_, a, i, _) => Some((*a, *i, true)),
                _ => None,
            };
            if let Some((of, i, write)) = place.filter(|(a, ..)| self.around.held.contains(a)) {
                let id = std::ptr::from_ref(op);
                self.seen.push(Seen {
                    op: id,
                    of,
                    write,
                    done: (self.around.proven)(op) || self.around.windows.at.contains_key(&id),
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
    /// they are proven, if they are at different distances from a variable.
    fn spread(&mut self) {
        let at = |s: &Seen| {
            let place = s.place.as_ref()?;
            Some((s.of, place.moves.as_ref()?.far.var, place.base.clone()))
        };
        let places: Vec<_> = self.seen.iter().map(at).collect();
        let written: HashSet<Reg> = self.seen.iter().filter(|s| s.write).map(|s| s.of).collect();
        for (one, place) in self.seen.iter_mut().zip(&places) {
            let Some((of, var, base)) = place else {
                continue;
            };
            let other = |p: &(Reg, Reg, String)| p.0 == *of && p.1 == *var && p.2 != *base;
            let apart = places.iter().flatten().any(other);
            if apart && !written.contains(of) && !self.around.windows.at.contains_key(&one.op) {
                one.done = false;
            }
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
/// them at every turn.
pub(super) fn find(around: &Around, op: &Op) -> Option<New> {
    let Op::For(_, _, _, ops) = op else {
        return None;
    };
    if around.windows.plain {
        return None;
    }
    let mut nested = Vec::new();
    loops(ops, &mut nested);
    let new = search(around, op, nested.is_empty())?;
    (nested.is_empty() || (kept(around, &nested) && saves(around, &nested, &new))).then_some(new)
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

/// The windows the elements in the loop `op` can have, if any; with `all`,
/// only if every element that needs one has one.
fn search(around: &Around, op: &Op, all: bool) -> Option<New> {
    let Op::For(var, lo, hi, ops) = op else {
        return None;
    };
    let mut wrote = HashMap::new();
    writes(ops, &mut wrote);
    let mut search = Search {
        around,
        wrote,
        seen: Vec::new(),
    };
    let mut known = HashMap::new();
    if search.nat(*var) && !search.wrote.contains_key(var) {
        let start = Some(format!("r{lo}"));
        known.insert(*var, turns(*var, *lo, start, format!("r{hi}"), ops));
    }
    search.walk(ops, &mut known);
    if all {
        search.spread();
    }
    let mut used = super::Uses::default();
    super::uses(ops, &mut used);
    let whole = |of: Reg| used.other.contains(&of) || measured(ops, of);
    let mut tried = New::default();
    let failed = |s: &&Seen| search.window(s, whole(s.of), &mut tried).is_none();
    let none: Vec<&Seen> = search.seen.iter().filter(failed).collect();
    if all && !none.is_empty() {
        return None;
    }
    // A vector the loop writes is used through its window everywhere or
    // nowhere, and then no arithmetic is safe because of that window.
    let written = |of: Reg| search.seen.iter().any(|s| s.of == of && s.write);
    let out: HashSet<Reg> = none.iter().map(|s| s.of).filter(|r| written(*r)).collect();
    let mut new = New::default();
    for one in search.seen.iter().filter(|s| !out.contains(&s.of)) {
        let _ = search.window(one, whole(one.of), &mut new);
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
    /// The value of `op` if it is simpler with the windows there.
    pub(super) fn value(&self, op: &Op) -> Option<(Reg, String)> {
        let id = std::ptr::from_ref(op);
        match op {
            Op::Index(d, ..) => Some((*d, format!("{}.clone()", self.element(op)?))),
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
        let (k, far) = self.at.get(&std::ptr::from_ref(op))?;
        let Far { var, lo } = far;
        Some(match lo {
            Some(lo) => format!("w{k}[r{var}.wrapping_sub(r{lo}) as usize]"),
            None => format!("w{k}[r{var} as usize]"),
        })
    }

    /// Whether a window in use starts at the first value of `var`.
    pub(super) fn starts_at_first(&self, var: Reg) -> bool {
        (self.at.values()).any(|(_, far)| far.var == var && far.lo.is_some())
    }

    /// Takes `new` too. The lines before the two copies of the loop: where
    /// each window starts and its size, and the condition under which the
    /// first copy runs.
    pub(super) fn open(&mut self, new: New) -> [String; 2] {
        let (mut names, mut values) = (String::new(), String::new());
        let (mut some, mut all) = (String::new(), String::new());
        for (k, (window, written)) in (self.count..).zip(&new.list) {
            let Window { of, from, size } = window;
            let get = if *written { "get_mut" } else { "get" };
            names += &format!("b{k}, n{k}, ");
            for text in [from, size] {
                values += &format!("usize::try_from({text}).ok()?, ");
            }
            some += &format!("Some(w{k}), ");
            all += &format!("h{of}.{get}(b{k}..).and_then(|w| w.{get}(..n{k})), ");
        }
        let first = self.count;
        self.at.extend(
            new.at
                .into_iter()
                .map(|(op, (k, far))| (op, (first + k, far))),
        );
        self.smooth.extend(new.smooth);
        self.count += new.list.len();
        let count = 2 * new.list.len();
        [
            format!("let [{names}] = (|| Some([{values}]))().unwrap_or([usize::MAX; {count}]);"),
            format!("if let ({some}) = ({all}) {{"),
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
        assert!(text.contains("if let (Some(w0), ) ="), "{text}");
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
        assert!(text.contains("if let (Some(w0), Some(w1), ) ="), "{text}");
        // A sum before the difference can overflow though the place fits.
        let text =
            emitted("  let mut s := 0.0\n  for i in 1..d do\n    s := s + x[i + r - 1]\n  s");
        assert!(!text.contains("Some(w0)"), "{text}");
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
        lines.filter(|l| l.starts_with("if let (Some(w")).collect()
    }

    #[test]
    fn a_window_is_taken_before_the_outermost_loop_it_is_the_same_in() {
        let text = emitted("  let mut s := 0.0\n  for i in 0..d do\n    for j in 0..d do\n      s := s + x[r * d + j]\n  s");
        assert_eq!(taken(&text).len(), 1, "{text}");
        let at = text.find("Some(w0)").unwrap();
        assert!(text[at..].contains("'l0:"), "{text}");
        // One that moves with the outer loop is taken in it.
        let text = emitted("  let mut s := 0.0\n  for i in 0..d do\n    for j in 0..d do\n      s := s + x[i * d + j]\n  s");
        assert_eq!(taken(&text).len(), 1, "{text}");
        assert!(text.find("'l0:") < text.find("Some(w0)"), "{text}");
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
    fn a_loop_with_loops_that_need_no_window_has_none() {
        let text = emitted("  let mut s := 0.0\n  for i in 0..d do\n    s := s + x[r * d + i]\n    for j in 0..2 do\n      s := s + 1.0\n  s");
        assert!(taken(&text).is_empty(), "{text}");
    }
}
