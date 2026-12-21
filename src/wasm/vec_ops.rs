//! Direct-WASM vector elementwise codegen (`+`, `-`, `*`, `/`, unary `-v`)
//! extracted from `src/wasm/emit.rs` to keep every source module compact.

use super::{
    elem_size, uleb, wasm_ty_in, FnEmit, HelperKind, FAULT_DIV_ZERO, FAULT_INDEX, FAULT_OVERFLOW,
    G_DEPTH, G_FAULT,
};
use crate::ast::BinOp;
use crate::ir::{Func, Op, Reg};
use crate::types::Ty;
use std::collections::{HashMap, HashSet};

/// Static escape/alias analysis: returns the set of `Vec` registers in `f` that may
/// share their backing buffer with another binding. Any `SetIndex(d, d, ..)` on a register
/// NOT in this set is guaranteed uniquely owned and executes in-place with 0 bytes of COW.
pub(super) fn collect_aliased_vecs(f: &Func) -> HashSet<Reg> {
    let mut aliased = HashSet::new();
    let is_vec = |r: Reg| {
        matches!(
            f.regs.get(r as usize),
            Some(Ty::Vec(..) | Ty::Tuple(_) | Ty::Named(_, _))
        )
    };
    let mut reads: HashMap<Reg, u32> = HashMap::new();
    fn count_reads(
        ops: &[Op],
        is_vec: &dyn Fn(Reg) -> bool,
        reads: &mut HashMap<Reg, u32>,
        w: u32,
    ) {
        let bump = |r: Reg, reads: &mut HashMap<Reg, u32>| {
            if is_vec(r) {
                *reads.entry(r).or_insert(0) += w;
            }
        };
        for op in ops {
            match op {
                Op::Move(d, a) if d != a => bump(*a, reads),
                Op::Call(_, _, args)
                | Op::CallReg(_, _, args)
                | Op::Closure(_, _, args)
                | Op::Tuple(_, args)
                | Op::Record(_, args)
                | Op::Variant(_, _, args)
                | Op::List(_, args)
                | Op::Prim(_, _, args) => args.iter().for_each(|&a| bump(a, reads)),
                Op::Index(_, a, _)
                | Op::Len(_, a)
                | Op::Get(_, a, _)
                | Op::Payload(_, a, _, _)
                | Op::IsVariant(_, a, _)
                | Op::Ret(a)
                | Op::Un(_, _, a) => bump(*a, reads),
                Op::Bin(_, _, a, b) | Op::SetIndex(_, a, _, b) | Op::SetField(_, a, _, b) => {
                    bump(*a, reads);
                    bump(*b, reads);
                }
                Op::If(_, t, e) => {
                    count_reads(t, is_vec, reads, w);
                    count_reads(e, is_vec, reads, w);
                }
                Op::Block(b) => count_reads(b, is_vec, reads, w),
                Op::Loop(b) | Op::For(_, _, _, b) => count_reads(b, is_vec, reads, 2),
                _ => {}
            }
        }
    }
    count_reads(&f.body, &is_vec, &mut reads, 1);
    aliased.extend(f.params.iter().copied().filter(|&p| is_vec(p)));
    fn walk(
        ops: &[Op],
        is_vec: &dyn Fn(Reg) -> bool,
        reads: &HashMap<Reg, u32>,
        aliased: &mut HashSet<Reg>,
    ) {
        for op in ops {
            match op {
                Op::Move(d, a)
                    if d != a
                        && is_vec(*a)
                        && (aliased.contains(a) || reads.get(a).copied().unwrap_or(0) > 1) =>
                {
                    aliased.insert(*a);
                    aliased.insert(*d);
                }
                Op::Call(_, _, args)
                | Op::CallReg(_, _, args)
                | Op::Closure(_, _, args)
                | Op::Tuple(_, args)
                | Op::Record(_, args)
                | Op::Variant(_, _, args)
                | Op::List(_, args) => {
                    aliased.extend(args.iter().copied().filter(|&a| is_vec(a)));
                }
                Op::SetField(_, _, _, v) | Op::SetIndex(_, _, _, v) if is_vec(*v) => {
                    aliased.insert(*v);
                }
                Op::Get(d, _, _) | Op::Payload(d, _, _, _) | Op::Index(d, _, _) if is_vec(*d) => {
                    aliased.insert(*d);
                }
                Op::If(_, t, e) => {
                    walk(t, is_vec, reads, aliased);
                    walk(e, is_vec, reads, aliased);
                }
                Op::Block(b) | Op::Loop(b) | Op::For(_, _, _, b) => walk(b, is_vec, reads, aliased),
                _ => {}
            }
        }
    }
    walk(&f.body, &is_vec, &reads, &mut aliased);
    aliased
}

impl FnEmit<'_> {
    pub(super) fn emit_call_helper(&mut self, kind: HelperKind) {
        let idx = self.helper_idx(kind);
        self.code.push(0x10);
        uleb(&mut self.code, u64::from(idx));
    }

    pub(super) fn emit_vec_len(&mut self, loc: u32) {
        self.local_get(loc);
        self.code.extend_from_slice(&[0x28, 0x02, 0x00]);
    }

    fn emit_vec_min_len(&mut self, la: u32, lb: u32) {
        self.emit_vec_len(la);
        self.emit_vec_len(lb);
        self.emit_vec_len(la);
        self.emit_vec_len(lb);
        self.code.extend_from_slice(&[0x49, 0x1b]); // i32.lt_u; select
    }

    pub(super) fn emit_elem_addr(&mut self, base: u32, stride: i32) {
        self.local_get(base);
        self.local_get(self.tmp_i32_b);
        self.i32_const(stride);
        self.code.extend_from_slice(&[0x6c, 0x6a]);
    }

    pub(super) fn emit_loop_start(&mut self) {
        self.i32_const(0);
        self.local_set(self.tmp_i32_b);
        self.code.extend_from_slice(&[0x02, 0x40, 0x03, 0x40]);
        self.local_get(self.tmp_i32_b);
        self.local_get(self.tmp_i32_a);
        self.code.extend_from_slice(&[0x4f, 0x0d, 0x01]);
    }

    pub(super) fn emit_loop_step_end(&mut self) {
        self.local_get(self.tmp_i32_b);
        self.i32_const(1);
        self.code.push(0x6a);
        self.local_set(self.tmp_i32_b);
        self.code.extend_from_slice(&[0x0c, 0x00, 0x0b, 0x0b]);
    }

    fn emit_alloc_vec_loop(
        &mut self,
        dst_loc: u32,
        stride: i32,
        push_len: impl Fn(&mut Self),
    ) -> Result<(), String> {
        push_len(self);
        self.i32_const(stride);
        self.code.push(0x6c);
        self.i32_const(8);
        self.code.push(0x6a);
        self.local_set(self.tmp_i32_b);
        self.emit_alloc()?;
        self.local_get(self.tmp_i32_a);
        self.local_set(dst_loc);
        push_len(self);
        self.local_set(self.tmp_i32_a);
        self.local_get(dst_loc);
        self.local_get(self.tmp_i32_a);
        self.code.extend_from_slice(&[0x36, 0x02, 0x00]);
        self.emit_loop_start();
        Ok(())
    }

    fn emit_fault_propagate(&mut self) -> Result<(), String> {
        self.global_get(G_FAULT);
        self.code.extend_from_slice(&[0x04, 0x40]);
        self.global_get(G_DEPTH);
        self.i32_const(1);
        self.code.push(0x6b);
        self.global_set(G_DEPTH);
        self.emit_default_ret()?;
        self.code.extend_from_slice(&[0x0f, 0x0b]);
        Ok(())
    }

    pub(super) fn emit_if_fault(&mut self, code: i32) -> Result<(), String> {
        self.code.extend_from_slice(&[0x04, 0x40]);
        self.emit_fault_return(code)?;
        self.code.push(0x0b);
        Ok(())
    }

    fn emit_load_ty(&mut self, ty: &Ty, off: u8, ctx: &str) -> Result<(), String> {
        match ty {
            Ty::Int | Ty::Nat | Ty::Fin(_) => self.code.extend_from_slice(&[0x29, 0x03, off]),
            Ty::F64 => self.code.extend_from_slice(&[0x2b, 0x03, off]),
            Ty::F32 => self.code.extend_from_slice(&[0x2a, 0x02, off]),
            Ty::Bool | Ty::Tuple(_) | Ty::Named(_, _) | Ty::Vec(..) | Ty::Fn(..) => {
                self.code.extend_from_slice(&[0x28, 0x02, off])
            }
            other => return Err(format!("direct WASM `{ctx}` unsupported input `{other}`")),
        }
        Ok(())
    }

    fn emit_store_ty(&mut self, ty: &Ty, off: u8, ctx: &str) -> Result<(), String> {
        match ty {
            Ty::Int | Ty::Nat | Ty::Fin(_) => self.code.extend_from_slice(&[0x37, 0x03, off]),
            Ty::F64 => self.code.extend_from_slice(&[0x39, 0x03, off]),
            Ty::F32 => self.code.extend_from_slice(&[0x38, 0x02, off]),
            Ty::Bool | Ty::Tuple(_) | Ty::Named(_, _) | Ty::Vec(..) | Ty::Fn(..) => {
                self.code.extend_from_slice(&[0x36, 0x02, off])
            }
            other => return Err(format!("direct WASM `{ctx}` unsupported output `{other}`")),
        }
        Ok(())
    }

    pub(super) fn emit_vec_neg(&mut self, d: Reg, a: Reg, elem: &Ty) -> Result<(), String> {
        let la = self.reg_local[a as usize];
        let dst_loc = self.reg_local[d as usize];
        match elem {
            Ty::Int => {
                self.emit_alloc_vec_loop(dst_loc, 8, |e| e.emit_vec_len(la))?;
                self.emit_elem_addr(la, 8);
                self.code.extend_from_slice(&[0x29, 0x03, 0x08]);
                self.local_set(self.tmp_i64_a);
                self.local_get(self.tmp_i64_a);
                self.i64_const(i64::MIN);
                self.code.push(0x51);
                self.emit_if_fault(FAULT_OVERFLOW)?;
                self.emit_elem_addr(dst_loc, 8);
                self.i64_const(0);
                self.local_get(self.tmp_i64_a);
                self.code.extend_from_slice(&[0x7d, 0x37, 0x03, 0x08]);
                self.emit_loop_step_end();
                Ok(())
            }
            Ty::F64 | Ty::F32 => {
                let is_f64 = matches!(elem, Ty::F64);
                let stride = if is_f64 { 8 } else { 4 };
                self.emit_alloc_vec_loop(dst_loc, stride, |e| e.emit_vec_len(la))?;
                self.emit_elem_addr(dst_loc, stride);
                self.emit_elem_addr(la, stride);
                if is_f64 {
                    self.code.extend_from_slice(&[0x2b, 0x03, 0x08, 0x9a]);
                    self.emit_canon_f64();
                    self.code.extend_from_slice(&[0x39, 0x03, 0x08]);
                } else {
                    self.code.extend_from_slice(&[0x2a, 0x02, 0x08, 0x8c]);
                    self.emit_canon_f32();
                    self.code.extend_from_slice(&[0x38, 0x02, 0x08]);
                }
                self.emit_loop_step_end();
                Ok(())
            }
            other => Err(format!(
                "direct WASM unsupported unary `-` on `Vec {other}`"
            )),
        }
    }

    pub(super) fn emit_vec_bin(
        &mut self,
        d: Reg,
        bop: BinOp,
        la: u32,
        lb: u32,
        elem: &Ty,
    ) -> Result<(), String> {
        if matches!(bop, BinOp::Eq | BinOp::Ne) {
            return self.emit_vec_eq(d, bop == BinOp::Ne, la, lb, elem);
        }
        let dst_loc = self.reg_local[d as usize];
        match elem {
            Ty::F64 | Ty::F32 => {
                let is_f64 = matches!(elem, Ty::F64);
                let stride = if is_f64 { 8 } else { 4 };
                let op_byte: u8 = match (is_f64, bop) {
                    (true, BinOp::Add) => 0xa0,
                    (true, BinOp::Sub) => 0xa1,
                    (true, BinOp::Mul) => 0xa2,
                    (true, BinOp::Div) => 0xa3,
                    (false, BinOp::Add) => 0x92,
                    (false, BinOp::Sub) => 0x93,
                    (false, BinOp::Mul) => 0x94,
                    (false, BinOp::Div) => 0x95,
                    _ => return Err(format!("direct WASM unsupported Vec<{elem}> op `{bop:?}`")),
                };
                self.emit_alloc_vec_loop(dst_loc, stride, |e| e.emit_vec_min_len(la, lb))?;
                self.emit_elem_addr(dst_loc, stride);
                self.emit_elem_addr(la, stride);
                self.code.extend_from_slice(if is_f64 {
                    &[0x2b, 0x03, 0x08]
                } else {
                    &[0x2a, 0x02, 0x08]
                });
                self.emit_elem_addr(lb, stride);
                self.code.extend_from_slice(if is_f64 {
                    &[0x2b, 0x03, 0x08]
                } else {
                    &[0x2a, 0x02, 0x08]
                });
                self.code.push(op_byte);
                if is_f64 {
                    self.emit_canon_f64();
                    self.code.extend_from_slice(&[0x39, 0x03, 0x08]);
                } else {
                    self.emit_canon_f32();
                    self.code.extend_from_slice(&[0x38, 0x02, 0x08]);
                }
                self.emit_loop_step_end();
                Ok(())
            }
            Ty::Int | Ty::Nat => {
                let is_int = matches!(elem, Ty::Int);
                if !matches!(
                    bop,
                    BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem
                ) {
                    return Err(format!("direct WASM unsupported Vec whole op `{bop:?}`"));
                }
                self.emit_alloc_vec_loop(dst_loc, 8, |e| e.emit_vec_min_len(la, lb))?;
                self.emit_elem_addr(la, 8);
                self.code.extend_from_slice(&[0x29, 0x03, 0x08]);
                self.local_set(self.tmp_i64_a);
                self.emit_elem_addr(lb, 8);
                self.code.extend_from_slice(&[0x29, 0x03, 0x08]);
                self.local_set(self.tmp_i64_b);
                self.emit_vec_whole_guard(bop, is_int)?;
                self.emit_elem_addr(dst_loc, 8);
                self.local_get(self.tmp_i64_a);
                self.local_get(self.tmp_i64_b);
                self.code.push(match (bop, is_int) {
                    (BinOp::Add, _) => 0x7c,
                    (BinOp::Sub, _) => 0x7d,
                    (BinOp::Mul, _) => 0x7e,
                    (BinOp::Div, true) => 0x7f,
                    (BinOp::Div, false) => 0x80,
                    (BinOp::Rem, true) => 0x81,
                    (BinOp::Rem, false) => 0x82,
                    _ => unreachable!(),
                });
                self.code.extend_from_slice(&[0x37, 0x03, 0x08]);
                self.emit_loop_step_end();
                Ok(())
            }
            other => Err(format!(
                "direct WASM unsupported binary op `{bop:?}` on `Vec {other}`"
            )),
        }
    }

    fn emit_vec_whole_guard(&mut self, bop: BinOp, is_int: bool) -> Result<(), String> {
        let (a, b) = (self.tmp_i64_a, self.tmp_i64_b);
        match (is_int, bop) {
            (true, BinOp::Add | BinOp::Sub) => {
                let (c1, c2, op) = if bop == BinOp::Add {
                    (0x55, 0x53, 0x7d)
                } else {
                    (0x53, 0x55, 0x7c)
                };
                self.local_get(b);
                self.i64_const(0);
                self.code.push(c1);
                self.local_get(a);
                self.i64_const(i64::MAX);
                self.local_get(b);
                self.code.extend_from_slice(&[op, 0x55, 0x71]);
                self.local_get(b);
                self.i64_const(0);
                self.code.push(c2);
                self.local_get(a);
                self.i64_const(i64::MIN);
                self.local_get(b);
                self.code.extend_from_slice(&[op, 0x53, 0x71, 0x72]);
                self.emit_if_fault(FAULT_OVERFLOW)?;
            }
            (true, BinOp::Mul) => {
                self.local_get(b);
                self.i64_const(0);
                self.code.extend_from_slice(&[0x52, 0x04, 0x40]);
                self.local_get(a);
                self.i64_const(i64::MIN);
                self.code.push(0x51);
                self.local_get(b);
                self.i64_const(-1);
                self.code.extend_from_slice(&[0x51, 0x71]);
                self.emit_if_fault(FAULT_OVERFLOW)?;
                self.local_get(a);
                self.local_get(b);
                self.code.push(0x7e);
                self.local_get(b);
                self.code.push(0x7f);
                self.local_get(a);
                self.code.push(0x52);
                self.emit_if_fault(FAULT_OVERFLOW)?;
                self.code.push(0x0b);
            }
            (true, BinOp::Div | BinOp::Rem) => {
                self.local_get(b);
                self.code.push(0x50);
                self.emit_if_fault(FAULT_DIV_ZERO)?;
                self.local_get(a);
                self.i64_const(i64::MIN);
                self.code.push(0x51);
                self.local_get(b);
                self.i64_const(-1);
                self.code.extend_from_slice(&[0x51, 0x71]);
                self.emit_if_fault(FAULT_OVERFLOW)?;
            }
            (false, BinOp::Add) => {
                self.local_get(a);
                self.local_get(b);
                self.code.push(0x7c);
                self.local_get(a);
                self.code.push(0x54);
                self.emit_if_fault(FAULT_OVERFLOW)?;
            }
            (false, BinOp::Sub) => {
                self.local_get(a);
                self.local_get(b);
                self.code.push(0x54);
                self.emit_if_fault(FAULT_OVERFLOW)?;
            }
            (false, BinOp::Mul) => {
                self.local_get(b);
                self.i64_const(0);
                self.code.extend_from_slice(&[0x52, 0x04, 0x40]);
                self.local_get(a);
                self.local_get(b);
                self.code.push(0x7e);
                self.local_get(b);
                self.code.push(0x80);
                self.local_get(a);
                self.code.push(0x52);
                self.emit_if_fault(FAULT_OVERFLOW)?;
                self.code.push(0x0b);
            }
            (false, BinOp::Div | BinOp::Rem) => {
                self.local_get(b);
                self.code.push(0x50);
                self.emit_if_fault(FAULT_DIV_ZERO)?;
            }
            _ => unreachable!(),
        }
        Ok(())
    }

    fn emit_vec_eq(
        &mut self,
        d: Reg,
        invert: bool,
        la: u32,
        lb: u32,
        elem: &Ty,
    ) -> Result<(), String> {
        let (stride, ne_op) = match elem {
            Ty::Int | Ty::Nat => (8, 0x52u8),
            Ty::F64 => (8, 0x62),
            Ty::F32 => (4, 0x5c),
            Ty::Bool => (4, 0x47),
            other => return Err(format!("direct WASM unsupported `Vec {other}` equality")),
        };
        let dst_loc = self.reg_local[d as usize];
        self.i32_const(1);
        self.local_set(dst_loc);
        self.code.extend_from_slice(&[0x02, 0x40]);
        self.emit_vec_len(la);
        self.local_tee(self.tmp_i32_a);
        self.emit_vec_len(lb);
        self.code.extend_from_slice(&[0x47, 0x04, 0x40]);
        self.i32_const(0);
        self.local_set(dst_loc);
        self.code.extend_from_slice(&[0x0c, 0x01, 0x0b]);
        self.i32_const(0);
        self.local_set(self.tmp_i32_b);
        self.code.extend_from_slice(&[0x03, 0x40]);
        self.local_get(self.tmp_i32_b);
        self.local_get(self.tmp_i32_a);
        self.code.extend_from_slice(&[0x4f, 0x0d, 0x01]);
        self.emit_elem_addr(la, stride);
        self.emit_load_ty(elem, 0x08, "eq")?;
        self.emit_elem_addr(lb, stride);
        self.emit_load_ty(elem, 0x08, "eq")?;
        self.code.extend_from_slice(&[ne_op, 0x04, 0x40]);
        self.i32_const(0);
        self.local_set(dst_loc);
        self.code.extend_from_slice(&[0x0c, 0x02, 0x0b]);
        self.emit_loop_step_end();
        if invert {
            self.local_get(dst_loc);
            self.code.push(0x45);
            self.local_set(dst_loc);
        }
        Ok(())
    }

    fn emit_hof_call(
        &mut self,
        fn_arg: Reg,
        prim_ref: Option<&str>,
        closure: Option<&(String, Vec<Reg>)>,
        fn_ref: Option<&str>,
        sig: impl FnOnce(&mut Self) -> Result<(Vec<u8>, u8), String>,
        ctx: &str,
    ) -> Result<(), String> {
        if let Some(pname) = prim_ref {
            self.emit_prim_unary_op(pname)?;
        } else if let Some((name, _)) = closure {
            let idx = self.fn_index[name.as_str()];
            self.code.push(0x10);
            uleb(&mut self.code, u64::from(idx));
        } else if let Some(name) = fn_ref {
            let idx = *self
                .fn_index
                .get(name)
                .ok_or_else(|| format!("direct WASM `{ctx}` unknown function `{name}`"))?;
            self.code.push(0x10);
            uleb(&mut self.code, u64::from(idx));
        } else {
            let (params, ret) = sig(self)?;
            let tidx = self.intern_type_sig(params, ret);
            self.local_get(self.reg_local[fn_arg as usize]);
            self.code.push(0x11);
            uleb(&mut self.code, u64::from(tidx));
            self.code.push(0x00);
        }
        Ok(())
    }

    pub(super) fn emit_vec_map(&mut self, d: Reg, args: &[Reg]) -> Result<(), String> {
        let prim_ref = self.prim_refs.get(&args[0]).cloned();
        let closure = self.closures.get(&args[0]).cloned();
        let fn_ref = self.fn_refs.get(&args[0]).cloned();
        let Ty::Vec(in_e, _) = &self.f.regs[args[1] as usize] else {
            return Err(format!(
                "direct WASM `map` non-Vec input `{}`",
                self.f.regs[args[1] as usize]
            ));
        };
        let Ty::Vec(out_e, _) = &self.f.regs[d as usize] else {
            return Err(format!(
                "direct WASM `map` non-Vec output `{}`",
                self.f.regs[d as usize]
            ));
        };
        let (in_elem, out_elem) = (in_e.as_ref().clone(), out_e.as_ref().clone());
        let (in_esz, out_esz) = (elem_size(&in_elem)?, elem_size(&out_elem)?);
        let (xs_loc, dst_loc) = (self.reg_local[args[1] as usize], self.reg_local[d as usize]);
        self.emit_alloc_vec_loop(dst_loc, out_esz, |e| e.emit_vec_len(xs_loc))?;
        self.emit_elem_addr(dst_loc, out_esz);
        if let Some((_, ref caps)) = closure {
            for c in caps {
                self.local_get(self.reg_local[*c as usize]);
            }
        }
        self.emit_elem_addr(xs_loc, in_esz);
        self.emit_load_ty(&in_elem, 0x08, "map")?;
        self.emit_hof_call(
            args[0],
            prim_ref.as_deref(),
            closure.as_ref(),
            fn_ref.as_deref(),
            |e| {
                let a = wasm_ty_in(&in_elem, e.types, &mut Vec::new())?;
                let r = wasm_ty_in(&out_elem, e.types, &mut Vec::new())?;
                Ok((vec![a], r))
            },
            "map",
        )?;
        self.emit_store_ty(&out_elem, 0x08, "map")?;
        self.emit_fault_propagate()?;
        self.emit_loop_step_end();
        Ok(())
    }

    pub(super) fn emit_vec_fold(&mut self, d: Reg, args: &[Reg]) -> Result<(), String> {
        let closure = self.closures.get(&args[0]).cloned();
        let fn_ref = self.fn_refs.get(&args[0]).cloned();
        let Ty::Vec(in_e, _) = &self.f.regs[args[2] as usize] else {
            return Err(format!(
                "direct WASM `fold` non-Vec input `{}`",
                self.f.regs[args[2] as usize]
            ));
        };
        let in_elem = in_e.as_ref().clone();
        let in_esz = elem_size(&in_elem)?;
        let (init_loc, xs_loc, dst_loc) = (
            self.reg_local[args[1] as usize],
            self.reg_local[args[2] as usize],
            self.reg_local[d as usize],
        );
        self.local_get(init_loc);
        self.local_set(dst_loc);
        self.emit_vec_len(xs_loc);
        self.local_set(self.tmp_i32_a);
        self.emit_loop_start();
        if let Some((_, ref caps)) = closure {
            for c in caps {
                self.local_get(self.reg_local[*c as usize]);
            }
        }
        self.local_get(dst_loc);
        self.emit_elem_addr(xs_loc, in_esz);
        self.emit_load_ty(&in_elem, 0x08, "fold")?;
        self.emit_hof_call(
            args[0],
            None,
            closure.as_ref(),
            fn_ref.as_deref(),
            |e| {
                let acc = wasm_ty_in(&e.f.regs[d as usize], e.types, &mut Vec::new())?;
                let inp = wasm_ty_in(&in_elem, e.types, &mut Vec::new())?;
                Ok((vec![acc, inp], acc))
            },
            "fold",
        )?;
        self.local_set(dst_loc);
        self.emit_fault_propagate()?;
        self.emit_loop_step_end();
        Ok(())
    }

    /// Mark a Vec pointer as shared (offset +4 = 1) so future SetIndex performs COW.
    pub(super) fn emit_mark_vec_shared(&mut self, r: Reg) {
        if matches!(self.f.regs[r as usize], Ty::Vec(..)) && self.aliased_vecs.contains(&r) {
            let loc = self.reg_local[r as usize];
            self.local_get(loc);
            self.code.extend_from_slice(&[0x04, 0x40]);
            self.local_get(loc);
            self.i32_const(1);
            self.code.extend_from_slice(&[0x36, 0x02, 0x04, 0x0b]);
        }
    }

    /// Value-semantics `Op::SetIndex(d, a, i, v)` with O(1) in-place fast path when uniquely owned.
    pub(super) fn emit_vec_set_index(
        &mut self,
        d: Reg,
        a: Reg,
        i: Reg,
        v: Reg,
    ) -> Result<(), String> {
        let Ty::Vec(elem, _) = &self.f.regs[a as usize] else {
            return Err("direct WASM SetIndex on non-Vec".into());
        };
        let elem = elem.as_ref().clone();
        let esz = elem_size(&elem)?;
        let (a_loc, d_loc) = (self.reg_local[a as usize], self.reg_local[d as usize]);
        let known_in_bounds = self
            .consts
            .vec_lens
            .get(&a)
            .zip(self.consts.ints.get(&i))
            .and_then(|(&len, &idx)| {
                (idx >= 0 && idx < len)
                    .then(|| (idx as i32).checked_mul(esz)?.checked_add(8))
                    .flatten()
            });
        if known_in_bounds.is_none() {
            self.local_get(self.reg_local[i as usize]);
            self.local_tee(self.tmp_i64_a);
            self.i64_const(0);
            self.code.push(0x53);
            self.local_get(self.tmp_i64_a);
            self.emit_vec_len(a_loc);
            self.code.extend_from_slice(&[0xad, 0x59, 0x72]);
            self.emit_if_fault(FAULT_INDEX)?;
        }
        if d != a || self.aliased_vecs.contains(&a) {
            *self.used_cow = true;
            self.local_get(a_loc);
            self.i32_const(esz);
            self.i32_const(if d != a { 1 } else { 0 });
            self.emit_call_helper(HelperKind::Cow);
            self.local_set(d_loc);
            self.emit_fault_propagate()?;
        }
        if let Some(off) = known_in_bounds {
            self.local_get(d_loc);
            self.i32_const(off);
            self.code.push(0x6a);
        } else {
            self.local_get(d_loc);
            self.i32_const(8);
            self.code.push(0x6a);
            self.local_get(self.tmp_i64_a);
            self.code.push(0xa7);
            self.i32_const(esz);
            self.code.extend_from_slice(&[0x6c, 0x6a]);
        }
        self.local_get(self.reg_local[v as usize]);
        self.emit_store_ty(&elem, 0x00, "SetIndex")
    }
}

/// Build the compact shared WASM helper `__ruchy_cow_vec(ptr: i32, esz: i32, force: i32) -> i32`.
pub(super) fn build_cow_helper_body() -> Vec<u8> {
    use super::{sleb, FAULT_MEMORY, G_HEAP, I32, MAX_MEM_BYTES};
    let mut code = Vec::new();
    code.extend_from_slice(&[0x20, 0x02, 0x45, 0x20, 0x00, 0x28, 0x02, 0x04, 0x45, 0x71]);
    code.extend_from_slice(&[0x04, 0x40, 0x20, 0x00, 0x0f, 0x0b]);
    code.extend_from_slice(&[
        0x20, 0x00, 0x28, 0x02, 0x00, 0x20, 0x01, 0x6c, 0x41, 0x08, 0x6a, 0x21, 0x03,
    ]);
    code.push(0x23);
    uleb(&mut code, u64::from(G_HEAP));
    code.extend_from_slice(&[
        0x22, 0x04, 0x20, 0x03, 0x41, 0x07, 0x6a, 0x41, 0x78, 0x71, 0x6a, 0x22, 0x05,
    ]);
    code.push(0x41);
    sleb(&mut code, i64::from(MAX_MEM_BYTES));
    code.extend_from_slice(&[0x4b, 0x04, 0x40, 0x41]);
    sleb(&mut code, i64::from(FAULT_MEMORY));
    code.push(0x24);
    uleb(&mut code, u64::from(G_FAULT));
    code.extend_from_slice(&[0x41, 0x00, 0x0f, 0x0b]);
    code.extend_from_slice(&[0x20, 0x05, 0x3f, 0x00, 0x41]);
    sleb(&mut code, 16);
    code.extend_from_slice(&[0x74, 0x4b, 0x04, 0x40, 0x20, 0x05, 0x41]);
    sleb(&mut code, 65535);
    code.extend_from_slice(&[0x6a, 0x41]);
    sleb(&mut code, 16);
    code.extend_from_slice(&[0x76, 0x3f, 0x00, 0x6b, 0x40, 0x00, 0x41]);
    sleb(&mut code, -1);
    code.extend_from_slice(&[0x46, 0x04, 0x40, 0x41]);
    sleb(&mut code, i64::from(FAULT_MEMORY));
    code.push(0x24);
    uleb(&mut code, u64::from(G_FAULT));
    code.extend_from_slice(&[0x41, 0x00, 0x0f, 0x0b, 0x0b]);
    code.extend_from_slice(&[0x20, 0x05, 0x24]);
    uleb(&mut code, u64::from(G_HEAP));
    code.extend_from_slice(&[0x02, 0x40, 0x03, 0x40, 0x20, 0x03, 0x45, 0x0d, 0x01]);
    code.extend_from_slice(&[0x20, 0x03, 0x41, 0x04, 0x6b, 0x22, 0x03, 0x20, 0x04, 0x6a]);
    code.extend_from_slice(&[
        0x20, 0x00, 0x20, 0x03, 0x6a, 0x28, 0x02, 0x00, 0x36, 0x02, 0x00,
    ]);
    code.extend_from_slice(&[
        0x0c, 0x00, 0x0b, 0x0b, 0x20, 0x04, 0x41, 0x00, 0x36, 0x02, 0x04, 0x20, 0x04, 0x0b,
    ]);
    let mut body = Vec::new();
    uleb(&mut body, 1);
    uleb(&mut body, 3);
    body.push(I32);
    body.extend_from_slice(&code);
    body
}
