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

impl ConstEnv {
    pub(super) fn clear(&mut self) {
        self.bools.clear();
        self.ints.clear();
        self.f64s.clear();
        self.f32s.clear();
        self.vec_lens.clear();
        self.variants.clear();
        self.fields.clear();
        self.vec_fill.clear();
        self.vec_elems.clear();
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
        if self.variants.get(&r) == Some(&v_idx) {
            self.get_field(r, f_idx)
        } else {
            None
        }
    }

    pub(super) fn get_vec_elem(&self, v: Reg, idx_reg: Reg) -> Option<ScalarConst> {
        let len = *self.vec_lens.get(&v)?;
        let idx = *self.ints.get(&idx_reg)?;
        if idx < 0 || idx >= len {
            return None;
        }
        if let Some(m) = self.vec_elems.get(&v) {
            if let Some(&entry) = m.get(&idx) {
                return entry;
            }
        }
        self.vec_fill.get(&v).copied()
    }

    pub(super) fn fold_vec_sum(&self, v: Reg) -> Option<f64> {
        let len = *self.vec_lens.get(&v)?;
        if !(0..=1024).contains(&len) {
            return None;
        }
        let m = self.vec_elems.get(&v);
        let fill = self.vec_fill.get(&v).copied();
        let mut acc = 0.0f64;
        for k in 0..len {
            let elem = match m.and_then(|map| map.get(&k).copied()) {
                Some(entry) => entry,
                None => fill,
            };
            let Some(ScalarConst::F64(x)) = elem else {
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
        let mut acc: f32 = 0.0;
        for k in 0..len {
            let elem = match self
                .vec_elems
                .get(&v)
                .and_then(|m| m.get(&k))
                .copied()
                .unwrap_or_else(|| self.vec_fill.get(&v).copied())?
            {
                ScalarConst::F32(x) => x,
                _ => return None,
            };
            acc += elem;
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
        let ma = self.vec_elems.get(&a);
        let mb = self.vec_elems.get(&b);
        let fa = self.vec_fill.get(&a).copied();
        let fb = self.vec_fill.get(&b).copied();
        for k in 0..la {
            let ea = match ma.and_then(|m| m.get(&k).copied()) {
                Some(entry) => entry,
                None => fa,
            }?;
            let eb = match mb.and_then(|m| m.get(&k).copied()) {
                Some(entry) => entry,
                None => fb,
            }?;
            let eq = match (ea, eb) {
                (ScalarConst::Bool(x), ScalarConst::Bool(y)) => x == y,
                (ScalarConst::Int(x), ScalarConst::Int(y)) => x == y,
                (ScalarConst::F64(x), ScalarConst::F64(y)) => x == y,
                (ScalarConst::F32(x), ScalarConst::F32(y)) => x == y,
                _ => return None,
            };
            if !eq {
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
        let (x, y) = (self.ints.get(&a).copied()?, self.ints.get(&b).copied()?);
        let is_int = matches!(ta, Ty::Int);
        match bop {
            BinOp::Add => {
                if is_int {
                    x.checked_add(y)
                } else {
                    (x as u64).checked_add(y as u64).map(|v| v as i64)
                }
            }
            BinOp::Sub => {
                if is_int {
                    x.checked_sub(y)
                } else {
                    (x as u64).checked_sub(y as u64).map(|v| v as i64)
                }
            }
            BinOp::Mul => {
                if is_int {
                    x.checked_mul(y)
                } else {
                    (x as u64).checked_mul(y as u64).map(|v| v as i64)
                }
            }
            BinOp::Div => {
                if is_int {
                    x.checked_div(y)
                } else {
                    (x as u64).checked_div(y as u64).map(|v| v as i64)
                }
            }
            BinOp::Rem => {
                if is_int {
                    x.checked_rem(y)
                } else {
                    (x as u64).checked_rem(y as u64).map(|v| v as i64)
                }
            }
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
        for (&k, &ea) in ma {
            if let Some(&eb) = mb.get(&k) {
                if Self::scalar_eq(ea, eb) == Some(false) {
                    return true;
                }
            }
        }
        false
    }

    pub(super) fn fold_cmp_bin(&self, ta: &Ty, bop: BinOp, a: Reg, b: Reg) -> Option<bool> {
        if matches!(ta, Ty::Vec(..)) {
            let eq = self.fold_vec_eq(a, b)?;
            return match bop {
                BinOp::Eq => Some(eq),
                BinOp::Ne => Some(!eq),
                _ => None,
            };
        }
        if let Ty::Tuple(ts) = ta {
            let eq = self.fold_tuple_eq(ts.len() as u32, a, b)?;
            return match bop {
                BinOp::Eq => Some(eq),
                BinOp::Ne => Some(!eq),
                _ => None,
            };
        }
        if matches!(ta, Ty::Named(..)) {
            let mismatch = match (self.variants.get(&a), self.variants.get(&b)) {
                (Some(&va), Some(&vb)) if va != vb => true,
                _ => self.fold_fields_mismatch(a, b),
            };
            if mismatch {
                return match bop {
                    BinOp::Eq => Some(false),
                    BinOp::Ne => Some(true),
                    _ => None,
                };
            }
        }
        if matches!(ta, Ty::Bool) {
            if a == b {
                return match bop {
                    BinOp::Eq => Some(true),
                    BinOp::Ne => Some(false),
                    _ => None,
                };
            }
            let (&x, &y) = (self.bools.get(&a)?, self.bools.get(&b)?);
            return match bop {
                BinOp::Eq => Some(x == y),
                BinOp::Ne => Some(x != y),
                _ => None,
            };
        }
        if matches!(ta, Ty::F64) {
            let (&x, &y) = (self.f64s.get(&a)?, self.f64s.get(&b)?);
            return match bop {
                BinOp::Eq => Some(x == y),
                BinOp::Ne => Some(x != y),
                BinOp::Lt => Some(x < y),
                BinOp::Le => Some(x <= y),
                BinOp::Gt => Some(x > y),
                BinOp::Ge => Some(x >= y),
                _ => None,
            };
        }
        if matches!(ta, Ty::F32) {
            let (&x, &y) = (self.f32s.get(&a)?, self.f32s.get(&b)?);
            return match bop {
                BinOp::Eq => Some(x == y),
                BinOp::Ne => Some(x != y),
                BinOp::Lt => Some(x < y),
                BinOp::Le => Some(x <= y),
                BinOp::Gt => Some(x > y),
                BinOp::Ge => Some(x >= y),
                _ => None,
            };
        }
        if !matches!(ta, Ty::Int | Ty::Nat | Ty::Fin(_)) {
            return None;
        }
        if a == b {
            return match bop {
                BinOp::Eq | BinOp::Le | BinOp::Ge => Some(true),
                BinOp::Ne | BinOp::Lt | BinOp::Gt => Some(false),
                _ => None,
            };
        }
        let is_int = matches!(ta, Ty::Int);
        if !is_int {
            if self.ints.get(&b) == Some(&0) {
                match bop {
                    BinOp::Ge => return Some(true),
                    BinOp::Lt => return Some(false),
                    _ => {}
                }
            }
            if self.ints.get(&a) == Some(&0) {
                match bop {
                    BinOp::Le => return Some(true),
                    BinOp::Gt => return Some(false),
                    _ => {}
                }
            }
        } else {
            if self.ints.get(&b) == Some(&i64::MIN) {
                match bop {
                    BinOp::Ge => return Some(true),
                    BinOp::Lt => return Some(false),
                    _ => {}
                }
            }
            if self.ints.get(&b) == Some(&i64::MAX) {
                match bop {
                    BinOp::Le => return Some(true),
                    BinOp::Gt => return Some(false),
                    _ => {}
                }
            }
            if self.ints.get(&a) == Some(&i64::MIN) {
                match bop {
                    BinOp::Le => return Some(true),
                    BinOp::Gt => return Some(false),
                    _ => {}
                }
            }
            if self.ints.get(&a) == Some(&i64::MAX) {
                match bop {
                    BinOp::Ge => return Some(true),
                    BinOp::Lt => return Some(false),
                    _ => {}
                }
            }
        }
        let (x, y) = (self.ints.get(&a).copied()?, self.ints.get(&b).copied()?);
        match bop {
            BinOp::Eq => Some(if is_int {
                x == y
            } else {
                (x as u64) == (y as u64)
            }),
            BinOp::Ne => Some(if is_int {
                x != y
            } else {
                (x as u64) != (y as u64)
            }),
            BinOp::Lt => Some(if is_int {
                x < y
            } else {
                (x as u64) < (y as u64)
            }),
            BinOp::Le => Some(if is_int {
                x <= y
            } else {
                (x as u64) <= (y as u64)
            }),
            BinOp::Gt => Some(if is_int {
                x > y
            } else {
                (x as u64) > (y as u64)
            }),
            BinOp::Ge => Some(if is_int {
                x >= y
            } else {
                (x as u64) >= (y as u64)
            }),
            _ => None,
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
        if r.is_finite() {
            Some(r)
        } else {
            None
        }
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
        if r.is_finite() {
            Some(r)
        } else {
            None
        }
    }

    pub(super) fn pre_op(&mut self, op: &Op, regs: &[Ty]) -> PendingConst {
        if matches!(op, Op::Loop(_) | Op::For(..)) {
            self.clear();
            return PendingConst {
                b: None,
                i: None,
                f64: None,
                f32: None,
                vlen: None,
                vtag: None,
                fvals: None,
                vfill: None,
                velems: None,
            };
        }
        let dst = crate::verify::parts(op).0;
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
            Op::Get(d, a, idx) => Some((
                *d,
                match self.get_field(*a, *idx) {
                    Some(ScalarConst::Bool(v)) => Some(v),
                    _ => None,
                },
            )),
            Op::Payload(d, a, v_idx, f_idx) => Some((
                *d,
                match self.get_payload(*a, *v_idx, *f_idx) {
                    Some(ScalarConst::Bool(v)) => Some(v),
                    _ => None,
                },
            )),
            Op::Index(d, a, i) => Some((
                *d,
                match self.get_vec_elem(*a, *i) {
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
            Op::Prim(d, name, args) if name == "fin" && args.len() == 2 => {
                let val = self
                    .vec_lens
                    .get(&args[0])
                    .zip(self.ints.get(&args[1]))
                    .and_then(|(&len, &idx)| (idx >= 0 && idx < len).then_some(idx));
                Some((*d, val))
            }
            Op::Len(d, a) => Some((*d, self.vec_lens.get(a).copied())),
            Op::Get(d, a, idx) => Some((
                *d,
                match self.get_field(*a, *idx) {
                    Some(ScalarConst::Int(v)) => Some(v),
                    _ => None,
                },
            )),
            Op::Payload(d, a, v_idx, f_idx) => Some((
                *d,
                match self.get_payload(*a, *v_idx, *f_idx) {
                    Some(ScalarConst::Int(v)) => Some(v),
                    _ => None,
                },
            )),
            Op::Index(d, a, i) => Some((
                *d,
                match self.get_vec_elem(*a, *i) {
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
            Op::Get(d, a, idx) => Some((
                *d,
                match self.get_field(*a, *idx) {
                    Some(ScalarConst::F64(v)) => Some(v),
                    _ => None,
                },
            )),
            Op::Payload(d, a, v_idx, f_idx) => Some((
                *d,
                match self.get_payload(*a, *v_idx, *f_idx) {
                    Some(ScalarConst::F64(v)) => Some(v),
                    _ => None,
                },
            )),
            Op::Index(d, a, i) => Some((
                *d,
                match self.get_vec_elem(*a, *i) {
                    Some(ScalarConst::F64(v)) => Some(v),
                    _ => None,
                },
            )),
            Op::Prim(d, name, args) if name == "f32_to_f64" && args.len() == 1 => {
                Some((*d, self.f32s.get(&args[0]).map(|&x| f64::from(x))))
            }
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
                let mut m = BTreeMap::new();
                for (idx, &arg) in args.iter().enumerate() {
                    if let Some(sc) = self.scalar_of(arg, &regs[arg as usize]) {
                        m.insert(idx as u32, sc);
                    }
                }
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
                let mut m = BTreeMap::new();
                for (k, &arg) in args.iter().enumerate() {
                    if let Some(sc) = self.scalar_of(arg, &regs[arg as usize]) {
                        m.insert(k as i64, Some(sc));
                    }
                }
                Some((*d, (!m.is_empty()).then_some(m)))
            }
            Op::Move(d, a) => Some((*d, self.vec_elems.get(a).cloned())),
            Op::SetIndex(d, a, idx, val) => {
                if let Some((&len, &k)) = self.vec_lens.get(a).zip(self.ints.get(idx)) {
                    if k >= 0 && k < len {
                        let mut m = self.vec_elems.get(a).cloned().unwrap_or_default();
                        m.insert(k, self.scalar_of(*val, &regs[*val as usize]));
                        Some((*d, Some(m)))
                    } else {
                        Some((*d, None))
                    }
                } else {
                    Some((*d, None))
                }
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
        if let Some((d, val)) = p.b {
            if let Some(v) = val {
                self.bools.insert(d, v);
            } else {
                self.bools.remove(&d);
            }
        }
        if let Some((d, val)) = p.i {
            if let Some(v) = val {
                self.ints.insert(d, v);
            } else {
                self.ints.remove(&d);
            }
        }
        if let Some((d, val)) = p.f64 {
            if let Some(v) = val {
                self.f64s.insert(d, v);
            } else {
                self.f64s.remove(&d);
            }
        }
        if let Some((d, val)) = p.f32 {
            if let Some(v) = val {
                self.f32s.insert(d, v);
            } else {
                self.f32s.remove(&d);
            }
        }
        if let Some((d, val)) = p.vlen {
            if let Some(v) = val {
                self.vec_lens.insert(d, v);
            } else {
                self.vec_lens.remove(&d);
            }
        }
        if let Some((d, val)) = p.vtag {
            if let Some(v) = val {
                self.variants.insert(d, v);
            } else {
                self.variants.remove(&d);
            }
        }
        if let Some((d, val)) = p.fvals {
            if let Some(v) = val {
                self.fields.insert(d, v);
            } else {
                self.fields.remove(&d);
            }
        }
        if let Some((d, val)) = p.vfill {
            if let Some(v) = val {
                self.vec_fill.insert(d, v);
            } else {
                self.vec_fill.remove(&d);
            }
        }
        if let Some((d, val)) = p.velems {
            if let Some(v) = val {
                self.vec_elems.insert(d, v);
            } else {
                self.vec_elems.remove(&d);
            }
        }
    }
}
