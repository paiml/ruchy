//! Sound compile-time constant-folding environment for Direct WASM emission.

use std::collections::BTreeMap;

use crate::ast::{BinOp, UnOp};
use crate::ir::{Const, Op, Reg};
use crate::types::Ty;

pub(super) type VecElemMap = BTreeMap<i64, Option<ScalarConst>>;

#[derive(Clone, Copy)]
pub(super) enum ScalarConst {
    Bool(bool),
    Int(i64),
    F64(f64),
    F32(f32),
}

#[derive(Clone, Default)]
pub(super) struct ConstEnv {
    pub(super) bools: BTreeMap<Reg, bool>,
    pub(super) ints: BTreeMap<Reg, i64>,
    pub(super) f64s: BTreeMap<Reg, f64>,
    pub(super) f32s: BTreeMap<Reg, f32>,
    pub(super) vec_lens: BTreeMap<Reg, i64>,
    pub(super) variants: BTreeMap<Reg, u32>,
    pub(super) fields: BTreeMap<Reg, BTreeMap<u32, ScalarConst>>,
    pub(super) vec_fill: BTreeMap<Reg, ScalarConst>,
    pub(super) vec_elems: BTreeMap<Reg, VecElemMap>,
}

#[derive(Default)]
pub(super) struct PendingConst {
    b: Option<(Reg, Option<bool>)>,
    i: Option<(Reg, Option<i64>)>,
    f64: Option<(Reg, Option<f64>)>,
    f32: Option<(Reg, Option<f32>)>,
    vlen: Option<(Reg, Option<i64>)>,
    vtag: Option<(Reg, Option<u32>)>,
    fvals: Option<(Reg, Option<BTreeMap<u32, ScalarConst>>)>,
    vfill: Option<(Reg, Option<ScalarConst>)>,
    velems: Option<(Reg, Option<VecElemMap>)>,
}

fn cmp_eq(bop: BinOp, eq: bool) -> Option<bool> {
    match bop {
        BinOp::Eq => Some(eq),
        BinOp::Ne => Some(!eq),
        _ => None,
    }
}

fn cmp_ord<T: PartialOrd>(bop: BinOp, x: T, y: T) -> Option<bool> {
    match bop {
        BinOp::Eq => Some(x == y),
        BinOp::Ne => Some(x != y),
        BinOp::Lt => Some(x < y),
        BinOp::Le => Some(x <= y),
        BinOp::Gt => Some(x > y),
        BinOp::Ge => Some(x >= y),
        _ => None,
    }
}

fn apply_map<T>(map: &mut BTreeMap<Reg, T>, pending: Option<(Reg, Option<T>)>) {
    if let Some((d, val)) = pending {
        if let Some(v) = val {
            map.insert(d, v);
        } else {
            map.remove(&d);
        }
    }
}

impl ConstEnv {
    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }

    pub(super) fn scalar_of(&self, r: Reg, ty: &Ty) -> Option<ScalarConst> {
        match ty {
            Ty::Bool => self.bools.get(&r).copied().map(ScalarConst::Bool),
            Ty::Int | Ty::Nat | Ty::Fin(_) => self.ints.get(&r).copied().map(ScalarConst::Int),
            Ty::F64 => self.f64s.get(&r).copied().map(ScalarConst::F64),
            Ty::F32 => self.f32s.get(&r).copied().map(ScalarConst::F32),
            _ => None,
        }
    }

    pub(super) fn get_field(&self, r: Reg, idx: u32) -> Option<ScalarConst> {
        self.fields.get(&r).and_then(|fs| fs.get(&idx).copied())
    }

    pub(super) fn get_payload(&self, r: Reg, v_idx: u32, f_idx: u32) -> Option<ScalarConst> {
        (self.variants.get(&r) == Some(&v_idx)).then(|| self.get_field(r, f_idx))?
    }

    pub(super) fn get_vec_elem(&self, v: Reg, idx_reg: Reg) -> Option<ScalarConst> {
        let (&len, &idx) = (self.vec_lens.get(&v)?, self.ints.get(&idx_reg)?);
        if idx < 0 || idx >= len {
            return None;
        }
        if let Some(&entry) = self.vec_elems.get(&v).and_then(|m| m.get(&idx)) {
            return entry;
        }
        self.vec_fill.get(&v).copied()
    }

    fn vec_elem_at(&self, v: Reg, k: i64) -> Option<ScalarConst> {
        match self.vec_elems.get(&v).and_then(|m| m.get(&k).copied()) {
            Some(entry) => entry,
            None => self.vec_fill.get(&v).copied(),
        }
    }

    pub(super) fn fold_vec_sum(&self, v: Reg) -> Option<f64> {
        let len = *self.vec_lens.get(&v)?;
        if !(0..=1024).contains(&len) {
            return None;
        }
        let mut acc = 0.0f64;
        for k in 0..len {
            let ScalarConst::F64(x) = self.vec_elem_at(v, k)? else {
                return None;
            };
            if !x.is_finite() {
                return None;
            }
            acc += x;
        }
        acc.is_finite().then_some(acc)
    }

    pub(super) fn fold_vec_sum_f32(&self, v: Reg) -> Option<f32> {
        let len = *self.vec_lens.get(&v)?;
        if !(0..=1024).contains(&len) {
            return None;
        }
        let mut acc = 0.0f32;
        for k in 0..len {
            let ScalarConst::F32(x) = self.vec_elem_at(v, k)? else {
                return None;
            };
            acc += x;
            if !acc.is_finite() {
                return None;
            }
        }
        Some(acc)
    }

    pub(super) fn fold_vec_eq(&self, a: Reg, b: Reg) -> Option<bool> {
        let (&la, &lb) = (self.vec_lens.get(&a)?, self.vec_lens.get(&b)?);
        if la != lb {
            return Some(false);
        }
        if !(0..=256).contains(&la) {
            return None;
        }
        for k in 0..la {
            if !Self::scalar_eq(self.vec_elem_at(a, k)?, self.vec_elem_at(b, k)?)? {
                return Some(false);
            }
        }
        Some(true)
    }

    pub(super) fn fold_int_bin(&self, ta: &Ty, bop: BinOp, a: Reg, b: Reg) -> Option<i64> {
        if !matches!(ta, Ty::Int | Ty::Nat | Ty::Fin(_)) {
            return None;
        }
        if a == b && bop == BinOp::Sub {
            return Some(0);
        }
        if bop == BinOp::Mul && (self.ints.get(&a) == Some(&0) || self.ints.get(&b) == Some(&0)) {
            return Some(0);
        }
        let (&x, &y) = (self.ints.get(&a)?, self.ints.get(&b)?);
        if matches!(ta, Ty::Int) {
            match bop {
                BinOp::Add => x.checked_add(y),
                BinOp::Sub => x.checked_sub(y),
                BinOp::Mul => x.checked_mul(y),
                BinOp::Div => x.checked_div(y),
                BinOp::Rem => x.checked_rem(y),
                _ => None,
            }
        } else {
            let (ux, uy) = (x as u64, y as u64);
            match bop {
                BinOp::Add => ux.checked_add(uy),
                BinOp::Sub => ux.checked_sub(uy),
                BinOp::Mul => ux.checked_mul(uy),
                BinOp::Div => ux.checked_div(uy),
                BinOp::Rem => ux.checked_rem(uy),
                _ => None,
            }
            .map(|v| v as i64)
        }
    }

    /// `wrapping_add`, `wrapping_sub` or `wrapping_mul` of two numbers that are
    /// known. The low 64 bits do not depend on whether the numbers have a sign.
    fn fold_wrapping(&self, name: &str, a: Reg, b: Reg) -> Option<i64> {
        let (&x, &y) = (self.ints.get(&a)?, self.ints.get(&b)?);
        match name {
            "wrapping_add" => Some(x.wrapping_add(y)),
            "wrapping_sub" => Some(x.wrapping_sub(y)),
            "wrapping_mul" => Some(x.wrapping_mul(y)),
            _ => None,
        }
    }

    pub(super) fn scalar_same_bits(ea: ScalarConst, eb: ScalarConst) -> bool {
        match (ea, eb) {
            (ScalarConst::Bool(x), ScalarConst::Bool(y)) => x == y,
            (ScalarConst::Int(x), ScalarConst::Int(y)) => x == y,
            (ScalarConst::F64(x), ScalarConst::F64(y)) => x.to_bits() == y.to_bits(),
            (ScalarConst::F32(x), ScalarConst::F32(y)) => x.to_bits() == y.to_bits(),
            _ => false,
        }
    }

    fn scalar_eq(ea: ScalarConst, eb: ScalarConst) -> Option<bool> {
        match (ea, eb) {
            (ScalarConst::Bool(x), ScalarConst::Bool(y)) => Some(x == y),
            (ScalarConst::Int(x), ScalarConst::Int(y)) => Some(x == y),
            (ScalarConst::F64(x), ScalarConst::F64(y)) => Some(x == y),
            (ScalarConst::F32(x), ScalarConst::F32(y)) => Some(x == y),
            _ => None,
        }
    }

    pub(super) fn fold_tuple_eq(&self, arity: u32, a: Reg, b: Reg) -> Option<bool> {
        let (ma, mb) = (self.fields.get(&a)?, self.fields.get(&b)?);
        let mut all_known = true;
        for k in 0..arity {
            match (ma.get(&k).copied(), mb.get(&k).copied()) {
                (Some(ea), Some(eb)) => {
                    if !Self::scalar_eq(ea, eb)? {
                        return Some(false);
                    }
                }
                _ => all_known = false,
            }
        }
        all_known.then_some(true)
    }

    pub(super) fn fold_fields_mismatch(&self, a: Reg, b: Reg) -> bool {
        let (Some(ma), Some(mb)) = (self.fields.get(&a), self.fields.get(&b)) else {
            return false;
        };
        ma.iter().any(|(k, &ea)| {
            mb.get(k)
                .is_some_and(|&eb| Self::scalar_eq(ea, eb) == Some(false))
        })
    }

    pub(super) fn fold_cmp_bin(&self, ta: &Ty, bop: BinOp, a: Reg, b: Reg) -> Option<bool> {
        match ta {
            Ty::Vec(..) => return cmp_eq(bop, self.fold_vec_eq(a, b)?),
            Ty::Tuple(ts) => return cmp_eq(bop, self.fold_tuple_eq(ts.len() as u32, a, b)?),
            Ty::Named(..) => {
                let mismatch = match (self.variants.get(&a), self.variants.get(&b)) {
                    (Some(&va), Some(&vb)) if va != vb => true,
                    _ => self.fold_fields_mismatch(a, b),
                };
                if mismatch {
                    return cmp_eq(bop, false);
                }
                return None;
            }
            Ty::Bool => {
                return if a == b {
                    cmp_eq(bop, true)
                } else {
                    cmp_eq(bop, self.bools.get(&a)? == self.bools.get(&b)?)
                };
            }
            Ty::F64 => return cmp_ord(bop, *self.f64s.get(&a)?, *self.f64s.get(&b)?),
            Ty::F32 => return cmp_ord(bop, *self.f32s.get(&a)?, *self.f32s.get(&b)?),
            Ty::Int | Ty::Nat | Ty::Fin(_) => {}
            _ => return None,
        }
        if a == b {
            return match bop {
                BinOp::Eq | BinOp::Le | BinOp::Ge => Some(true),
                BinOp::Ne | BinOp::Lt | BinOp::Gt => Some(false),
                _ => None,
            };
        }
        let is_int = matches!(ta, Ty::Int);
        let (lo, hi) = if is_int {
            (i64::MIN, Some(i64::MAX))
        } else {
            (0, None)
        };
        if self.ints.get(&b) == Some(&lo) || (hi.is_some() && self.ints.get(&a) == hi.as_ref()) {
            match bop {
                BinOp::Ge => return Some(true),
                BinOp::Lt => return Some(false),
                _ => {}
            }
        }
        if self.ints.get(&a) == Some(&lo) || (hi.is_some() && self.ints.get(&b) == hi.as_ref()) {
            match bop {
                BinOp::Le => return Some(true),
                BinOp::Gt => return Some(false),
                _ => {}
            }
        }
        let (&x, &y) = (self.ints.get(&a)?, self.ints.get(&b)?);
        if is_int {
            cmp_ord(bop, x, y)
        } else {
            cmp_ord(bop, x as u64, y as u64)
        }
    }

    pub(super) fn fold_f64_bin(&self, bop: BinOp, a: Reg, b: Reg) -> Option<f64> {
        let (&x, &y) = (self.f64s.get(&a)?, self.f64s.get(&b)?);
        let r = match bop {
            BinOp::Add => x + y,
            BinOp::Sub => x - y,
            BinOp::Mul => x * y,
            BinOp::Div => x / y,
            BinOp::Rem if y != 0.0 => x - (x / y).trunc() * y,
            _ => return None,
        };
        r.is_finite().then_some(r)
    }

    pub(super) fn fold_f32_bin(&self, bop: BinOp, a: Reg, b: Reg) -> Option<f32> {
        let (&x, &y) = (self.f32s.get(&a)?, self.f32s.get(&b)?);
        let r = match bop {
            BinOp::Add => x + y,
            BinOp::Sub => x - y,
            BinOp::Mul => x * y,
            BinOp::Div => x / y,
            BinOp::Rem if y != 0.0 => x - (x / y).trunc() * y,
            _ => return None,
        };
        r.is_finite().then_some(r)
    }

    fn op_scalar(&self, op: &Op) -> Option<ScalarConst> {
        match op {
            Op::Get(_, a, idx) => self.get_field(*a, *idx),
            Op::Payload(_, a, v_idx, f_idx) => self.get_payload(*a, *v_idx, *f_idx),
            Op::Index(_, a, i) => self.get_vec_elem(*a, *i),
            _ => None,
        }
    }

    pub(super) fn pre_op(&mut self, op: &Op, regs: &[Ty]) -> PendingConst {
        if matches!(op, Op::Loop(_) | Op::For(..)) {
            self.clear();
            return PendingConst::default();
        }
        let dst = crate::verify::parts(op).0;
        let sc = self.op_scalar(op);
        let b = match op {
            Op::Const(d, Const::Bool(v)) => Some((*d, Some(*v))),
            Op::Move(d, a) => Some((*d, self.bools.get(a).copied())),
            Op::Un(d, UnOp::Not, a) => Some((*d, self.bools.get(a).map(|v| !v))),
            Op::Bin(d, BinOp::And, a, b) => Some((
                *d,
                self.bools
                    .get(a)
                    .zip(self.bools.get(b))
                    .map(|(x, y)| *x && *y),
            )),
            Op::Bin(d, BinOp::Or, a, b) => Some((
                *d,
                self.bools
                    .get(a)
                    .zip(self.bools.get(b))
                    .map(|(x, y)| *x || *y),
            )),
            Op::Bin(d, bop, a, b) => {
                Some((*d, self.fold_cmp_bin(&regs[*a as usize], *bop, *a, *b)))
            }
            Op::IsVariant(d, a, v_idx) => {
                Some((*d, self.variants.get(a).map(|&actual| actual == *v_idx)))
            }
            Op::Get(d, ..) | Op::Payload(d, ..) | Op::Index(d, ..) => Some((
                *d,
                match sc {
                    Some(ScalarConst::Bool(v)) => Some(v),
                    _ => None,
                },
            )),
            _ => dst.map(|d| (d, None)),
        };
        let i = match op {
            Op::Const(d, Const::Int(n)) => Some((*d, Some(*n))),
            Op::Const(d, Const::Nat(n)) => Some((*d, Some(*n as i64))),
            Op::Move(d, a) => Some((*d, self.ints.get(a).copied())),
            Op::Un(d, UnOp::Neg, a) if matches!(regs[*a as usize], Ty::Int) => {
                Some((*d, self.ints.get(a).and_then(|v| v.checked_neg())))
            }
            Op::Bin(d, bop, a, b) => {
                Some((*d, self.fold_int_bin(&regs[*a as usize], *bop, *a, *b)))
            }
            Op::Prim(d, name, args) if name == "nat" && args.len() == 1 => {
                Some((*d, self.ints.get(&args[0]).copied()))
            }
            Op::Prim(d, name, args) if name == "fin" && args.len() == 2 => Some((
                *d,
                self.vec_lens
                    .get(&args[0])
                    .zip(self.ints.get(&args[1]))
                    .and_then(|(&len, &idx)| (idx >= 0 && idx < len).then_some(idx)),
            )),
            Op::Prim(d, name, args) if args.len() == 2 => {
                Some((*d, self.fold_wrapping(name, args[0], args[1])))
            }
            Op::Len(d, a) => Some((*d, self.vec_lens.get(a).copied())),
            Op::Get(d, ..) | Op::Payload(d, ..) | Op::Index(d, ..) => Some((
                *d,
                match sc {
                    Some(ScalarConst::Int(v)) => Some(v),
                    _ => None,
                },
            )),
            _ => dst.map(|d| (d, None)),
        };
        let f64 = match op {
            Op::Const(d, Const::F64(x)) if x.is_finite() => Some((*d, Some(*x))),
            Op::Move(d, a) => Some((*d, self.f64s.get(a).copied())),
            Op::Un(d, UnOp::Neg, a) if matches!(regs[*a as usize], Ty::F64) => {
                Some((*d, self.f64s.get(a).map(|x| -*x)))
            }
            Op::Bin(d, bop, a, b) if matches!(regs[*a as usize], Ty::F64) => {
                Some((*d, self.fold_f64_bin(*bop, *a, *b)))
            }
            Op::Prim(d, name, args) if name == "int_to_f64" && args.len() == 1 => {
                Some((*d, self.ints.get(&args[0]).map(|&x| x as f64)))
            }
            Op::Prim(d, name, args) if name == "sum" && args.len() == 1 => {
                Some((*d, self.fold_vec_sum(args[0])))
            }
            Op::Prim(d, name, args) if name == "f32_to_f64" && args.len() == 1 => {
                Some((*d, self.f32s.get(&args[0]).map(|&x| f64::from(x))))
            }
            Op::Get(d, ..) | Op::Payload(d, ..) | Op::Index(d, ..) => Some((
                *d,
                match sc {
                    Some(ScalarConst::F64(v)) => Some(v),
                    _ => None,
                },
            )),
            _ => dst.map(|d| (d, None)),
        };
        let f32 = match op {
            Op::Const(d, Const::F32(x)) if x.is_finite() => Some((*d, Some(*x))),
            Op::Move(d, a) => Some((*d, self.f32s.get(a).copied())),
            Op::Un(d, UnOp::Neg, a) if matches!(regs[*a as usize], Ty::F32) => {
                Some((*d, self.f32s.get(a).map(|x| -*x)))
            }
            Op::Bin(d, bop, a, b) if matches!(regs[*a as usize], Ty::F32) => {
                Some((*d, self.fold_f32_bin(*bop, *a, *b)))
            }
            Op::Prim(d, name, args) if name == "f64_to_f32" && args.len() == 1 => Some((
                *d,
                self.f64s
                    .get(&args[0])
                    .map(|&x| x as f32)
                    .filter(|x| x.is_finite()),
            )),
            Op::Prim(d, name, args) if name == "sum" && args.len() == 1 => {
                Some((*d, self.fold_vec_sum_f32(args[0])))
            }
            _ => dst.map(|d| (d, None)),
        };
        let vlen = match op {
            Op::List(d, args) => Some((*d, Some(args.len() as i64))),
            Op::Move(d, a) | Op::SetIndex(d, a, ..) => Some((*d, self.vec_lens.get(a).copied())),
            Op::Prim(d, name, args)
                if (name == "zeros" && args.len() == 1) || (name == "fill" && args.len() == 2) =>
            {
                Some((*d, self.ints.get(&args[0]).copied().filter(|&n| n >= 0)))
            }
            _ => dst.map(|d| (d, None)),
        };
        let vtag = match op {
            Op::Variant(d, v_idx, _) => Some((*d, Some(*v_idx))),
            Op::Move(d, a) => Some((*d, self.variants.get(a).copied())),
            _ => dst.map(|d| (d, None)),
        };
        let fvals = match op {
            Op::Tuple(d, args) | Op::Record(d, args) | Op::Variant(d, _, args) => {
                let m: BTreeMap<u32, ScalarConst> = args
                    .iter()
                    .enumerate()
                    .filter_map(|(idx, &arg)| {
                        self.scalar_of(arg, &regs[arg as usize])
                            .map(|sc| (idx as u32, sc))
                    })
                    .collect();
                Some((*d, (!m.is_empty()).then_some(m)))
            }
            Op::SetField(d, a, idx, val) => {
                let mut m = self.fields.get(a).cloned().unwrap_or_default();
                if let Some(sc) = self.scalar_of(*val, &regs[*val as usize]) {
                    m.insert(*idx, sc);
                } else {
                    m.remove(idx);
                }
                Some((*d, (!m.is_empty()).then_some(m)))
            }
            Op::Move(d, a) => Some((*d, self.fields.get(a).cloned())),
            _ => dst.map(|d| (d, None)),
        };
        let vfill = match op {
            Op::Prim(d, name, args) if name == "zeros" && args.len() == 1 => {
                let z = match &regs[*d as usize] {
                    Ty::Vec(elem, _) => match elem.as_ref() {
                        Ty::F64 => Some(ScalarConst::F64(0.0)),
                        Ty::F32 => Some(ScalarConst::F32(0.0)),
                        Ty::Int | Ty::Nat | Ty::Fin(_) => Some(ScalarConst::Int(0)),
                        Ty::Bool => Some(ScalarConst::Bool(false)),
                        _ => None,
                    },
                    _ => None,
                };
                Some((*d, z))
            }
            Op::Prim(d, name, args) if name == "fill" && args.len() == 2 => {
                Some((*d, self.scalar_of(args[1], &regs[args[1] as usize])))
            }
            Op::Move(d, a) => Some((*d, self.vec_fill.get(a).copied())),
            Op::SetIndex(d, a, idx, _) => {
                let keep = self
                    .vec_lens
                    .get(a)
                    .zip(self.ints.get(idx))
                    .is_some_and(|(&len, &k)| k >= 0 && k < len);
                Some((*d, keep.then(|| self.vec_fill.get(a).copied()).flatten()))
            }
            _ => dst.map(|d| (d, None)),
        };
        let velems = match op {
            Op::List(d, args) => {
                let m: VecElemMap = args
                    .iter()
                    .enumerate()
                    .filter_map(|(k, &arg)| {
                        self.scalar_of(arg, &regs[arg as usize])
                            .map(|sc| (k as i64, Some(sc)))
                    })
                    .collect();
                Some((*d, (!m.is_empty()).then_some(m)))
            }
            Op::Move(d, a) => Some((*d, self.vec_elems.get(a).cloned())),
            Op::SetIndex(d, a, idx, val) => {
                let res = self
                    .vec_lens
                    .get(a)
                    .zip(self.ints.get(idx))
                    .and_then(|(&len, &k)| {
                        (k >= 0 && k < len).then(|| {
                            let mut m = self.vec_elems.get(a).cloned().unwrap_or_default();
                            m.insert(k, self.scalar_of(*val, &regs[*val as usize]));
                            m
                        })
                    });
                Some((*d, res))
            }
            _ => dst.map(|d| (d, None)),
        };
        PendingConst {
            b,
            i,
            f64,
            f32,
            vlen,
            vtag,
            fvals,
            vfill,
            velems,
        }
    }

    pub(super) fn post_op(&mut self, op: &Op, p: PendingConst) {
        if matches!(op, Op::Block(_) | Op::Loop(_) | Op::For(..)) {
            self.clear();
            return;
        }
        apply_map(&mut self.bools, p.b);
        apply_map(&mut self.ints, p.i);
        apply_map(&mut self.f64s, p.f64);
        apply_map(&mut self.f32s, p.f32);
        apply_map(&mut self.vec_lens, p.vlen);
        apply_map(&mut self.variants, p.vtag);
        apply_map(&mut self.fields, p.fvals);
        apply_map(&mut self.vec_fill, p.vfill);
        apply_map(&mut self.vec_elems, p.velems);
    }
}
