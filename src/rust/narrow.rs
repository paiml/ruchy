//! Finds the vectors of indices that can hold 4 bytes for each.
//!
//! A `Fin n` is less than the length of a vector, and one of less than
//! 2^32 elements has places that fit in 4 bytes. Read from memory, half the bytes
//! are half the time where the vector is larger than the cache. So a
//! `Vec (Fin n)` is a `Vec<u32>` where the whole program shows that all put
//! into it fits, and the number is a `u64` again as soon as it is read.
//!
//! What shows it is where values come from. A vector is short if whatever
//! writes its register gives a short one: `zeros` or `fill` with a constant
//! below 2^32, a list, a short vector copied or with one element
//! replaced. A place is small if each write of its register is `fin` of a
//! short vector, a small place, or an element of a vector of 4-byte indices.
//! A parameter is what all calls of its function give.
//!
//! The vectors that one could be the copy of another have one form. If the
//! program does anything with one but copy it, hand it to a function, read
//! or replace an element or take its length, all of these keep 8 bytes.
//!
//! All registers are taken to be short, small and of 4 bytes, and what the
//! program shows to be otherwise is struck out until nothing is left to
//! strike. No operation has a new fault, and a write in a debug build checks
//! that the number fits.

use super::inner;
use crate::ir::{Const, Module, Op, Reg};
use crate::types::Ty;
use std::collections::{HashMap, HashSet};

/// The most elements of a short vector, and the largest small place.
const SHORT: u64 = u32::MAX as u64;

/// A register, with the position of its function.
pub(super) type Place = (usize, Reg);

#[derive(Default)]
struct Struck {
    /// The vectors that may be long, the places that may be large, and the
    /// other numbers that may be more than `SHORT`.
    large: HashSet<Place>,
    /// The vectors that are not of 4-byte indices.
    wide: HashSet<Place>,
}

/// The value `v` of a small place, in 4 bytes.
pub(super) fn cast(v: &str) -> String {
    format!("{{ debug_assert!(u32::try_from({v}).is_ok()); {v} as u32 }}")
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
            Op::Const(_, Const::Nat(n)) if *n <= SHORT => {}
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

/// The registers of `module` that hold a vector of 4-byte indices.
pub(super) fn find(module: &Module) -> HashSet<Place> {
    let types = |f: usize| (module.fns[f].regs.iter().enumerate()).map(|(r, t)| (r as Reg, t));
    let all: Vec<Place> = (0..module.fns.len())
        .flat_map(|f| {
            types(f)
                .filter(|(_, t)| indices(t))
                .map(move |(r, _)| (f, r))
        })
        .collect();
    if all.is_empty() {
        return HashSet::new();
    }
    let mut search = Search {
        module,
        fns: (module.fns.iter().enumerate())
            .map(|(i, f)| (f.name.as_str(), i))
            .collect(),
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
    (all.into_iter())
        .filter(|p| !search.struck.wide.contains(p))
        .collect()
}
