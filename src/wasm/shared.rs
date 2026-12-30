//! Which vectors, tuples and records can be held in a second place, so that a
//! write to one of them has to make a copy first.
//!
//! A register that is not in `held` is the only owner of what it points to, and
//! is written in place. For one in `held`, a tuple or record is copied by every
//! write. A vector has a mark for it: it is set where the second owner is made,
//! and the write copies if it is set. The copy has no mark.

use crate::ir::{Func, Op, Reg};
use crate::ordered::Set;
use crate::regs::{RegMap, RegSet};
use crate::types::Ty;
use std::collections::{HashMap, HashSet};

/// Which functions can return a value that another place may still hold.
#[derive(Default)]
pub(super) struct Results<'a> {
    /// Can return one of their parameters directly (not a sub-part).
    direct: Set<&'a str>,
    /// Can return a sub-part of a parameter, a `CallReg`, or another indirect result.
    indirect: Set<&'a str>,
}

#[derive(Default)]
pub(super) struct Shared {
    /// Can be held in a second place.
    pub(super) held: RegSet,
    /// Written in place if they may be.
    written: RegSet,
    /// Tuples and records that are written and whose assignments are no deeper
    /// in loops than their writes. Each gets a copy for itself with a shared value.
    own: RegSet,
    /// Their value comes from a place that keeps it, and has no mark for that.
    parts: RegSet,
    params: RegSet,
    /// Captured by a `fun`, which reads the register where it is called.
    captured: RegSet,
    /// Registers that may hold a closure capturing a heap value, or an unknown function.
    impure_fn: RegSet,
    /// Registers live immediately after each straight-line operation (keyed by op address).
    live: HashMap<usize, RegSet>,
    /// Operations whose result may still be held in another place (keyed by op address).
    taken_ops: HashSet<usize>,
}

fn op_id(op: &Op) -> usize {
    op as *const Op as usize
}

fn is_heap(ty: &Ty) -> bool {
    matches!(ty, Ty::Vec(..) | Ty::Tuple(_) | Ty::Named(..))
}

fn is_scalar(ty: &Ty) -> bool {
    match ty {
        Ty::Int | Ty::Nat | Ty::F64 | Ty::F32 | Ty::Bool | Ty::Fin(_) => true,
        Ty::Secret(inner) => is_scalar(inner),
        _ => false,
    }
}

fn is_pure_capture(f: &Func, r: Reg) -> bool {
    f.regs
        .get(r as usize)
        .is_some_and(|ty| is_scalar(ty) || matches!(ty, Ty::Fn(..)))
}

fn has_dup(args: &[Reg], r: Reg) -> bool {
    args.iter().filter(|&&x| x == r).count() > 1
}

fn max_depth(map: &mut RegMap<u32>, r: Reg, depth: u32) {
    let slot = map.entry(r).or_insert(0);
    *slot = (*slot).max(depth);
}

/// The value that a built-in holds on to, or can give back as it is.
fn kept_by<'a>(name: &str, args: &'a [Reg]) -> &'a [Reg] {
    match name {
        // A function, the first value and a vector.
        "fold" => args.get(1..2).unwrap_or_default(),
        "fill" => args.get(1..).unwrap_or_default(),
        _ => &[],
    }
}

/// The registers whose values `op` puts in a second place, but for a move.
fn stored(op: &Op) -> &[Reg] {
    match op {
        Op::Call(_, _, args)
        | Op::CallReg(_, _, args)
        | Op::Closure(_, _, args)
        | Op::Tuple(_, args)
        | Op::Record(_, args)
        | Op::Variant(_, _, args)
        | Op::List(_, args) => args,
        Op::SetField(_, _, _, v) | Op::SetIndex(_, _, _, v) => std::slice::from_ref(v),
        Op::Prim(_, name, args) => kept_by(name, args),
        _ => &[],
    }
}

/// Fixed-point backward liveness for a loop body (`Loop` or `For`).
fn live_loop(
    inner: &[Op],
    after: RegSet,
    mut head: RegSet,
    breaks: &mut Vec<RegSet>,
    ret_live: &RegSet,
    out: &mut HashMap<usize, RegSet>,
) -> RegSet {
    breaks.push(after);
    loop {
        let mut next = live_ops(inner, head.clone(), breaks, ret_live, out);
        next.extend(head.iter().copied());
        if next.len() == head.len() {
            breaks.pop();
            return head;
        }
        head = next;
    }
}

/// Backward liveness over structured IR, recording `live_after` for each straight-line op.
fn live_ops(
    ops: &[Op],
    mut live: RegSet,
    breaks: &mut Vec<RegSet>,
    ret_live: &RegSet,
    out: &mut HashMap<usize, RegSet>,
) -> RegSet {
    for op in ops.iter().rev() {
        match op {
            Op::If(c, then_ops, else_ops) => {
                let mut t = live_ops(then_ops, live.clone(), breaks, ret_live, out);
                t.extend(live_ops(else_ops, live, breaks, ret_live, out));
                t.insert(*c);
                live = t;
            }
            Op::Block(inner) => {
                breaks.push(live.clone());
                live = live_ops(inner, live, breaks, ret_live, out);
                breaks.pop();
            }
            Op::Loop(inner) => {
                live = live_loop(inner, live, RegSet::default(), breaks, ret_live, out);
            }
            Op::For(var, lo, hi, inner) => {
                let mut head = live.clone();
                head.extend([*hi, *var]);
                head = live_loop(inner, live, head, breaks, ret_live, out);
                head.remove(var);
                head.extend([*lo, *hi]);
                live = head;
            }
            Op::Break(n) => {
                live = breaks
                    .len()
                    .checked_sub(*n as usize + 1)
                    .map(|i| breaks[i].clone())
                    .unwrap_or_default();
            }
            Op::Ret(a) => {
                live = ret_live.clone();
                live.insert(*a);
            }
            _ => {
                debug_assert!(crate::rust::inner(op).is_empty());
                out.insert(op_id(op), live.clone());
                let (dst, reads) = crate::verify::parts(op);
                if let Some(d) = dst {
                    live.remove(&d);
                }
                live.extend(reads);
            }
        }
    }
    live
}

/// What `Shared` needs to know of all operations before it looks at one.
#[derive(Default)]
struct Reads {
    captured: RegSet,
    written: RegSet,
    impure_fn: RegSet,
    assign_depth: RegMap<u32>,
    write_depth: RegMap<u32>,
}

impl Reads {
    fn walk(&mut self, ops: &[Op], depth: u32, f: &Func, results: &Results) {
        for op in ops {
            match op {
                Op::Move(d, a) if d != a => max_depth(&mut self.assign_depth, *d, depth),
                Op::SetIndex(d, a, ..) | Op::SetField(d, a, ..) if d == a => {
                    self.written.insert(*a);
                    max_depth(&mut self.write_depth, *a, depth);
                }
                Op::Closure(_, _, used) => self.captured.extend(used),
                Op::Get(d, ..) | Op::Payload(d, ..) | Op::Index(d, ..) | Op::CallReg(d, ..) => {
                    max_depth(&mut self.assign_depth, *d, depth);
                }
                Op::Call(d, name, _)
                    if results.direct.contains(name.as_str())
                        || results.indirect.contains(name.as_str()) =>
                {
                    max_depth(&mut self.assign_depth, *d, depth);
                }
                Op::Prim(d, name, _) if name == "fold" => {
                    max_depth(&mut self.assign_depth, *d, depth);
                }
                _ => {}
            }
            if let Some(d) = crate::verify::parts(op).0 {
                let pure = matches!(op, Op::FnRef(..) | Op::Move(..))
                    || matches!(op, Op::Closure(_, _, caps) if caps.iter().all(|c| is_pure_capture(f, *c)));
                if !pure {
                    self.impure_fn.insert(d);
                }
            }
            let next = depth + u32::from(matches!(op, Op::Loop(_) | Op::For(..)));
            for list in crate::rust::inner(op) {
                self.walk(list, next, f, results);
            }
        }
    }
}

impl Shared {
    /// Whether `r` may be read after `op` (or by a closure).
    fn live_after(&self, op: &Op, r: Reg) -> bool {
        debug_assert!(self.live.contains_key(&op_id(op)));
        self.captured.contains(&r) || self.live.get(&op_id(op)).is_none_or(|s| s.contains(&r))
    }

    /// Whether a move from `a` at `op` leaves the value with two owners.
    fn twice(&self, op: &Op, a: Reg) -> bool {
        self.held.contains(&a) || self.live_after(op, a)
    }

    fn call_taken(
        &mut self,
        op: &Op,
        d: Reg,
        name: &str,
        args: &[Reg],
        results: &Results,
        points: &dyn Fn(Reg) -> bool,
    ) -> Option<(Reg, bool)> {
        for &r in args.iter().filter(|&&r| points(r)) {
            if self.live_after(op, r) || has_dup(args, r) {
                self.held.insert(r);
            }
        }
        if !points(d) {
            return None;
        }
        if results.indirect.contains(name) {
            return Some((d, true));
        }
        if !results.direct.contains(name) {
            return None;
        }
        if args.iter().any(|&r| points(r) && self.parts.contains(&r)) {
            return Some((d, true));
        }
        let shared_arg = args.iter().any(|&r| {
            points(r) && (self.held.contains(&r) || self.live_after(op, r) || has_dup(args, r))
        });
        shared_arg.then_some((d, false))
    }

    fn fold_taken(
        &mut self,
        op: &Op,
        d: Reg,
        args: &[Reg],
        f: &Func,
        points: &dyn Fn(Reg) -> bool,
    ) -> Option<(Reg, bool)> {
        let (fn_reg, init, xs) = (args[0], args[1], args[2]);
        if points(init) && self.live_after(op, init) {
            self.held.insert(init);
        }
        let xs_non_scalar = !matches!(f.regs.get(xs as usize), Some(Ty::Vec(e, _)) if is_scalar(e));
        let aliased_init = points(init)
            && (self.held.contains(&init)
                || self.parts.contains(&init)
                || self.live_after(op, init));
        (points(d) && (xs_non_scalar || self.impure_fn.contains(&fn_reg) || aliased_init))
            .then_some((d, true))
    }

    fn walk_move(&mut self, op: &Op, d: Reg, a: Reg, points: &dyn Fn(Reg) -> bool) {
        if self.impure_fn.contains(&a) {
            self.impure_fn.insert(d);
        }
        if d == a || !points(a) || self.own.contains(&d) {
            return;
        }
        if self.parts.contains(&a) {
            self.parts.insert(d);
        }
        if self.twice(op, a) {
            self.held.extend([a, d]);
        }
    }

    fn walk_op(&mut self, op: &Op, f: &Func, results: &Results, points: &dyn Fn(Reg) -> bool) {
        match op {
            Op::Move(d, a) => self.walk_move(op, *d, *a, points),
            Op::Closure(d, _, caps)
                if caps
                    .iter()
                    .any(|c| self.impure_fn.contains(c) || !is_pure_capture(f, *c)) =>
            {
                self.impure_fn.insert(*d);
            }
            _ => {}
        }
        let taken = match op {
            Op::Get(d, ..) | Op::Payload(d, ..) | Op::Index(d, ..) | Op::CallReg(d, ..)
                if points(*d) =>
            {
                Some((*d, true))
            }
            Op::Call(d, name, args) => self.call_taken(op, *d, name, args, results, points),
            Op::Prim(d, name, args) if name == "fold" && args.len() >= 3 => {
                self.fold_taken(op, *d, args, f, points)
            }
            _ => None,
        };
        if let Some((d, is_part)) = taken {
            self.taken_ops.insert(op_id(op));
            if !self.own.contains(&d) {
                if is_part {
                    self.parts.insert(d);
                }
                self.held.insert(d);
            }
        }
        if !matches!(op, Op::Call(..)) && !matches!(op, Op::Prim(_, n, _) if n == "fold") {
            self.held
                .extend(stored(op).iter().copied().filter(|r| points(*r)));
        }
        for list in crate::rust::inner(op) {
            self.walk(list, f, results, points);
        }
    }

    fn walk(&mut self, ops: &[Op], f: &Func, results: &Results, points: &dyn Fn(Reg) -> bool) {
        for op in ops {
            self.walk_op(op, f, results, points);
        }
    }

    pub(super) fn of(f: &Func, results: &Results) -> Shared {
        let points = |r: Reg| f.regs.get(r as usize).is_some_and(is_heap);
        let vector = |r: Reg| matches!(f.regs.get(r as usize), Some(Ty::Vec(..)));
        let parts = || {
            let requires = f.requires.iter().map(|c| &c.ops);
            requires
                .chain([&f.body])
                .chain(f.ensures.iter().map(|c| &c.ops))
        };
        let mut live = HashMap::new();
        let mut ret_live = RegSet::default();
        if !f.ensures.is_empty() {
            ret_live.extend(f.result);
            for cond in f.ensures.iter().rev() {
                ret_live.insert(cond.holds);
                ret_live = live_ops(
                    &cond.ops,
                    ret_live,
                    &mut Vec::new(),
                    &RegSet::default(),
                    &mut live,
                );
            }
            if let Some(res) = f.result {
                ret_live.remove(&res);
            }
        }
        let mut body_in = live_ops(
            &f.body,
            RegSet::default(),
            &mut Vec::new(),
            &ret_live,
            &mut live,
        );
        for cond in f.requires.iter().rev() {
            body_in.insert(cond.holds);
            body_in = live_ops(&cond.ops, body_in, &mut Vec::new(), &ret_live, &mut live);
        }

        let mut reads = Reads {
            impure_fn: f.params.iter().copied().collect(),
            ..Reads::default()
        };
        parts().for_each(|ops| reads.walk(ops, 0, f, results));
        let given = f
            .params
            .iter()
            .chain(f.result.iter().filter(|_| !f.ensures.is_empty()));
        let params: RegSet = given.copied().filter(|p| points(*p)).collect();
        let own = reads.written.iter().copied().filter(|r| {
            !vector(*r)
                && !params.contains(r)
                && reads.assign_depth.get(r).copied().unwrap_or(0)
                    <= reads.write_depth.get(r).copied().unwrap_or(0)
        });
        let mut shared = Shared {
            own: own.collect(),
            held: params.clone(),
            params,
            written: reads.written,
            parts: HashSet::default(),
            captured: reads.captured,
            impure_fn: reads.impure_fn,
            live,
            taken_ops: HashSet::default(),
        };
        loop {
            let before = (
                shared.held.len(),
                shared.parts.len(),
                shared.impure_fn.len(),
                shared.taken_ops.len(),
            );
            parts().for_each(|ops| shared.walk(ops, f, results, &points));
            if (
                shared.held.len(),
                shared.parts.len(),
                shared.impure_fn.len(),
                shared.taken_ops.len(),
            ) == before
            {
                break;
            }
        }
        shared
    }

    /// Whether one of them can be written in place.
    pub(super) fn written(&self, regs: &[Reg]) -> bool {
        regs.iter().any(|r| self.written.contains(r))
    }

    /// Whether `d` gets a copy for itself with a value that is held elsewhere.
    pub(super) fn owns(&self, d: Reg) -> bool {
        self.own.contains(&d)
    }

    /// Whether `d` gets a copy of the tuple or record in `a`, not the same one.
    pub(super) fn copies(&self, op: &Op, d: Reg, a: Reg) -> bool {
        self.own.contains(&d) && self.twice(op, a)
    }

    /// Whether a move from `a` at `op` marks the vector.
    pub(super) fn marks(&self, op: &Op, a: Reg) -> bool {
        self.live_after(op, a) || self.parts.contains(&a) || self.params.contains(&a)
    }

    /// Whether to mark `a` before the function returns it. A parameter has its
    /// mark from the call.
    pub(super) fn returned(&self, a: Reg) -> bool {
        self.parts.contains(&a)
    }

    /// The registers to mark before `op`.
    pub(super) fn before(&self, op: &Op) -> Vec<Reg> {
        match op {
            Op::Call(_, _, args) => args
                .iter()
                .copied()
                .filter(|&r| self.held.contains(&r) || self.live_after(op, r) || has_dup(args, r))
                .collect(),
            Op::CallReg(_, _, args) => args.to_vec(),
            Op::Prim(_, name, args) if name == "fold" => args
                .get(1)
                .copied()
                .filter(|&r| self.held.contains(&r) || self.live_after(op, r))
                .into_iter()
                .collect(),
            Op::Closure(..) => Vec::new(),
            _ => stored(op)
                .iter()
                .copied()
                .filter(|&r| {
                    self.held.contains(&r)
                        || self.parts.contains(&r)
                        || self.live_after(op, r)
                        || has_dup(stored(op), r)
                })
                .collect(),
        }
    }

    /// The register that `op` gives a value which another place can hold, if it
    /// is then written: to mark, or to copy.
    pub(super) fn after(&self, op: &Op) -> Option<Reg> {
        if !self.taken_ops.contains(&op_id(op)) {
            return None;
        }
        crate::verify::parts(op)
            .0
            .filter(|d| self.written.contains(d))
    }
}

/// The functions that can return a value which another place still holds, such
/// as a parameter or a part of one.
pub(super) fn results<'a>(fns: &[&'a Func]) -> Results<'a> {
    fn returns(ops: &[Op], set: &RegSet) -> bool {
        ops.iter().any(|op| {
            matches!(op, Op::Ret(a) if set.contains(a))
                || (crate::rust::inner(op).into_iter()).any(|list| returns(list, set))
        })
    }
    let mut found = Results::default();
    loop {
        let before = (found.direct.len(), found.indirect.len());
        for f in fns {
            let name = f.name.as_str();
            if found.indirect.contains(name) {
                continue;
            }
            let s = Shared::of(f, &found);
            if returns(&f.body, &s.parts) {
                found.indirect.insert(name);
            } else if !found.direct.contains(name) && returns(&f.body, &s.held) {
                found.direct.insert(name);
            }
        }
        if (found.direct.len(), found.indirect.len()) == before {
            return found;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lower(src: &str) -> crate::ir::Module {
        let prog = crate::parse::parse(src).expect("parse");
        let checked = crate::check::check(&prog).expect("check");
        crate::lower::lower(&checked)
    }

    #[test]
    fn nested_and_vec_closures_in_fold_are_tracked_as_shared() {
        let nested = lower(
            "type P := { x : Int, k : Int }
def f (n : Int) : Int :=
  let p : P := { x := n, k := 1 }
  let g := fun x => p
  let mut w := fold (fun acc x => g x) { x := 0, k := 0 } [1, 2]
  w.x := 50
  p.x * 100 + w.x
def main : Int := f 7\n",
        );
        let fns: Vec<&Func> = nested.fns.iter().collect();
        let res = results(&fns);
        let f = nested.fns.iter().find(|f| f.name == "f").expect("f");
        let s = Shared::of(f, &res);
        assert!(
            f.body
                .iter()
                .any(|op| matches!(op, Op::Prim(_, n, _) if n == "fold")
                    && s.taken_ops.contains(&op_id(op))),
            "fold with nested impure closure must be marked taken"
        );

        let interproc = lower(
            "type P := { x : Int, k : Int }
def run_fold (g : Int -> P) : P :=
  fold (fun acc x => g x) { x := 0, k := 0 } [1, 2]
def main : Int := 0\n",
        );
        let fns: Vec<&Func> = interproc.fns.iter().collect();
        let res = results(&fns);
        assert!(
            res.indirect.contains("run_fold"),
            "run_fold calling parameter closure inside fold must be in results.indirect"
        );

        let vec_fn = lower(
            "type P := { x : Int, k : Int }
def f (n : Int) : Int :=
  let p : P := { x := n, k := 1 }
  let g := fun x => p
  let mut w := fold (fun acc h => h 0) { x := 0, k := 0 } [g]
  w.x := 50
  p.x * 100 + w.x
def main : Int := f 7\n",
        );
        let fns: Vec<&Func> = vec_fn.fns.iter().collect();
        let res = results(&fns);
        let f = vec_fn.fns.iter().find(|f| f.name == "f").expect("f");
        let s = Shared::of(f, &res);
        assert!(
            f.body
                .iter()
                .any(|op| matches!(op, Op::Prim(_, n, _) if n == "fold")
                    && s.taken_ops.contains(&op_id(op))),
            "fold over Vec of closures must be marked taken"
        );
    }

    fn has_taken_fold(ops: &[Op], s: &Shared) -> bool {
        ops.iter().any(|op| {
            (matches!(op, Op::Prim(_, n, _) if n == "fold") && s.taken_ops.contains(&op_id(op)))
                || crate::rust::inner(op)
                    .into_iter()
                    .any(|sub| has_taken_fold(sub, s))
        })
    }

    #[test]
    fn before_protects_dead_part_and_loop_reassigned_closure_converges() {
        let wrap = lower(
            "type Box := { xs : Vec Int 2 }
def wrap_part (b : Box) : Vec (Vec Int 2) 1 :=
  let v := b.xs
  [v]
def main : Int := 0\n",
        );
        let fns: Vec<&Func> = wrap.fns.iter().collect();
        let res = results(&fns);
        let wp = wrap.fns.iter().find(|f| f.name == "wrap_part").expect("wp");
        let s = Shared::of(wp, &res);
        let list_op = wp
            .body
            .iter()
            .find(|op| matches!(op, Op::List(..)))
            .expect("list");
        let Op::List(_, args) = list_op else {
            unreachable!();
        };
        assert!(
            s.parts.contains(&args[0]),
            "extracted field must be in parts"
        );
        assert!(
            s.before(list_op).contains(&args[0]),
            "before(List) must protect dead non-duplicated part"
        );

        let looped = lower(
            "type P := { x : Int, k : Int }
def mk_zero (x : Int) : P := { x := 0, k := 0 }
def f (n : Int) : Int :=
  let p : P := { x := n, k := 1 }
  let mut g : Int -> P := mk_zero
  let mut w : P := { x := 0, k := 0 }
  for i in 0..2 do
    w := fold (fun acc x => g x) { x := 0, k := 0 } [1, 2]
    g := fun x => p
  w.x := 50
  p.x * 100 + w.x
def main : Int := f 7\n",
        );
        let fns: Vec<&Func> = looped.fns.iter().collect();
        let res = results(&fns);
        let f = looped.fns.iter().find(|f| f.name == "f").expect("f");
        let s = Shared::of(f, &res);
        assert!(
            has_taken_fold(&f.body, &s),
            "fold using loop-reassigned closure must converge to taken"
        );
    }
}
