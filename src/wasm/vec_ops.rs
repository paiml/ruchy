//! Direct-WASM vector elementwise codegen (`+`, `-`, `*`, `/`, unary `-v`)
//! extracted from `src/wasm/emit.rs` to keep every source module compact.

use super::{
    elem_size, uleb, wasm_ty_in, FnEmit, FAULT_DIV_ZERO, FAULT_INDEX, FAULT_OVERFLOW, G_DEPTH,
    G_FAULT,
};
use crate::ast::BinOp;
use crate::ir::Reg;
use crate::ir::{Func, Op};
use crate::types::Ty;
use std::collections::HashSet;

/// Static escape/alias analysis: returns the set of `Vec` registers in `f` that may
/// share their backing buffer with another binding (function parameters, `Move` sources,
/// call/closure/aggregate arguments). Any `SetIndex(d, d, ..)` on a register NOT in this
/// set is guaranteed uniquely owned and executes in-place with 0 bytes of COW overhead.
pub(super) fn collect_aliased_vecs(f: &Func) -> HashSet<Reg> {
    use std::collections::HashMap;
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
        in_loop: bool,
    ) {
        let bump = |r: Reg, reads: &mut HashMap<Reg, u32>, w: u32| {
            if is_vec(r) {
                *reads.entry(r).or_insert(0) += w;
            }
        };
        let w = if in_loop { 2 } else { 1 };
        for op in ops {
            match op {
                Op::Move(d, a) if d != a => bump(*a, reads, w),
                Op::Call(_, _, args)
                | Op::CallReg(_, _, args)
                | Op::Closure(_, _, args)
                | Op::Tuple(_, args)
                | Op::Record(_, args)
                | Op::Variant(_, _, args)
                | Op::List(_, args)
                | Op::Prim(_, _, args) => {
                    for &a in args {
                        bump(a, reads, w);
                    }
                }
                Op::Index(_, a, _)
                | Op::Len(_, a)
                | Op::Get(_, a, _)
                | Op::Payload(_, a, _, _)
                | Op::IsVariant(_, a, _)
                | Op::Ret(a)
                | Op::Un(_, _, a) => {
                    bump(*a, reads, w);
                }
                Op::Bin(_, _, a, b) => {
                    bump(*a, reads, w);
                    bump(*b, reads, w);
                }
                Op::SetIndex(_, a, _, v) => {
                    bump(*a, reads, w);
                    bump(*v, reads, w);
                }
                Op::SetField(_, a, _, v) => {
                    bump(*a, reads, w);
                    bump(*v, reads, w);
                }
                Op::If(_, t, e) => {
                    count_reads(t, is_vec, reads, in_loop);
                    count_reads(e, is_vec, reads, in_loop);
                }
                Op::Block(b) => count_reads(b, is_vec, reads, in_loop),
                Op::Loop(b) | Op::For(_, _, _, b) => count_reads(b, is_vec, reads, true),
                _ => {}
            }
        }
    }
    count_reads(&f.body, &is_vec, &mut reads, false);
    for &p in &f.params {
        if is_vec(p) {
            aliased.insert(p);
        }
    }
    fn walk(
        ops: &[Op],
        is_vec: &dyn Fn(Reg) -> bool,
        reads: &HashMap<Reg, u32>,
        aliased: &mut HashSet<Reg>,
    ) {
        for op in ops {
            match op {
                // Only aliases if `a` is read more than once (otherwise ownership moves to `d`).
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
                    for &a in args {
                        if is_vec(a) {
                            aliased.insert(a);
                        }
                    }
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
                Op::Block(b) | Op::Loop(b) | Op::For(_, _, _, b) => {
                    walk(b, is_vec, reads, aliased);
                }
                _ => {}
            }
        }
    }
    walk(&f.body, &is_vec, &reads, &mut aliased);
    aliased
}

impl FnEmit<'_> {
    pub(super) fn emit_vec_neg(&mut self, d: Reg, a: Reg, elem: &Ty) -> Result<(), String> {
        let la = self.reg_local[a as usize];
        let dst_loc = self.reg_local[d as usize];
        match elem {
            Ty::Int => {
                self.local_get(la);
                self.code.extend_from_slice(&[0x28, 0x02, 0x00]);
                self.i32_const(8);
                self.code.push(0x6c);
                self.i32_const(8);
                self.code.push(0x6a);
                self.local_set(self.tmp_i32_b);
                self.emit_alloc()?;
                self.local_get(self.tmp_i32_a);
                self.local_set(dst_loc);
                self.local_get(la);
                self.code.extend_from_slice(&[0x28, 0x02, 0x00]);
                self.local_set(self.tmp_i32_a);
                self.local_get(dst_loc);
                self.local_get(self.tmp_i32_a);
                self.code.extend_from_slice(&[0x36, 0x02, 0x00]);
                self.i32_const(0);
                self.local_set(self.tmp_i32_b);
                self.code.extend_from_slice(&[0x02, 0x40, 0x03, 0x40]);
                self.local_get(self.tmp_i32_b);
                self.local_get(self.tmp_i32_a);
                self.code.push(0x4f);
                self.code.extend_from_slice(&[0x0d, 0x01]);
                self.local_get(la);
                self.local_get(self.tmp_i32_b);
                self.i32_const(8);
                self.code.push(0x6c);
                self.code.push(0x6a);
                self.code.extend_from_slice(&[0x29, 0x03, 0x08]);
                self.local_set(self.tmp_i64_a);
                self.local_get(self.tmp_i64_a);
                self.i64_const(i64::MIN);
                self.code.push(0x51);
                self.code.extend_from_slice(&[0x04, 0x40]);
                self.emit_fault_return(FAULT_OVERFLOW)?;
                self.code.push(0x0b);
                self.local_get(dst_loc);
                self.local_get(self.tmp_i32_b);
                self.i32_const(8);
                self.code.push(0x6c);
                self.code.push(0x6a);
                self.i64_const(0);
                self.local_get(self.tmp_i64_a);
                self.code.push(0x7d);
                self.code.extend_from_slice(&[0x37, 0x03, 0x08]);
                self.local_get(self.tmp_i32_b);
                self.i32_const(1);
                self.code.push(0x6a);
                self.local_set(self.tmp_i32_b);
                self.code.extend_from_slice(&[0x0c, 0x00]);
                self.code.extend_from_slice(&[0x0b, 0x0b]);
                Ok(())
            }
            Ty::F64 | Ty::F32 => {
                let is_f64 = matches!(elem, Ty::F64);
                let stride: i32 = if is_f64 { 8 } else { 4 };
                self.local_get(la);
                self.code.extend_from_slice(&[0x28, 0x02, 0x00]);
                self.i32_const(stride);
                self.code.push(0x6c);
                self.i32_const(8);
                self.code.push(0x6a);
                self.local_set(self.tmp_i32_b);
                self.emit_alloc()?;
                self.local_get(self.tmp_i32_a);
                self.local_set(dst_loc);
                self.local_get(la);
                self.code.extend_from_slice(&[0x28, 0x02, 0x00]);
                self.local_set(self.tmp_i32_a);
                self.local_get(dst_loc);
                self.local_get(self.tmp_i32_a);
                self.code.extend_from_slice(&[0x36, 0x02, 0x00]);
                self.i32_const(0);
                self.local_set(self.tmp_i32_b);
                self.code.extend_from_slice(&[0x02, 0x40, 0x03, 0x40]);
                self.local_get(self.tmp_i32_b);
                self.local_get(self.tmp_i32_a);
                self.code.push(0x4f);
                self.code.extend_from_slice(&[0x0d, 0x01]);
                self.local_get(dst_loc);
                self.local_get(self.tmp_i32_b);
                self.i32_const(stride);
                self.code.push(0x6c);
                self.code.push(0x6a);
                self.local_get(la);
                self.local_get(self.tmp_i32_b);
                self.i32_const(stride);
                self.code.push(0x6c);
                self.code.push(0x6a);
                if is_f64 {
                    self.code.extend_from_slice(&[0x2b, 0x03, 0x08]);
                    self.code.push(0x9a);
                    self.emit_canon_f64();
                    self.code.extend_from_slice(&[0x39, 0x03, 0x08]);
                } else {
                    self.code.extend_from_slice(&[0x2a, 0x02, 0x08]);
                    self.code.push(0x8c);
                    self.emit_canon_f32();
                    self.code.extend_from_slice(&[0x38, 0x02, 0x08]);
                }
                self.local_get(self.tmp_i32_b);
                self.i32_const(1);
                self.code.push(0x6a);
                self.local_set(self.tmp_i32_b);
                self.code.extend_from_slice(&[0x0c, 0x00]);
                self.code.extend_from_slice(&[0x0b, 0x0b]);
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
        match elem {
            Ty::F64 | Ty::F32 => {
                let is_f64 = matches!(elem, Ty::F64);
                let stride: i32 = if is_f64 { 8 } else { 4 };
                let op_byte: u8 = if is_f64 {
                    match bop {
                        BinOp::Add => 0xa0,
                        BinOp::Sub => 0xa1,
                        BinOp::Mul => 0xa2,
                        BinOp::Div => 0xa3,
                        _ => return Err(format!("direct WASM unsupported Vec<f64> op `{bop:?}`")),
                    }
                } else {
                    match bop {
                        BinOp::Add => 0x92,
                        BinOp::Sub => 0x93,
                        BinOp::Mul => 0x94,
                        BinOp::Div => 0x95,
                        _ => return Err(format!("direct WASM unsupported Vec<f32> op `{bop:?}`")),
                    }
                };
                let dst_loc = self.reg_local[d as usize];
                self.local_get(la);
                self.code.extend_from_slice(&[0x28, 0x02, 0x00]);
                self.local_get(lb);
                self.code.extend_from_slice(&[0x28, 0x02, 0x00]);
                self.local_get(la);
                self.code.extend_from_slice(&[0x28, 0x02, 0x00]);
                self.local_get(lb);
                self.code.extend_from_slice(&[0x28, 0x02, 0x00]);
                self.code.push(0x49);
                self.code.push(0x1b);
                self.i32_const(stride);
                self.code.push(0x6c);
                self.i32_const(8);
                self.code.push(0x6a);
                self.local_set(self.tmp_i32_b);
                self.emit_alloc()?;
                self.local_get(self.tmp_i32_a);
                self.local_set(dst_loc);
                self.local_get(la);
                self.code.extend_from_slice(&[0x28, 0x02, 0x00]);
                self.local_get(lb);
                self.code.extend_from_slice(&[0x28, 0x02, 0x00]);
                self.local_get(la);
                self.code.extend_from_slice(&[0x28, 0x02, 0x00]);
                self.local_get(lb);
                self.code.extend_from_slice(&[0x28, 0x02, 0x00]);
                self.code.push(0x49);
                self.code.push(0x1b);
                self.local_set(self.tmp_i32_a);
                self.local_get(dst_loc);
                self.local_get(self.tmp_i32_a);
                self.code.extend_from_slice(&[0x36, 0x02, 0x00]);
                self.i32_const(0);
                self.local_set(self.tmp_i32_b);
                self.code.extend_from_slice(&[0x02, 0x40, 0x03, 0x40]);
                self.local_get(self.tmp_i32_b);
                self.local_get(self.tmp_i32_a);
                self.code.push(0x4f);
                self.code.extend_from_slice(&[0x0d, 0x01]);
                self.local_get(dst_loc);
                self.local_get(self.tmp_i32_b);
                self.i32_const(stride);
                self.code.push(0x6c);
                self.code.push(0x6a);
                self.local_get(la);
                self.local_get(self.tmp_i32_b);
                self.i32_const(stride);
                self.code.push(0x6c);
                self.code.push(0x6a);
                if is_f64 {
                    self.code.extend_from_slice(&[0x2b, 0x03, 0x08]);
                } else {
                    self.code.extend_from_slice(&[0x2a, 0x02, 0x08]);
                }
                self.local_get(lb);
                self.local_get(self.tmp_i32_b);
                self.i32_const(stride);
                self.code.push(0x6c);
                self.code.push(0x6a);
                if is_f64 {
                    self.code.extend_from_slice(&[0x2b, 0x03, 0x08]);
                    self.code.push(op_byte);
                    self.emit_canon_f64();
                    self.code.extend_from_slice(&[0x39, 0x03, 0x08]);
                } else {
                    self.code.extend_from_slice(&[0x2a, 0x02, 0x08]);
                    self.code.push(op_byte);
                    self.emit_canon_f32();
                    self.code.extend_from_slice(&[0x38, 0x02, 0x08]);
                }
                self.local_get(self.tmp_i32_b);
                self.i32_const(1);
                self.code.push(0x6a);
                self.local_set(self.tmp_i32_b);
                self.code.extend_from_slice(&[0x0c, 0x00]);
                self.code.extend_from_slice(&[0x0b, 0x0b]);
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
                let dst_loc = self.reg_local[d as usize];
                self.local_get(la);
                self.code.extend_from_slice(&[0x28, 0x02, 0x00]);
                self.local_get(lb);
                self.code.extend_from_slice(&[0x28, 0x02, 0x00]);
                self.local_get(la);
                self.code.extend_from_slice(&[0x28, 0x02, 0x00]);
                self.local_get(lb);
                self.code.extend_from_slice(&[0x28, 0x02, 0x00]);
                self.code.push(0x49);
                self.code.push(0x1b);
                self.i32_const(8);
                self.code.push(0x6c);
                self.i32_const(8);
                self.code.push(0x6a);
                self.local_set(self.tmp_i32_b);
                self.emit_alloc()?;
                self.local_get(self.tmp_i32_a);
                self.local_set(dst_loc);
                self.local_get(la);
                self.code.extend_from_slice(&[0x28, 0x02, 0x00]);
                self.local_get(lb);
                self.code.extend_from_slice(&[0x28, 0x02, 0x00]);
                self.local_get(la);
                self.code.extend_from_slice(&[0x28, 0x02, 0x00]);
                self.local_get(lb);
                self.code.extend_from_slice(&[0x28, 0x02, 0x00]);
                self.code.push(0x49);
                self.code.push(0x1b);
                self.local_set(self.tmp_i32_a);
                self.local_get(dst_loc);
                self.local_get(self.tmp_i32_a);
                self.code.extend_from_slice(&[0x36, 0x02, 0x00]);
                self.i32_const(0);
                self.local_set(self.tmp_i32_b);
                self.code.extend_from_slice(&[0x02, 0x40, 0x03, 0x40]);
                self.local_get(self.tmp_i32_b);
                self.local_get(self.tmp_i32_a);
                self.code.push(0x4f);
                self.code.extend_from_slice(&[0x0d, 0x01]);
                self.local_get(la);
                self.local_get(self.tmp_i32_b);
                self.i32_const(8);
                self.code.push(0x6c);
                self.code.push(0x6a);
                self.code.extend_from_slice(&[0x29, 0x03, 0x08]);
                self.local_set(self.tmp_i64_a);
                self.local_get(lb);
                self.local_get(self.tmp_i32_b);
                self.i32_const(8);
                self.code.push(0x6c);
                self.code.push(0x6a);
                self.code.extend_from_slice(&[0x29, 0x03, 0x08]);
                self.local_set(self.tmp_i64_b);
                if is_int {
                    match bop {
                        BinOp::Add => {
                            self.local_get(self.tmp_i64_b);
                            self.i64_const(0);
                            self.code.push(0x55);
                            self.local_get(self.tmp_i64_a);
                            self.i64_const(i64::MAX);
                            self.local_get(self.tmp_i64_b);
                            self.code.push(0x7d);
                            self.code.push(0x55);
                            self.code.push(0x71);
                            self.local_get(self.tmp_i64_b);
                            self.i64_const(0);
                            self.code.push(0x53);
                            self.local_get(self.tmp_i64_a);
                            self.i64_const(i64::MIN);
                            self.local_get(self.tmp_i64_b);
                            self.code.push(0x7d);
                            self.code.push(0x53);
                            self.code.push(0x71);
                            self.code.push(0x72);
                            self.code.extend_from_slice(&[0x04, 0x40]);
                            self.emit_fault_return(FAULT_OVERFLOW)?;
                            self.code.push(0x0b);
                        }
                        BinOp::Sub => {
                            self.local_get(self.tmp_i64_b);
                            self.i64_const(0);
                            self.code.push(0x53);
                            self.local_get(self.tmp_i64_a);
                            self.i64_const(i64::MAX);
                            self.local_get(self.tmp_i64_b);
                            self.code.push(0x7c);
                            self.code.push(0x55);
                            self.code.push(0x71);
                            self.local_get(self.tmp_i64_b);
                            self.i64_const(0);
                            self.code.push(0x55);
                            self.local_get(self.tmp_i64_a);
                            self.i64_const(i64::MIN);
                            self.local_get(self.tmp_i64_b);
                            self.code.push(0x7c);
                            self.code.push(0x53);
                            self.code.push(0x71);
                            self.code.push(0x72);
                            self.code.extend_from_slice(&[0x04, 0x40]);
                            self.emit_fault_return(FAULT_OVERFLOW)?;
                            self.code.push(0x0b);
                        }
                        BinOp::Mul => {
                            self.local_get(self.tmp_i64_b);
                            self.i64_const(0);
                            self.code.push(0x52);
                            self.code.extend_from_slice(&[0x04, 0x40]);
                            self.local_get(self.tmp_i64_a);
                            self.i64_const(i64::MIN);
                            self.code.push(0x51);
                            self.local_get(self.tmp_i64_b);
                            self.i64_const(-1);
                            self.code.push(0x51);
                            self.code.push(0x71);
                            self.code.extend_from_slice(&[0x04, 0x40]);
                            self.emit_fault_return(FAULT_OVERFLOW)?;
                            self.code.push(0x0b);
                            self.local_get(self.tmp_i64_a);
                            self.local_get(self.tmp_i64_b);
                            self.code.push(0x7e);
                            self.local_get(self.tmp_i64_b);
                            self.code.push(0x7f);
                            self.local_get(self.tmp_i64_a);
                            self.code.push(0x52);
                            self.code.extend_from_slice(&[0x04, 0x40]);
                            self.emit_fault_return(FAULT_OVERFLOW)?;
                            self.code.push(0x0b);
                            self.code.push(0x0b);
                        }
                        BinOp::Div | BinOp::Rem => {
                            // b == 0 -> FAULT_DIV_ZERO
                            self.local_get(self.tmp_i64_b);
                            self.code.push(0x50); // i64.eqz
                            self.code.extend_from_slice(&[0x04, 0x40]);
                            self.emit_fault_return(FAULT_DIV_ZERO)?;
                            self.code.push(0x0b);
                            // a == MIN && b == -1 -> FAULT_OVERFLOW
                            self.local_get(self.tmp_i64_a);
                            self.i64_const(i64::MIN);
                            self.code.push(0x51);
                            self.local_get(self.tmp_i64_b);
                            self.i64_const(-1);
                            self.code.push(0x51);
                            self.code.push(0x71);
                            self.code.extend_from_slice(&[0x04, 0x40]);
                            self.emit_fault_return(FAULT_OVERFLOW)?;
                            self.code.push(0x0b);
                        }
                        _ => unreachable!(),
                    }
                } else {
                    match bop {
                        BinOp::Add => {
                            self.local_get(self.tmp_i64_a);
                            self.local_get(self.tmp_i64_b);
                            self.code.push(0x7c);
                            self.local_get(self.tmp_i64_a);
                            self.code.push(0x54);
                            self.code.extend_from_slice(&[0x04, 0x40]);
                            self.emit_fault_return(FAULT_OVERFLOW)?;
                            self.code.push(0x0b);
                        }
                        BinOp::Sub => {
                            self.local_get(self.tmp_i64_a);
                            self.local_get(self.tmp_i64_b);
                            self.code.push(0x54);
                            self.code.extend_from_slice(&[0x04, 0x40]);
                            self.emit_fault_return(FAULT_OVERFLOW)?;
                            self.code.push(0x0b);
                        }
                        BinOp::Mul => {
                            self.local_get(self.tmp_i64_b);
                            self.i64_const(0);
                            self.code.push(0x52);
                            self.code.extend_from_slice(&[0x04, 0x40]);
                            self.local_get(self.tmp_i64_a);
                            self.local_get(self.tmp_i64_b);
                            self.code.push(0x7e);
                            self.local_get(self.tmp_i64_b);
                            self.code.push(0x80);
                            self.local_get(self.tmp_i64_a);
                            self.code.push(0x52);
                            self.code.extend_from_slice(&[0x04, 0x40]);
                            self.emit_fault_return(FAULT_OVERFLOW)?;
                            self.code.push(0x0b);
                            self.code.push(0x0b);
                        }
                        BinOp::Div | BinOp::Rem => {
                            self.local_get(self.tmp_i64_b);
                            self.code.push(0x50); // i64.eqz
                            self.code.extend_from_slice(&[0x04, 0x40]);
                            self.emit_fault_return(FAULT_DIV_ZERO)?;
                            self.code.push(0x0b);
                        }
                        _ => unreachable!(),
                    }
                }
                self.local_get(dst_loc);
                self.local_get(self.tmp_i32_b);
                self.i32_const(8);
                self.code.push(0x6c);
                self.code.push(0x6a);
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
                self.local_get(self.tmp_i32_b);
                self.i32_const(1);
                self.code.push(0x6a);
                self.local_set(self.tmp_i32_b);
                self.code.extend_from_slice(&[0x0c, 0x00]);
                self.code.extend_from_slice(&[0x0b, 0x0b]);
                Ok(())
            }
            other => Err(format!(
                "direct WASM unsupported binary op `{bop:?}` on `Vec {other}`"
            )),
        }
    }

    fn emit_vec_eq(
        &mut self,
        d: Reg,
        invert: bool,
        la: u32,
        lb: u32,
        elem: &Ty,
    ) -> Result<(), String> {
        let stride: i32 = match elem {
            Ty::Int | Ty::Nat | Ty::F64 => 8,
            Ty::F32 | Ty::Bool => 4,
            other => return Err(format!("direct WASM unsupported `Vec {other}` equality")),
        };
        let dst_loc = self.reg_local[d as usize];
        // Default result = true (1); break out with 0 on length or element mismatch.
        self.i32_const(1);
        self.local_set(dst_loc);
        // block $done {
        self.code.extend_from_slice(&[0x02, 0x40]);
        // if len_a != len_b { dst = 0; br $done }
        self.local_get(la);
        self.code.extend_from_slice(&[0x28, 0x02, 0x00]);
        self.local_tee(self.tmp_i32_a);
        self.local_get(lb);
        self.code.extend_from_slice(&[0x28, 0x02, 0x00]);
        self.code.push(0x47); // i32.ne
        self.code.extend_from_slice(&[0x04, 0x40]);
        self.i32_const(0);
        self.local_set(dst_loc);
        self.code.extend_from_slice(&[0x0c, 0x01]); // br $done
        self.code.push(0x0b);
        // loop i = 0..len
        self.i32_const(0);
        self.local_set(self.tmp_i32_b);
        self.code.extend_from_slice(&[0x03, 0x40]);
        self.local_get(self.tmp_i32_b);
        self.local_get(self.tmp_i32_a);
        self.code.push(0x4f); // i32.ge_u
        self.code.extend_from_slice(&[0x0d, 0x01]); // br_if $done
                                                    // load a[i], b[i]
        self.local_get(la);
        self.local_get(self.tmp_i32_b);
        self.i32_const(stride);
        self.code.push(0x6c);
        self.code.push(0x6a);
        match elem {
            Ty::Int | Ty::Nat => self.code.extend_from_slice(&[0x29, 0x03, 0x08]),
            Ty::F64 => self.code.extend_from_slice(&[0x2b, 0x03, 0x08]),
            Ty::F32 => self.code.extend_from_slice(&[0x2a, 0x02, 0x08]),
            Ty::Bool => self.code.extend_from_slice(&[0x28, 0x02, 0x08]),
            _ => unreachable!(),
        }
        self.local_get(lb);
        self.local_get(self.tmp_i32_b);
        self.i32_const(stride);
        self.code.push(0x6c);
        self.code.push(0x6a);
        match elem {
            Ty::Int | Ty::Nat => {
                self.code.extend_from_slice(&[0x29, 0x03, 0x08]);
                self.code.push(0x52); // i64.ne
            }
            Ty::F64 => {
                self.code.extend_from_slice(&[0x2b, 0x03, 0x08]);
                self.code.push(0x62); // f64.ne
            }
            Ty::F32 => {
                self.code.extend_from_slice(&[0x2a, 0x02, 0x08]);
                self.code.push(0x5c); // f32.ne
            }
            Ty::Bool => {
                self.code.extend_from_slice(&[0x28, 0x02, 0x08]);
                self.code.push(0x47); // i32.ne
            }
            _ => unreachable!(),
        }
        self.code.extend_from_slice(&[0x04, 0x40]);
        self.i32_const(0);
        self.local_set(dst_loc);
        self.code.extend_from_slice(&[0x0c, 0x02]); // br $done
        self.code.push(0x0b);
        self.local_get(self.tmp_i32_b);
        self.i32_const(1);
        self.code.push(0x6a);
        self.local_set(self.tmp_i32_b);
        self.code.extend_from_slice(&[0x0c, 0x00]); // br loop
        self.code.extend_from_slice(&[0x0b, 0x0b]); // end loop, end $done
        if invert {
            self.local_get(dst_loc);
            self.code.push(0x45); // i32.eqz
            self.local_set(dst_loc);
        }
        Ok(())
    }

    pub(super) fn emit_vec_map(&mut self, d: Reg, args: &[Reg]) -> Result<(), String> {
        let prim_ref = self.prim_refs.get(&args[0]).cloned();
        let closure = self.closures.get(&args[0]).cloned();
        let fn_ref = self.fn_refs.get(&args[0]).cloned();
        let in_elem = match &self.f.regs[args[1] as usize] {
            Ty::Vec(e, _) => e.as_ref().clone(),
            other => return Err(format!("direct WASM `map` non-Vec input `{other}`")),
        };
        let out_elem = match &self.f.regs[d as usize] {
            Ty::Vec(e, _) => e.as_ref().clone(),
            other => return Err(format!("direct WASM `map` non-Vec output `{other}`")),
        };
        let in_esz = elem_size(&in_elem)?;
        let out_esz = elem_size(&out_elem)?;
        let xs_loc = self.reg_local[args[1] as usize];
        let dst_loc = self.reg_local[d as usize];
        // alloc header (8) + len * out_esz
        self.local_get(xs_loc);
        self.code.extend_from_slice(&[0x28, 0x02, 0x00]);
        self.i32_const(out_esz);
        self.code.push(0x6c);
        self.i32_const(8);
        self.code.push(0x6a);
        self.local_set(self.tmp_i32_b);
        self.emit_alloc()?;
        self.local_get(self.tmp_i32_a);
        self.local_set(dst_loc);
        self.local_get(xs_loc);
        self.code.extend_from_slice(&[0x28, 0x02, 0x00]);
        self.local_set(self.tmp_i32_a);
        self.local_get(dst_loc);
        self.local_get(self.tmp_i32_a);
        self.code.extend_from_slice(&[0x36, 0x02, 0x00]);
        // loop i = 0..len
        self.i32_const(0);
        self.local_set(self.tmp_i32_b);
        self.code.extend_from_slice(&[0x02, 0x40, 0x03, 0x40]);
        self.local_get(self.tmp_i32_b);
        self.local_get(self.tmp_i32_a);
        self.code.push(0x4f);
        self.code.extend_from_slice(&[0x0d, 0x01]);
        // push dst_addr = dst + i * out_esz
        self.local_get(dst_loc);
        self.local_get(self.tmp_i32_b);
        self.i32_const(out_esz);
        self.code.push(0x6c);
        self.code.push(0x6a);
        // If closure, push captured args first
        if let Some((_, ref caps)) = closure {
            for c in caps {
                self.local_get(self.reg_local[*c as usize]);
            }
        }
        // load xs[i]
        self.local_get(xs_loc);
        self.local_get(self.tmp_i32_b);
        self.i32_const(in_esz);
        self.code.push(0x6c);
        self.code.push(0x6a);
        match in_elem {
            Ty::Int | Ty::Nat | Ty::Fin(_) => self.code.extend_from_slice(&[0x29, 0x03, 0x08]),
            Ty::F64 => self.code.extend_from_slice(&[0x2b, 0x03, 0x08]),
            Ty::F32 => self.code.extend_from_slice(&[0x2a, 0x02, 0x08]),
            Ty::Bool | Ty::Tuple(_) | Ty::Named(_, _) | Ty::Vec(..) | Ty::Fn(..) => {
                self.code.extend_from_slice(&[0x28, 0x02, 0x08])
            }
            other => return Err(format!("direct WASM `map` unsupported input `{other}`")),
        }
        if let Some(ref pname) = prim_ref {
            self.emit_prim_unary_op(pname)?;
        } else if let Some((ref name, _)) = closure {
            let callee_idx = self.fn_index[name.as_str()];
            self.code.push(0x10);
            uleb(&mut self.code, u64::from(callee_idx));
        } else if let Some(ref name) = fn_ref {
            let callee_idx = *self
                .fn_index
                .get(name.as_str())
                .ok_or_else(|| format!("direct WASM `map` unknown function `{name}`"))?;
            self.code.push(0x10);
            uleb(&mut self.code, u64::from(callee_idx));
        } else {
            let in_wty = wasm_ty_in(&in_elem, self.types, &mut Vec::new())?;
            let out_wty = wasm_ty_in(&out_elem, self.types, &mut Vec::new())?;
            let tidx = self.intern_type_sig(vec![in_wty], out_wty);
            self.local_get(self.reg_local[args[0] as usize]);
            self.code.push(0x11);
            uleb(&mut self.code, u64::from(tidx));
            self.code.push(0x00);
        }
        // Store result before checking fault (dst_addr is on stack)
        match out_elem {
            Ty::Int | Ty::Nat | Ty::Fin(_) => self.code.extend_from_slice(&[0x37, 0x03, 0x08]),
            Ty::F64 => self.code.extend_from_slice(&[0x39, 0x03, 0x08]),
            Ty::F32 => self.code.extend_from_slice(&[0x38, 0x02, 0x08]),
            Ty::Bool | Ty::Tuple(_) | Ty::Named(_, _) | Ty::Vec(..) | Ty::Fn(..) => {
                self.code.extend_from_slice(&[0x36, 0x02, 0x08])
            }
            other => return Err(format!("direct WASM `map` unsupported output `{other}`")),
        }
        // Propagate fault immediately if callee faulted
        self.global_get(G_FAULT);
        self.code.extend_from_slice(&[0x04, 0x40]);
        self.global_get(G_DEPTH);
        self.i32_const(1);
        self.code.push(0x6b);
        self.global_set(G_DEPTH);
        self.emit_default_ret()?;
        self.code.push(0x0f);
        self.code.push(0x0b);
        // i += 1; br 0
        self.local_get(self.tmp_i32_b);
        self.i32_const(1);
        self.code.push(0x6a);
        self.local_set(self.tmp_i32_b);
        self.code.extend_from_slice(&[0x0c, 0x00]);
        self.code.extend_from_slice(&[0x0b, 0x0b]);
        Ok(())
    }

    pub(super) fn emit_vec_fold(&mut self, d: Reg, args: &[Reg]) -> Result<(), String> {
        let closure = self.closures.get(&args[0]).cloned();
        let fn_ref = self.fn_refs.get(&args[0]).cloned();
        let in_elem = match &self.f.regs[args[2] as usize] {
            Ty::Vec(e, _) => e.as_ref().clone(),
            other => return Err(format!("direct WASM `fold` non-Vec input `{other}`")),
        };
        let in_esz = elem_size(&in_elem)?;
        let init_loc = self.reg_local[args[1] as usize];
        let xs_loc = self.reg_local[args[2] as usize];
        let dst_loc = self.reg_local[d as usize];
        // dst = init
        self.local_get(init_loc);
        self.local_set(dst_loc);
        // tmp_i32_a = len, tmp_i32_b = 0
        self.local_get(xs_loc);
        self.code.extend_from_slice(&[0x28, 0x02, 0x00]);
        self.local_set(self.tmp_i32_a);
        self.i32_const(0);
        self.local_set(self.tmp_i32_b);
        // loop i = 0..len
        self.code.extend_from_slice(&[0x02, 0x40, 0x03, 0x40]);
        self.local_get(self.tmp_i32_b);
        self.local_get(self.tmp_i32_a);
        self.code.push(0x4f);
        self.code.extend_from_slice(&[0x0d, 0x01]);
        // If closure, push captured args first
        if let Some((_, ref caps)) = closure {
            for c in caps {
                self.local_get(self.reg_local[*c as usize]);
            }
        }
        // call callee(dst, xs[i])
        self.local_get(dst_loc);
        self.local_get(xs_loc);
        self.local_get(self.tmp_i32_b);
        self.i32_const(in_esz);
        self.code.push(0x6c);
        self.code.push(0x6a);
        match in_elem {
            Ty::Int | Ty::Nat | Ty::Fin(_) => self.code.extend_from_slice(&[0x29, 0x03, 0x08]),
            Ty::F64 => self.code.extend_from_slice(&[0x2b, 0x03, 0x08]),
            Ty::F32 => self.code.extend_from_slice(&[0x2a, 0x02, 0x08]),
            Ty::Bool | Ty::Tuple(_) | Ty::Named(_, _) | Ty::Vec(..) | Ty::Fn(..) => {
                self.code.extend_from_slice(&[0x28, 0x02, 0x08])
            }
            other => return Err(format!("direct WASM `fold` unsupported input `{other}`")),
        }
        if let Some((ref name, _)) = closure {
            let callee_idx = self.fn_index[name.as_str()];
            self.code.push(0x10);
            uleb(&mut self.code, u64::from(callee_idx));
        } else if let Some(ref name) = fn_ref {
            let callee_idx = *self
                .fn_index
                .get(name.as_str())
                .ok_or_else(|| format!("direct WASM `fold` unknown function `{name}`"))?;
            self.code.push(0x10);
            uleb(&mut self.code, u64::from(callee_idx));
        } else {
            let acc_wty = wasm_ty_in(&self.f.regs[d as usize], self.types, &mut Vec::new())?;
            let in_wty = wasm_ty_in(&in_elem, self.types, &mut Vec::new())?;
            let tidx = self.intern_type_sig(vec![acc_wty, in_wty], acc_wty);
            self.local_get(self.reg_local[args[0] as usize]);
            self.code.push(0x11);
            uleb(&mut self.code, u64::from(tidx));
            self.code.push(0x00);
        }
        self.local_set(dst_loc);
        // Propagate fault immediately if callee faulted
        self.global_get(G_FAULT);
        self.code.extend_from_slice(&[0x04, 0x40]);
        self.global_get(G_DEPTH);
        self.i32_const(1);
        self.code.push(0x6b);
        self.global_set(G_DEPTH);
        self.emit_default_ret()?;
        self.code.push(0x0f);
        self.code.push(0x0b);
        // i += 1; br 0
        self.local_get(self.tmp_i32_b);
        self.i32_const(1);
        self.code.push(0x6a);
        self.local_set(self.tmp_i32_b);
        self.code.extend_from_slice(&[0x0c, 0x00]);
        self.code.extend_from_slice(&[0x0b, 0x0b]);
        Ok(())
    }

    /// Mark a Vec pointer as shared (offset +4 = 1) so future SetIndex performs COW.
    pub(super) fn emit_mark_vec_shared(&mut self, r: Reg) {
        if matches!(self.f.regs[r as usize], Ty::Vec(..)) && self.aliased_vecs.contains(&r) {
            self.local_get(self.reg_local[r as usize]);
            self.code.extend_from_slice(&[0x04, 0x40]); // if ptr != 0
            self.local_get(self.reg_local[r as usize]);
            self.i32_const(1);
            self.code.extend_from_slice(&[0x36, 0x02, 0x04]); // i32.store offset=4
            self.code.push(0x0b);
        }
    }

    /// Value-semantics `Op::SetIndex(d, a, i, v)` with O(1) in-place fast path when
    /// `d == a` and `shared_flag (offset +4) == 0`, and a compact 4-byte `call __ruchy_cow_vec`
    /// slow path otherwise.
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
        let a_loc = self.reg_local[a as usize];
        let d_loc = self.reg_local[d as usize];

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
            // Bounds check: idx < 0 || idx >= len -> FAULT_INDEX
            self.local_get(self.reg_local[i as usize]);
            self.local_tee(self.tmp_i64_a);
            self.i64_const(0);
            self.code.push(0x53); // i64.lt_s
            self.local_get(self.tmp_i64_a);
            self.local_get(a_loc);
            self.code.extend_from_slice(&[0x28, 0x02, 0x00]); // i32.load len
            self.code.push(0xad); // i64.extend_i32_u
            self.code.push(0x59); // i64.ge_u
            self.code.push(0x72); // i32.or
            self.code.extend_from_slice(&[0x04, 0x40]);
            self.emit_fault_return(FAULT_INDEX)?;
            self.code.push(0x0b);
        }

        // Only emit COW call when `d != a` or `a` may be aliased; uniquely-owned locals mutate in place!
        if d != a || self.aliased_vecs.contains(&a) {
            *self.used_cow = true;
            self.local_get(a_loc);
            self.i32_const(esz);
            self.i32_const(if d != a { 1 } else { 0 });
            self.code.push(0x10); // call __ruchy_cow_vec
            let cidx = self.helper_idx(super::HelperKind::Cow);
            uleb(&mut self.code, u64::from(cidx));
            self.local_set(d_loc);
            // Propagate FAULT_MEMORY if __ruchy_cow_vec faulted
            self.global_get(G_FAULT);
            self.code.extend_from_slice(&[0x04, 0x40]);
            self.global_get(G_DEPTH);
            self.i32_const(1);
            self.code.push(0x6b);
            self.global_set(G_DEPTH);
            self.emit_default_ret()?;
            self.code.push(0x0f);
            self.code.push(0x0b);
        }

        // Write element v at d_loc + 8 + idx * esz
        if let Some(off) = known_in_bounds {
            self.local_get(d_loc);
            self.i32_const(off);
            self.code.push(0x6a);
        } else {
            self.local_get(d_loc);
            self.i32_const(8);
            self.code.push(0x6a);
            self.local_get(self.tmp_i64_a);
            self.code.push(0xa7); // i32.wrap_i64
            self.i32_const(esz);
            self.code.push(0x6c);
            self.code.push(0x6a);
        }
        self.local_get(self.reg_local[v as usize]);
        match elem {
            Ty::F64 => self.code.extend_from_slice(&[0x39, 0x03, 0x00]),
            Ty::F32 => self.code.extend_from_slice(&[0x38, 0x02, 0x00]),
            Ty::Int | Ty::Nat | Ty::Fin(_) => self.code.extend_from_slice(&[0x37, 0x03, 0x00]),
            Ty::Bool | Ty::Tuple(_) | Ty::Named(_, _) | Ty::Vec(..) | Ty::Fn(..) => {
                self.code.extend_from_slice(&[0x36, 0x02, 0x00])
            }
            _ => unreachable!(),
        }
        Ok(())
    }
}

/// Build the compact shared WASM helper `__ruchy_cow_vec(ptr: i32, esz: i32, force: i32) -> i32`.
/// Returns `ptr` unchanged if `force == 0 && shared_flag (ptr+4) == 0`; otherwise allocates a
/// fresh linear-memory copy with `shared_flag = 0` (setting `G_FAULT = FAULT_MEMORY` on OOM).
pub(super) fn build_cow_helper_body() -> Vec<u8> {
    use super::{sleb, FAULT_MEMORY, G_HEAP, I32, MAX_MEM_BYTES};
    // Params: 0 = ptr, 1 = esz, 2 = force
    // Locals: 3 = total_bytes (i32), 4 = new_ptr (i32), 5 = end_ptr (i32)
    let mut code = Vec::new();
    // Fast path: if force == 0 && i32.load(ptr + 4) == 0 -> return ptr
    code.extend_from_slice(&[0x20, 0x02, 0x45]); // local.get force; i32.eqz
    code.extend_from_slice(&[0x20, 0x00, 0x28, 0x02, 0x04, 0x45]); // i32.load(ptr+4) == 0
    code.push(0x71); // i32.and
    code.extend_from_slice(&[0x04, 0x40, 0x20, 0x00, 0x0f, 0x0b]); // if -> return ptr

    // total_bytes (local 3) = (i32.load(ptr) * esz + 8 + 7) & !7 (8-byte aligned)
    code.extend_from_slice(&[0x20, 0x00, 0x28, 0x02, 0x00]); // len
    code.extend_from_slice(&[0x20, 0x01, 0x6c]); // * esz
    code.extend_from_slice(&[0x41, 0x08, 0x6a]); // + 8
    code.extend_from_slice(&[0x21, 0x03]); // local.set 3 (exact byte len, multiple of 4)

    // new_ptr (local 4) = G_HEAP; end_ptr (local 5) = new_ptr + ((total_bytes + 7) & !7)
    code.extend_from_slice(&[0x23]);
    uleb(&mut code, u64::from(G_HEAP));
    code.extend_from_slice(&[0x22, 0x04]); // local.tee 4
    code.extend_from_slice(&[0x20, 0x03, 0x41, 0x07, 0x6a, 0x41, 0x78, 0x71]); // (total+7) & -8
    code.push(0x6a); // + new_ptr
    code.extend_from_slice(&[0x22, 0x05]); // local.tee 5

    // Check end_ptr > MAX_MEM_BYTES (or < new_ptr overflow) -> FAULT_MEMORY
    code.push(0x41);
    sleb(&mut code, i64::from(MAX_MEM_BYTES));
    code.push(0x4b); // i32.gt_u
    code.extend_from_slice(&[0x04, 0x40]);
    code.push(0x41);
    sleb(&mut code, i64::from(FAULT_MEMORY));
    code.push(0x24);
    uleb(&mut code, u64::from(G_FAULT));
    code.extend_from_slice(&[0x41, 0x00, 0x0f, 0x0b]); // return 0

    // Grow memory if end_ptr > memory.size * 65536
    code.extend_from_slice(&[0x20, 0x05]); // end_ptr
    code.extend_from_slice(&[0x3f, 0x00]); // memory.size
    code.push(0x41);
    sleb(&mut code, 16);
    code.push(0x74); // i32.shl (* 65536)
    code.push(0x4b); // i32.gt_u
    code.extend_from_slice(&[0x04, 0x40]);
    code.extend_from_slice(&[0x20, 0x05]);
    code.push(0x41);
    sleb(&mut code, 65535);
    code.push(0x6a);
    code.push(0x41);
    sleb(&mut code, 16);
    code.push(0x76); // i32.shr_u (needed pages)
    code.extend_from_slice(&[0x3f, 0x00, 0x6b]); // - current pages
    code.extend_from_slice(&[0x40, 0x00]); // memory.grow
    code.push(0x41);
    sleb(&mut code, -1);
    code.push(0x46); // == -1?
    code.extend_from_slice(&[0x04, 0x40]);
    code.push(0x41);
    sleb(&mut code, i64::from(FAULT_MEMORY));
    code.push(0x24);
    uleb(&mut code, u64::from(G_FAULT));
    code.extend_from_slice(&[0x41, 0x00, 0x0f, 0x0b, 0x0b]);

    // Update G_HEAP = end_ptr
    code.extend_from_slice(&[0x20, 0x05, 0x24]);
    uleb(&mut code, u64::from(G_HEAP));

    // Copy loop: while total_bytes (local 3) > 0: total_bytes -= 4; new_ptr[total] = ptr[total]
    code.extend_from_slice(&[0x02, 0x40, 0x03, 0x40]);
    code.extend_from_slice(&[0x20, 0x03, 0x45, 0x0d, 0x01]);
    code.extend_from_slice(&[0x20, 0x03, 0x41, 0x04, 0x6b, 0x22, 0x03]);
    code.extend_from_slice(&[0x20, 0x04, 0x6a]); // new_ptr + off
    code.extend_from_slice(&[0x20, 0x00, 0x20, 0x03, 0x6a, 0x28, 0x02, 0x00]); // load
    code.extend_from_slice(&[0x36, 0x02, 0x00]); // store
    code.extend_from_slice(&[0x0c, 0x00, 0x0b, 0x0b]);

    // Clear shared_flag at new_ptr + 4 and return new_ptr
    code.extend_from_slice(&[0x20, 0x04, 0x41, 0x00, 0x36, 0x02, 0x04]);
    code.extend_from_slice(&[0x20, 0x04, 0x0b]); // return new_ptr; end

    let mut body = Vec::new();
    uleb(&mut body, 1); // 1 local decl group
    uleb(&mut body, 3); // 3 locals of I32
    body.push(I32);
    body.extend_from_slice(&code);
    body
}
