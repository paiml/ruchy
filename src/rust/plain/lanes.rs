//! Loops that walk slices a fixed number of elements at a time.
//!
//! `while at < stop do (for k in 0..32 do … a[at + k] …); at := at + 32`
//! checks every index, and the checks keep the compiler from using vector
//! instructions. All of them hold or one of them fails, so they are made
//! once, before the loop, and the loop is over `a[…].as_chunks::<32>()`.
//! A loop that does not have this shape is written as it is.

use super::{rust_type, used, written, Expr, Lanes, Reg, Ty, Writer, R};
use crate::ast::BinOp;
use crate::ir::{Const, Func, Op};
use crate::ordered::{Map, Set};
use crate::rust::inner;

/// The most elements of a local array.
const MOST: u64 = 4096;

/// A loop of the shape, taken apart.
pub(super) struct Stride<'a> {
    at: Reg,
    stop: Reg,
    width: u64,
    /// Whether the test is `at + width <= stop`: a last part that is not
    /// whole is left.
    whole: bool,
    /// The lengths of slices that the test reads.
    lengths: &'a [Op],
    /// What a turn does, without the step.
    body: &'a [Op],
    /// The slices read from `at`.
    slices: Set<Reg>,
}

/// The part of the slices that a turn sees.
#[derive(Clone)]
pub(super) struct Window {
    at: Reg,
    width: u64,
    /// The name of the part for the name of the slice.
    parts: Map<String, String>,
}

impl Window {
    /// The one element of each slice that a turn at `at` sees.
    pub fn of_one(at: Reg, parts: BTreeMap<String, String>) -> Window {
        Window {
            at,
            width: 1,
            parts,
        }
    }

    pub fn index(&self, slice: &Expr, i: &Expr) -> Option<Expr> {
        let part = self.parts.get(&slice.text)?;
        if self.width == 1 {
            return Some(Expr::name(part));
        }
        let mut e = Expr::index(&Expr::name(part), i);
        e.panics = false;
        Some(e)
    }
}

/// The numbers written once, as a constant.
pub(super) fn constants(f: &Func, writes: &[u32]) -> Map<Reg, u64> {
    let mut out = Map::new();
    each(f, &mut |op| {
        if let Op::Const(d, Const::Nat(n)) = op {
            if writes[*d as usize] == 1 {
                out.insert(*d, *n);
            }
        }
    });
    out
}

fn each(f: &Func, see: &mut dyn FnMut(&Op)) {
    fn walk(ops: &[Op], see: &mut dyn FnMut(&Op)) {
        for op in ops {
            see(op);
            for ops in inner(op) {
                walk(ops, see);
            }
        }
    }
    for cond in &f.requires {
        walk(&cond.ops, see);
    }
    walk(&f.body, see);
}

/// The registers that hold a vector of a length known here, made in the
/// function and only written an element at a time: arrays in Rust.
pub(super) fn arrays(f: &Func, numbers: &Map<Reg, u64>) -> Map<Reg, u64> {
    let mut found = Arrays {
        f,
        numbers,
        all: Map::new(),
        not: f.params.iter().copied().collect(),
    };
    loop {
        let before = (found.all.len(), found.not.len());
        each(f, &mut |op| found.see(op));
        if before == (found.all.len(), found.not.len()) {
            return found.all;
        }
    }
}

struct Arrays<'a> {
    f: &'a Func,
    numbers: &'a Map<Reg, u64>,
    /// The arrays so far, with their lengths.
    all: Map<Reg, u64>,
    /// What is known to be none.
    not: Set<Reg>,
}

impl Arrays<'_> {
    fn see(&mut self, op: &Op) {
        let Some(d) = crate::verify::parts(op).0 else {
            return;
        };
        let length = match op {
            Op::Prim(_, name, args) if name == "fill" => self.numbers.get(&args[0]).copied(),
            Op::List(_, items) => Some(items.len() as u64),
            Op::SetIndex(_, a, ..) if *a == d => return,
            // Known in a later round, if ever.
            Op::Move(_, from) if !self.all.contains_key(from) && !self.not.contains(from) => return,
            Op::Move(_, from) => self.all.get(from).copied(),
            _ => None,
        };
        let vector = super::slice(&self.f.regs[d as usize]) && !self.not.contains(&d);
        let same = |n: &u64| *n <= MOST && self.all.get(&d).is_none_or(|m| m == n);
        if let Some(n) = length.filter(|n| vector && same(n)) {
            self.all.insert(d, n);
        } else {
            self.all.remove(&d);
            self.not.insert(d);
        }
    }
}

impl<'a> Writer<'a> {
    fn number(&self, reg: Reg) -> Option<u64> {
        self.numbers.get(&reg).copied()
    }

    /// The type of a register in Rust.
    pub(super) fn type_text(&self, reg: Reg) -> String {
        let small = self.names.get(&reg);
        let small = small.and_then(|e| self.prims.style().small.get(&e.text));
        match (self.ty(reg), self.arrays.get(&reg)) {
            (Ty::Vec(..), None) if small.is_some() => format!("&[{}]", small.unwrap_or(&"")),
            (Ty::Vec(item, _), Some(n)) => format!("[{}; {n}]", rust_type(item)),
            (Ty::Vec(item, _), None) => format!("&[{}]", rust_type(item)),
            (ty, _) => rust_type(ty).to_string(),
        }
    }

    /// The loop taken apart, if it has the shape.
    pub(super) fn stride(&self, ops: &'a [Op]) -> Option<Stride<'a>> {
        let test = ops.iter().position(|op| !inner(op).is_empty())?;
        let Op::If(cond, then, other) = &ops[test] else {
            return None;
        };
        if !then.is_empty() || *other != [Op::Break(0)] {
            return None;
        }
        let (at, stop, whole, lengths) = match &ops[..test] {
            [lengths @ .., Op::Bin(c, BinOp::Lt, at, stop)] if c == cond => {
                (*at, *stop, None, lengths)
            }
            [Op::Const(..), Op::Bin(sum, BinOp::Add, at, w), lengths @ .., Op::Bin(c, BinOp::Le, s, stop)]
                if c == cond && s == sum =>
            {
                (*at, *stop, Some(self.number(*w)?), lengths)
            }
            _ => return None,
        };
        let measured: Option<Set<Reg>> = lengths
            .iter()
            .map(|op| match op {
                Op::Len(d, a) if self.writes[*d as usize] == 1 => Some(*a),
                _ => None,
            })
            .collect();
        let measured = measured?;
        let rest = &ops[test + 1..];
        let last = rest
            .iter()
            .rposition(|op| !matches!(op, Op::Tuple(_, parts) if parts.is_empty()))?;
        let (Op::Move(to, sum), Op::Bin(d, BinOp::Add, from, w)) =
            (&rest[last], &rest[last.checked_sub(1)?])
        else {
            return None;
        };
        let width = self.number(*w).filter(|w| (1..=MOST).contains(w))?;
        if *self.ty(at) != Ty::Nat
            || (to, from, sum) != (&at, &at, d)
            || whole.is_some_and(|w| w != width)
        {
            return None;
        }
        let mut stride = Stride {
            at,
            stop,
            width,
            whole: whole.is_some(),
            lengths,
            body: &rest[..last - 1],
            slices: Set::new(),
        };
        let (mut sure, mut apart) = (Set::new(), Set::new());
        let mut seen = Seen {
            w: self,
            places: Map::new(),
            sure: &mut sure,
            apart: &mut apart,
        };
        let fits = seen.list(&mut stride, None, true);
        // Which slice a name stands for may not change on the way.
        let mut changed = Set::new();
        written(stride.body, &mut changed);
        let same = changed.is_disjoint(&stride.slices) && changed.is_disjoint(&measured);
        // A slice may have two names in the program, and has one here.
        let read = self.called(&stride.slices)?;
        let apart: Set<Reg> = apart
            .into_iter()
            .filter(|r| self.names.contains_key(r))
            .collect();
        let same = same && self.called(&apart)?.is_disjoint(&read);
        let mut one = Set::new();
        stride.slices.retain(|a| one.insert(&self.names[a].text));
        (fits && same && !read.is_empty() && self.called(&sure)? == read).then_some(stride)
    }

    /// The names that values have in the Rust, if they all have one yet.
    fn called(&self, regs: &Set<Reg>) -> Option<Set<&str>> {
        let name = |r| self.names.get(r).map(|e| e.text.as_str());
        regs.iter().map(name).collect()
    }

    /// Writes the loop over parts of the slices.
    pub(super) fn strided(&mut self, s: &Stride<'a>) -> R<()> {
        self.list(s.lengths, &super::Tail::None)?;
        let (at, stop) = (self.names[&s.at].text.clone(), self.take(s.stop));
        let (count, width) = (self.fresh(), s.width);
        let left = Expr::method("saturating_sub", "u64", &[&stop, &Expr::name(&at)]).text;
        if s.whole {
            self.line(&format!(
                "assert!({}, \"integer overflow\");",
                Expr::method(
                    "checked_add",
                    "u64",
                    &[&Expr::name(&at), &Expr::name(&width.to_string())]
                )
                .text
                    + ".is_some()"
            ));
        }
        self.line(&match (width, s.whole) {
            (1, _) => format!("let {count} = {left};"),
            (_, true) => format!("let {count} = {left} / {width} * {width};"),
            (_, false) => format!(
                "let {count} = {left}.checked_next_multiple_of({width}).expect(\"integer overflow\");"
            ),
        });
        let (from, long) = (self.fresh(), self.fresh());
        let slices: Vec<String> = s
            .slices
            .iter()
            .map(|r| self.names[r].text.clone())
            .collect();
        let parts: Vec<String> = slices
            .iter()
            .map(|a| format!("&{a}[{from}..][..{long}]"))
            .collect();
        let live = self.live.iter().any(|regs| regs.contains(&s.at));
        // Its first value, and the step of this loop.
        if !live && self.writes[s.at as usize] == 2 {
            self.still.push(at.clone());
        }
        let before = self.window.take();
        let text = self.apart(|w| {
            for (name, value) in [(&from, &at), (&long, &count)] {
                w.line(&format!(
                    "let {name} = usize::try_from({value}).expect(\"index out of bounds\");"
                ));
            }
            match (w.prims.style().lanes == Lanes::Apart && width > 1)
                .then(|| w.taken_out(s, &slices))
                .flatten()
            {
                Some((helper, mut given)) => {
                    given.splice(0..0, parts);
                    let text = w.over(s, &slices, &slices)?;
                    w.helpers += &helper.replace("BODY", &text);
                    let name = w.helper.clone();
                    w.line(&format!("{name}({});", given.join(", ")));
                }
                None => {
                    let held = match w.prims.style().lanes {
                        Lanes::Held => w.held(s),
                        _ => Vec::new(),
                    };
                    let text = w.over(s, &slices, &parts)?;
                    w.out += &text;
                    for name in held {
                        w.line(&format!("{name} = core::hint::black_box({name});"));
                    }
                }
            }
            if live {
                w.line(&format!(
                    "{at} = {at}.checked_add({count}).expect(\"integer overflow\");"
                ));
            }
            Ok(())
        });
        self.window = before;
        self.line(&format!("if {count} > 0 {{\n{}}}", text?));
        Ok(())
    }

    /// The arrays from outside a loop that it writes, if one is longer than
    /// a vector register of AVX2.
    ///
    /// LLVM makes 32 numbers of an array with 32 elements, and vectors of
    /// them again from the end: of the four or eight that the additions
    /// after the loop take together. These short vectors then run in the
    /// loop, too. An array that goes through `black_box` is stored after
    /// the loop, which wants its elements in order, so the loop has the
    /// longest registers there are. The value is the same.
    fn held(&self, s: &Stride) -> Vec<String> {
        let size = |reg: &Reg| match self.ty(*reg) {
            Ty::Vec(item, _) if **item == Ty::F32 => 4,
            _ => 8,
        };
        let mut writes = BTreeSet::new();
        written(s.body, &mut writes);
        let long = writes.iter().filter(|reg| {
            let bytes = self.arrays.get(reg).map(|n| n.min(&s.width) * size(reg));
            bytes.is_some_and(|n| n > 32)
        });
        let names = long.filter_map(|reg| self.names.get(reg));
        names.map(|e| e.text.clone()).collect()
    }

    /// `for (x, y) in a.as_chunks::<32>().0.iter().zip(…) { … }`.
    fn over(&mut self, s: &Stride<'a>, slices: &[String], from: &[String]) -> R<String> {
        let one = s.width == 1;
        let (mut names, mut over) = (String::new(), String::new());
        let mut parts = Map::new();
        for (k, (slice, from)) in slices.iter().zip(from).enumerate() {
            let name = self.fresh();
            let from = match from.strip_prefix('&') {
                Some(part) => part,
                None => from,
            };
            let turns = match one {
                true => format!("{from}.iter()"),
                false => format!("{from}.as_chunks::<{}>().0.iter()", s.width),
            };
            let shown = if one {
                format!("&{name}")
            } else {
                name.clone()
            };
            parts.insert(slice.clone(), name);
            if k == 0 {
                (names, over) = (shown, turns);
            } else {
                names = format!("({names}, {shown})");
                over += &format!(".zip({turns})");
            }
        }
        self.window = Some(Window {
            at: s.at,
            width: s.width,
            parts,
        });
        let text =
            self.apart(|w| w.around(s.body, true, &format!("for {names} in {over} "), |_| Ok(())));
        self.window = None;
        text
    }

    /// The head of a function for the loop and what it is given after the
    /// slices; nothing if the loop gives back more than arrays, or needs a
    /// value that has no name.
    ///
    /// In a function of its own the lanes are written to memory in order,
    /// which is what makes the compiler use whole vector registers.
    fn taken_out(&mut self, s: &Stride<'a>, slices: &[String]) -> Option<(String, Vec<String>)> {
        let (mut reads, mut writes) = (Set::new(), Set::new());
        used(s.body, &mut reads);
        written(s.body, &mut writes);
        reads.remove(&s.at);
        let mut takes: Vec<String> = slices
            .iter()
            .zip(&s.slices)
            .map(|(name, reg)| format!("{name}: {}", self.type_text(*reg)))
            .collect();
        let mut given = Vec::new();
        let mut had: Set<String> = slices.iter().cloned().collect();
        for reg in reads.difference(&s.slices) {
            let Some(e) = self.names.get(reg) else {
                continue;
            };
            if e.literal() || e.text.contains("::") || matches!(&*e.text, "true" | "false" | "()") {
                continue;
            }
            // A sum has no name to give a parameter.
            if !e
                .text
                .chars()
                .all(|c| c.is_alphanumeric() || "_#".contains(c))
            {
                return None;
            }
            let ty = match self.places.contains(reg) {
                true => "usize".to_string(),
                false => self.type_text(*reg),
            };
            let name = e.text.clone();
            // A slice by its other name.
            if !had.insert(name.clone()) {
                continue;
            }
            let (ty, value) = match (self.arrays.contains_key(reg), writes.contains(reg)) {
                (true, true) => (format!("&mut {ty}"), format!("&mut {name}")),
                (true, false) => (format!("&{ty}"), format!("&{name}")),
                (false, true) => return None,
                (false, false) => (ty, name.clone()),
            };
            takes.push(format!("{name}: {ty}"));
            given.push(value);
        }
        self.helper = loop {
            self.helpers_made += 1;
            let name = format!("lanes{}", self.helpers_made);
            if self.taken.insert(name.clone()) {
                break name;
            }
        };
        let style = self.prims.style();
        let head = format!(
            "{}#[inline(never)]\nfn {}({}) {{\nBODY}}\n",
            style.attributes,
            self.helper,
            takes.join(", ")
        );
        Some((head, given))
    }

    /// Whether `reg`, a `usize`, is read only as the place of an element,
    /// or in a sum that is, if `sums` are allowed: `i + 6` must not wrap.
    pub(super) fn only_place(&self, ops: &[Op], reg: Reg, sums: bool) -> bool {
        ops.iter().all(|op| {
            let here = match op {
                Op::Index(_, a, _) => *a != reg,
                Op::SetIndex(_, a, _, v) => *a != reg && *v != reg,
                Op::Bin(d, BinOp::Add, a, b) if (*a == reg) != (*b == reg) => {
                    let other = if *a == reg { *b } else { *a };
                    let small = self.number(other).is_some_and(|n| n <= u64::from(u16::MAX));
                    let part = self.window.as_ref().is_some_and(|w| w.at == other);
                    let ok = sums && (small || part) && self.writes[*d as usize] == 1;
                    ok && self.only_place(ops, *d, sums)
                }
                _ => !crate::verify::parts(op).1.contains(&reg),
            };
            here && inner(op)
                .into_iter()
                .all(|ops| self.only_place(ops, reg, sums))
        })
    }

    /// The sum of a `usize` and a small number, or of the start of a part.
    pub(super) fn place_sum(&mut self, d: Reg, a: Reg, b: Reg) -> bool {
        // In a part, `at + k` is `k`, also where `k` is a number.
        let start = self.window.as_ref().map(|w| w.at);
        let k = if start == Some(a) { b } else { a };
        if (start == Some(a) || start == Some(b)) && !self.places.contains(&k) {
            let k = self.take(k);
            self.names.insert(d, k);
            return true;
        }
        let (var, other) = match (self.places.contains(&a), self.places.contains(&b)) {
            (true, false) => (a, b),
            (false, true) => (b, a),
            _ => return false,
        };
        let var = self.names[&var].text.clone();
        let text = match &self.window {
            Some(w) if w.at == other => var,
            _ => {
                let _ = self.take(other);
                match self.number(other) {
                    Some(0) | None => var,
                    Some(n) => format!("{var} + {n}"),
                }
            }
        };
        self.names.insert(d, Expr::place(&text));
        self.places.insert(d);
        true
    }
}

/// Looks through the body of a stride for what does not fit.
struct Seen<'w, 'a> {
    w: &'w Writer<'a>,
    /// The sums of `at` and the variable of a loop that stays in the part,
    /// and whether that loop goes through all of it.
    places: Map<Reg, bool>,
    /// The slices of which every turn reads the whole part.
    sure: &'w mut Set<Reg>,
    /// What is read in any other way: at a place that `at` does not give, or
    /// for its length. In the loop over parts the name of a slice means its
    /// part, so no slice may be among these.
    apart: &'w mut Set<Reg>,
}

impl Seen<'_, '_> {
    /// `var` is the loop variable that stays within the part, and whether
    /// it goes through all of it.
    fn list(&mut self, s: &mut Stride, var: Option<(Reg, bool)>, always: bool) -> bool {
        self.ops(s.body, s, var, always)
    }

    fn ops(&mut self, ops: &[Op], s: &mut Stride, var: Option<(Reg, bool)>, always: bool) -> bool {
        ops.iter().all(|op| self.op(op, s, var, always))
    }

    /// The element `i` of `a`, which `i` says is in the part.
    fn element(&mut self, a: Reg, i: Reg, s: &mut Stride, always: bool) -> bool {
        s.slices.insert(a);
        if always && (i == s.at || self.places[&i]) {
            self.sure.insert(a);
        }
        !self.w.arrays.contains_key(&a) && a != s.at && (i != s.at || s.width == 1)
    }

    fn op(&mut self, op: &Op, s: &mut Stride, var: Option<(Reg, bool)>, always: bool) -> bool {
        let (dst, reads) = crate::verify::parts(op);
        if dst.is_some_and(|d| d == s.at || d == s.stop) {
            return false;
        }
        match op {
            Op::Ret(_) | Op::Break(_) | Op::Loop(_) | Op::Block(_) => false,
            Op::Bin(d, BinOp::Add, a, b) if (*a == s.at) != (*b == s.at) => {
                let other = if *a == s.at { *b } else { *a };
                let var = var.filter(|(v, _)| s.width > 1 && *v == other);
                self.places.insert(*d, var.is_some_and(|(_, all)| all));
                var.is_some()
            }
            Op::Index(_, a, i) if *i == s.at || self.places.contains_key(i) => {
                self.element(*a, *i, s, always)
            }
            _ if reads
                .iter()
                .any(|r| *r == s.at || self.places.contains_key(r)) =>
            {
                false
            }
            Op::If(_, then, other) => {
                self.ops(then, s, var, false) && self.ops(other, s, var, false)
            }
            Op::For(k, lo, hi, ops) => {
                let (var, always) = match (self.w.number(*lo), self.w.number(*hi)) {
                    (Some(0), Some(n)) if s.width > 1 && n <= s.width => {
                        (Some((*k, n == s.width)), always && n > 0)
                    }
                    _ => (None, false),
                };
                self.ops(ops, s, var, always)
            }
            _ => {
                self.apart.extend(reads);
                true
            }
        }
    }
}
