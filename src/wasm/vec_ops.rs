//! Direct-WASM vector elementwise codegen (`+`, `-`, `*`, `/`, unary `-v`)
//! extracted from `src/wasm/emit.rs` to keep every source module compact.

use super::{FnEmit, FAULT_OVERFLOW};
use crate::ast::BinOp;
use crate::ir::Reg;
use crate::types::Ty;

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
                if !matches!(bop, BinOp::Add | BinOp::Sub | BinOp::Mul) {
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
                self.code.push(match bop {
                    BinOp::Add => 0x7c,
                    BinOp::Sub => 0x7d,
                    BinOp::Mul => 0x7e,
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
}
