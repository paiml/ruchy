//! Finds the vectors of indices that can hold fewer than 8 bytes for each.
//!
//! A `Fin n` is less than the length of a vector, and one of at most 2^32
//! elements has places that fit in 4 bytes, one of 2^16 in 2 bytes and one
//! of 256 in one. Read from memory, half the bytes are half the time where
//! the vector is larger than the cache. So a `Vec (Fin n)` is a `Vec<u8>`,
//! `Vec<u16>` or `Vec<u32>`, the first of these that holds all the whole
//! program puts into it, and the number is a `u64` again as soon as it is
//! read.
//!
//! What shows it is where values come from. Each size is looked at on its
//! own. For 4 bytes a vector is short if whatever writes its register gives
//! a short one: `zeros` or `fill` with a constant of at most 2^32, a list, a
//! short vector copied or with one element replaced. A place is small if each write of its register is `fin` of a
//! short vector, a small place, or an element of a vector of such indices.
//! A parameter is what all calls of its function give.
//!
//! The vectors that one could be the copy of another have one form. If the
//! program does anything with one but copy it, hand it to a function, read
//! or replace an element or take its length, all of these keep 8 bytes.
//!
//! All registers are taken to be short, small and of that size, and what the
//! program shows to be otherwise is struck out until nothing is left to
//! strike. No operation has a new fault, and a write in a debug build checks
//! that the number fits.

use super::inner;
use crate::ir::{Const, Module, Op, Reg};
use crate::types::Ty;
use std::collections::{HashMap, HashSet};

/// The types for indices, the longest first, with the most elements a vector
/// has whose places all fit.
const TYPES: [(&str, u64); 3] = [("u32", 1 << 32), ("u16", 1 << 16), ("u8", 1 << 8)];

/// A register, with the position of its function.
pub(super) type Place = (usize, Reg);

#[derive(Default)]
struct Struck {
    /// The vectors that may be long, the places that may be large, and the
    /// other numbers that may be more than the elements of a short vector.
    large: HashSet<Place>,
    /// The vectors that are not of such indices.
    wide: HashSet<Place>,
}

/// The value `v` of a small place, as the type `ty` of the vector's elements.
pub(super) fn cast(v: &str, ty: &str) -> String {
    format!("{{ debug_assert!({ty}::try_from({v}).is_ok()); {v} as {ty} }}")
}

fn indices(t: &Ty) -> bool {
    matches!(t, Ty::Vec(e, _) if matches!(**e, Ty::Fin(_)))
}

fn flat<'a>(ops: &'a [Op], out: &mut Vec<&'a Op>) {
    for op in ops {
        out.push(op);
        for ops in inner(op) {
            flat(ops, out);
        }
    }
}

struct Search<'a> {
    module: &'a Module,
    fns: HashMap<&'a str, usize>,
    /// The most elements of a short vector.
    short: u64,
    struck: Struck,
}

impl<'a> Search<'a> {
    fn strike(&mut self, large: bool, p: Place) {
        if large {
            self.struck.large.insert(p);
        } else {
            self.struck.wide.insert(p);
        }
    }

    /// `to` gets what is in `from`.
    fn gets(&mut self, to: Place, from: Place) {
        if self.struck.large.contains(&from) {
            self.struck.large.insert(to);
        }
        for (a, b) in [(to, from), (from, to)] {
            if self.struck.wide.contains(&a) {
                self.struck.wide.insert(b);
            }
        }
    }

    /// The vector `of` gets the element `v`.
    fn holds(&mut self, of: Place, v: Place) {
        if self.struck.large.contains(&v) {
            self.struck.wide.insert(of);
        }
    }

    /// Strikes all registers `op` names out.
    fn other(&mut self, f: usize, op: &Op) {
        let (dst, read) = crate::verify::parts(op);
        for r in dst.iter().chain(&read) {
            self.struck.wide.insert((f, *r));
        }
        self.struck.large.extend(dst.map(|d| (f, d)));
    }

    fn op(&mut self, f: usize, op: &Op) {
        match op {
            Op::Const(_, Const::Nat(n)) if *n <= self.short => {}
            Op::Move(d, a) => self.gets((f, *d), (f, *a)),
            Op::Len(d, _) => self.strike(true, (f, *d)),
            // An element of a vector of vectors is of any form.
            Op::Index(d, a, _) => {
                if self.struck.wide.contains(&(f, *a)) {
                    self.other(f, &Op::Move(*d, *d));
                }
            }
            Op::SetIndex(d, a, _, v) => {
                self.gets((f, *d), (f, *a));
                self.holds((f, *d), (f, *v));
                self.strike(false, (f, *v));
            }
            Op::Prim(d, name, args) => match (name.as_str(), &args[..]) {
                ("zeros", [n]) => self.length((f, *d), (f, *n)),
                ("fill", [n, v]) => {
                    self.length((f, *d), (f, *n));
                    self.holds((f, *d), (f, *v));
                    self.strike(false, (f, *v));
                }
                ("fin", [a, _]) => {
                    self.length((f, *d), (f, *a));
                    self.strike(false, (f, *a));
                }
                _ => self.other(f, op),
            },
            Op::List(d, items) => {
                for r in items.iter().chain([d]) {
                    self.strike(false, (f, *r));
                }
                if items.len() as u64 > self.short {
                    self.strike(true, (f, *d));
                }
            }
            Op::Call(d, name, args) => {
                self.other(f, &Op::Move(*d, *d));
                match self.fns.get(name.as_str()).copied() {
                    Some(at) => {
                        let params = &self.module.fns[at].params;
                        for (p, a) in params.iter().zip(args) {
                            self.gets((at, *p), (f, *a));
                        }
                    }
                    None => self.other(f, op),
                }
            }
            Op::For(var, ..) => self.strike(true, (f, *var)),
            Op::FnRef(_, name) | Op::Closure(_, name, _) => {
                self.other(f, op);
                if let Some(at) = self.fns.get(name.as_str()).copied() {
                    self.open(at);
                }
            }
            _ => self.other(f, op),
        }
    }

    /// Strikes out what is so whatever the operations do, and gives these
    /// with the number of their function.
    fn start(&mut self) -> Vec<(usize, &'a Op)> {
        let module = self.module;
        let mut ops = Vec::new();
        for (at, f) in module.fns.iter().enumerate() {
            let regs = f.regs.iter().enumerate();
            let others = regs.filter(|(_, t)| !indices(t));
            (self.struck.wide).extend(others.map(|(r, _)| (at, r as Reg)));
            self.struck.wide.extend(f.result.map(|r| (at, r)));
            if f.export || f.tool || f.name == "main" {
                self.open(at);
            }
            let mut own = Vec::new();
            flat(&f.body, &mut own);
            for c in f.requires.iter().chain(&f.ensures) {
                flat(&c.ops, &mut own);
            }
            ops.extend(own.into_iter().map(|op| (at, op)));
        }
        ops
    }

    /// `d` is as large as `n` says.
    fn length(&mut self, d: Place, n: Place) {
        if self.struck.large.contains(&n) {
            self.struck.large.insert(d);
        }
    }

    /// The function `at` can be called with anything.
    fn open(&mut self, at: usize) {
        for p in &self.module.fns[at].params {
            self.struck.large.insert((at, *p));
            self.struck.wide.insert((at, *p));
        }
    }
}

/// The registers of `module` that hold a vector of indices in fewer than 8
/// bytes, with the type of its elements.
pub(super) fn find(module: &Module) -> HashMap<Place, &'static str> {
    let types = |f: usize| (module.fns[f].regs.iter().enumerate()).map(|(r, t)| (r as Reg, t));
    let all: Vec<Place> = (0..module.fns.len())
        .flat_map(|f| {
            types(f)
                .filter(|(_, t)| indices(t))
                .map(move |(r, _)| (f, r))
        })
        .collect();
    if all.is_empty() {
        return HashMap::new();
    }
    let sizes = TYPES.iter();
    // A size that fits is put over a longer one.
    let fits = sizes.map(|(ty, short)| (ty, of_size(module, &all, *short)));
    fits.flat_map(|(ty, found)| found.into_iter().map(|p| (p, *ty)))
        .collect()
}

/// Those of `all`, the vectors of indices, whose elements are all places in
/// a vector of at most `short` elements.
fn of_size(module: &Module, all: &[Place], short: u64) -> Vec<Place> {
    let mut search = Search {
        module,
        fns: (module.fns.iter().enumerate())
            .map(|(i, f)| (f.name.as_str(), i))
            .collect(),
        short,
        struck: Struck::default(),
    };
    let ops = search.start();
    loop {
        let before = (search.struck.large.len(), search.struck.wide.len());
        for (f, op) in &ops {
            search.op(*f, op);
        }
        if before == (search.struck.large.len(), search.struck.wide.len()) {
            break;
        }
    }
    let kept = all.iter().filter(|p| !search.struck.wide.contains(p));
    kept.copied().collect()
}
