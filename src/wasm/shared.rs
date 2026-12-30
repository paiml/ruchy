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

/// Which functions can return a value that another place may still hold.
#[derive(Default)]
pub(super) struct Results<'a> {
    direct: Set<&'a str>,
    indirect: Set<&'a str>,
}

#[derive(Default)]
pub(super) struct Shared {
    /// Can be held in a second place.
    pub(super) held: RegSet,
    written: RegSet,
    own: RegSet,
    parts: RegSet,
    params: RegSet,
    captured: RegSet,
    impure_fn: RegSet,
    live: Vec<(usize, RegSet)>,
    taken_ops: Vec<usize>,
}

fn op_id(op: &Op) -> usize {
    op as *const Op as usize
}

fn is_heap(ty: &Ty) -> bool {
    matches!(ty, Ty::Vec(..) | Ty::Tuple(_) | Ty::Named(..))
}

fn points(f: &Func, r: Reg) -> bool {
    f.regs.get(r as usize).is_some_and(is_heap)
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
    let mut n = 0usize;
    for &x in args {
        if x == r {
            n += 1;
            if n > 1 {
                return true;
            }
        }
    }
    false
}

fn max_depth(map: &mut RegMap<u32>, r: Reg, depth: u32) {
    let slot = map.entry(r).or_insert(0);
    if depth > *slot {
        *slot = depth;
    }
}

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
        Op::Prim(_, name, args) if name == "fold" => args.get(1..2).unwrap_or_default(),
        Op::Prim(_, name, args) if name == "fill" => args.get(1..).unwrap_or_default(),
        _ => &[],
    }
}

fn collect_live_ops(ops: &[Op], out: &mut Vec<(usize, RegSet)>) {
    for op in ops {
        let nested = crate::rust::inner(op);
        if nested.is_empty() {
            if !matches!(op, Op::Break(_) | Op::Ret(_)) {
                out.push((op_id(op), RegSet::default()));
            }
        } else {
            for list in nested {
                collect_live_ops(list, out);
            }
        }
    }
}

fn set_live(out: &mut [(usize, RegSet)], id: usize, set: RegSet) {
    let idx = out.binary_search_by_key(&id, |&(k, _)| k);
    debug_assert!(idx.is_ok(), "missing op_id in pre-collected live table");
    if let Ok(i) = idx {
        out[i].1 = set;
    }
}

fn live_loop(
    inner: &[Op],
    after: RegSet,
    mut head: RegSet,
    breaks: &mut Vec<RegSet>,
    ret_live: &RegSet,
    out: &mut Vec<(usize, RegSet)>,
) -> RegSet {
    breaks.push(after);
    loop {
        let mut next = live_ops(inner, head.clone(), breaks, ret_live, out);
        next.extend(&head);
        if next.len() == head.len() {
            breaks.pop();
            return head;
        }
        head = next;
    }
}

fn live_ops(
    ops: &[Op],
    mut live: RegSet,
    breaks: &mut Vec<RegSet>,
    ret_live: &RegSet,
    out: &mut Vec<(usize, RegSet)>,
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
                set_live(out, op_id(op), live.clone());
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

fn compute_live(f: &Func) -> Vec<(usize, RegSet)> {
    let mut live = Vec::new();
    for cond in &f.requires {
        collect_live_ops(&cond.ops, &mut live);
    }
    collect_live_ops(&f.body, &mut live);
    for cond in &f.ensures {
        collect_live_ops(&cond.ops, &mut live);
    }
    live.sort_unstable_by_key(|&(k, _)| k);
    let mut ret_live = RegSet::default();
    let mut breaks = Vec::new();
    if !f.ensures.is_empty() {
        ret_live.extend(f.result);
        for cond in f.ensures.iter().rev() {
            ret_live.insert(cond.holds);
            ret_live = live_ops(
                &cond.ops,
                ret_live,
                &mut breaks,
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
        &mut breaks,
        &ret_live,
        &mut live,
    );
    for cond in f.requires.iter().rev() {
        body_in.insert(cond.holds);
        body_in = live_ops(&cond.ops, body_in, &mut breaks, &ret_live, &mut live);
    }
    live
}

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
    fn live_after(&self, op: &Op, r: Reg) -> bool {
        let idx = self.live.binary_search_by_key(&op_id(op), |&(k, _)| k).ok();
        debug_assert!(idx.is_some());
        self.captured.contains(&r) || idx.is_none_or(|i| self.live[i].1.contains(&r))
    }

    fn twice(&self, op: &Op, a: Reg) -> bool {
        self.held.contains(&a) || self.live_after(op, a)
    }

    fn call_taken(
        &mut self,
        op: &Op,
        d: Reg,
        name: &str,
        args: &[Reg],
        f: &Func,
        results: &Results,
    ) -> Option<(Reg, bool)> {
        let mut any_part = false;
        let mut any_shared = false;
        for &r in args {
            if !points(f, r) {
                continue;
            }
            let live_or_dup = self.live_after(op, r) || has_dup(args, r);
            if live_or_dup {
                self.held.insert(r);
            }
            any_part |= self.parts.contains(&r);
            any_shared |= live_or_dup || self.held.contains(&r);
        }
        if !points(f, d) {
            return None;
        }
        if results.indirect.contains(name) {
            return Some((d, true));
        }
        if !results.direct.contains(name) {
            return None;
        }
        if any_part {
            Some((d, true))
        } else {
            any_shared.then_some((d, false))
        }
    }

    fn fold_taken(&mut self, op: &Op, d: Reg, args: &[Reg], f: &Func) -> Option<(Reg, bool)> {
        let (fn_reg, init, xs) = (args[0], args[1], args[2]);
        if points(f, init) && self.live_after(op, init) {
            self.held.insert(init);
        }
        let xs_non_scalar = !matches!(f.regs.get(xs as usize), Some(Ty::Vec(e, _)) if is_scalar(e));
        let aliased_init = points(f, init)
            && (self.held.contains(&init)
                || self.parts.contains(&init)
                || self.live_after(op, init));
        (points(f, d) && (xs_non_scalar || self.impure_fn.contains(&fn_reg) || aliased_init))
            .then_some((d, true))
    }

    fn walk_move(&mut self, op: &Op, d: Reg, a: Reg, f: &Func) {
        if self.impure_fn.contains(&a) {
            self.impure_fn.insert(d);
        }
        if d == a || !points(f, a) || self.own.contains(&d) {
            return;
        }
        if self.parts.contains(&a) {
            self.parts.insert(d);
        }
        if self.twice(op, a) {
            self.held.extend([a, d]);
        }
    }

    fn walk_op(&mut self, op: &Op, f: &Func, results: &Results) {
        match op {
            Op::Move(d, a) => self.walk_move(op, *d, *a, f),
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
                if points(f, *d) =>
            {
                Some((*d, true))
            }
            Op::Call(d, name, args) => self.call_taken(op, *d, name, args, f, results),
            Op::Prim(d, name, args) if name == "fold" && args.len() >= 3 => {
                self.fold_taken(op, *d, args, f)
            }
            _ => None,
        };
        if let Some((d, is_part)) = taken {
            self.taken_ops.push(op_id(op));
            if !self.own.contains(&d) {
                if is_part {
                    self.parts.insert(d);
                }
                self.held.insert(d);
            }
        }
        if !matches!(op, Op::Call(..)) && !matches!(op, Op::Prim(_, n, _) if n == "fold") {
            for &r in stored(op) {
                if points(f, r) {
                    self.held.insert(r);
                }
            }
        }
        for list in crate::rust::inner(op) {
            self.walk(list, f, results);
        }
    }

    fn walk(&mut self, ops: &[Op], f: &Func, results: &Results) {
        for op in ops {
            self.walk_op(op, f, results);
        }
    }

    fn walk_func(&mut self, f: &Func, results: &Results) {
        for cond in &f.requires {
            self.walk(&cond.ops, f, results);
        }
        self.walk(&f.body, f, results);
        for cond in &f.ensures {
            self.walk(&cond.ops, f, results);
        }
    }

    pub(super) fn of(f: &Func, results: &Results) -> Shared {
        let live = compute_live(f);
        let mut reads = Reads {
            impure_fn: f.params.iter().copied().collect(),
            ..Reads::default()
        };
        for cond in &f.requires {
            reads.walk(&cond.ops, 0, f, results);
        }
        reads.walk(&f.body, 0, f, results);
        for cond in &f.ensures {
            reads.walk(&cond.ops, 0, f, results);
        }
        let mut params = RegSet::default();
        for &p in &f.params {
            if points(f, p) {
                params.insert(p);
            }
        }
        if !f.ensures.is_empty() {
            if let Some(res) = f.result.filter(|&r| points(f, r)) {
                params.insert(res);
            }
        }
        let mut own = RegSet::default();
        for &r in &reads.written {
            let is_vec = matches!(f.regs.get(r as usize), Some(Ty::Vec(..)));
            let ad = reads.assign_depth.get(&r).copied().unwrap_or(0);
            let wd = reads.write_depth.get(&r).copied().unwrap_or(0);
            if !is_vec && !params.contains(&r) && ad <= wd {
                own.insert(r);
            }
        }
        let mut shared = Shared {
            own,
            held: params.clone(),
            params,
            written: reads.written,
            parts: RegSet::default(),
            captured: reads.captured,
            impure_fn: reads.impure_fn,
            live,
            taken_ops: Vec::new(),
        };
        loop {
            let before = (
                shared.held.len(),
                shared.parts.len(),
                shared.impure_fn.len(),
                shared.taken_ops.len(),
            );
            shared.walk_func(f, results);
            shared.taken_ops.sort_unstable();
            shared.taken_ops.dedup();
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

    pub(super) fn written(&self, regs: &[Reg]) -> bool {
        regs.iter().any(|r| self.written.contains(r))
    }

    pub(super) fn owns(&self, d: Reg) -> bool {
        self.own.contains(&d)
    }

    pub(super) fn copies(&self, op: &Op, d: Reg, a: Reg) -> bool {
        self.own.contains(&d) && self.twice(op, a)
    }

    pub(super) fn marks(&self, op: &Op, a: Reg) -> bool {
        self.live_after(op, a) || self.parts.contains(&a) || self.params.contains(&a)
    }

    pub(super) fn returned(&self, a: Reg) -> bool {
        self.parts.contains(&a)
    }

    pub(super) fn before(&self, op: &Op) -> Vec<Reg> {
        let (regs, all, parts) = match op {
            Op::Call(_, _, args) => (args.as_slice(), false, false),
            Op::CallReg(_, _, args) => (args.as_slice(), true, false),
            Op::Prim(_, name, args) if name == "fold" => {
                (args.get(1..2).unwrap_or_default(), false, false)
            }
            Op::Closure(..) => (&[][..], false, false),
            _ => (stored(op), false, true),
        };
        let mut out = Vec::new();
        for &r in regs {
            if all
                || self.held.contains(&r)
                || (parts && self.parts.contains(&r))
                || self.live_after(op, r)
                || has_dup(regs, r)
            {
                out.push(r);
            }
        }
        out
    }

    pub(super) fn after(&self, op: &Op) -> Option<Reg> {
        if self.taken_ops.binary_search(&op_id(op)).is_err() {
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
