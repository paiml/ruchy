//! Direct-WASM binary arithmetic & comparison codegen (with checked `Int`/`Nat`
//! overflow matching the interpreter specification), extracted from `src/wasm/emit.rs`.

use super::{sleb, FnEmit, FAULT_DIV_ZERO, FAULT_OVERFLOW};
use crate::ast::BinOp;
use crate::ir::Reg;
use crate::types::Ty;

impl FnEmit<'_> {
    fn emit_float_bin(
        &mut self,
        bop: BinOp,
        d: Reg,
        a: Reg,
        b: Reg,
        f64_mode: bool,
    ) -> Result<(), String> {
        let (la, lb, ld) = (
            self.reg_local[a as usize],
            self.reg_local[b as usize],
            self.reg_local[d as usize],
        );
        if f64_mode {
            if let Some(r) = self.consts.fold_f64_bin(bop, a, b) {
                self.f64_const(r);
                self.local_set(ld);
                return Ok(());
            }
        } else if let Some(r) = self.consts.fold_f32_bin(bop, a, b) {
            self.f32_const(r);
            self.local_set(ld);
            return Ok(());
        }
        let (fa, fb) = if f64_mode {
            (
                self.consts.f64s.get(&a).copied(),
                self.consts.f64s.get(&b).copied(),
            )
        } else {
            (
                self.consts.f32s.get(&a).map(|&v| f64::from(v)),
                self.consts.f32s.get(&b).map(|&v| f64::from(v)),
            )
        };
        let (add, sub, mul, div, neg, trunc) = if f64_mode {
            (0xa0u8, 0xa1, 0xa2, 0xa3, 0x9a, 0x9d)
        } else {
            (0x92u8, 0x93, 0x94, 0x95, 0x8c, 0x8f)
        };
        let canon = |e: &mut Self| {
            if f64_mode {
                e.emit_canon_f64();
            } else {
                e.emit_canon_f32();
            }
        };
        match bop {
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div => {
                if (bop == BinOp::Mul || bop == BinOp::Div) && fb == Some(1.0) {
                    self.local_get(la);
                } else if bop == BinOp::Mul && fa == Some(1.0) {
                    self.local_get(lb);
                } else if bop == BinOp::Mul && fb == Some(-1.0) {
                    self.local_get(la);
                    self.code.push(neg);
                    canon(self);
                } else if bop == BinOp::Mul && fa == Some(-1.0) {
                    self.local_get(lb);
                    self.code.push(neg);
                    canon(self);
                } else {
                    self.local_get(la);
                    self.local_get(lb);
                    self.code.push(match bop {
                        BinOp::Add => add,
                        BinOp::Sub => sub,
                        BinOp::Mul => mul,
                        BinOp::Div => div,
                        _ => unreachable!(),
                    });
                    canon(self);
                }
            }
            BinOp::Rem => {
                self.local_get(la);
                self.local_get(la);
                self.local_get(lb);
                self.code.extend_from_slice(&[div, trunc]);
                self.local_get(lb);
                self.code.extend_from_slice(&[mul, sub]);
                canon(self);
            }
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                self.local_get(la);
                self.local_get(lb);
                let ops = if f64_mode {
                    [0x61u8, 0x62, 0x63, 0x65, 0x64, 0x66]
                } else {
                    [0x5b, 0x5c, 0x5d, 0x5f, 0x5e, 0x60]
                };
                self.code.push(match bop {
                    BinOp::Eq => ops[0],
                    BinOp::Ne => ops[1],
                    BinOp::Lt => ops[2],
                    BinOp::Le => ops[3],
                    BinOp::Gt => ops[4],
                    BinOp::Ge => ops[5],
                    _ => unreachable!(),
                });
            }
            _ => return Err(format!("direct WASM unsupported float op `{bop:?}`")),
        }
        self.local_set(ld);
        Ok(())
    }

    pub(super) fn emit_bin(&mut self, d: Reg, bop: BinOp, a: Reg, b: Reg) -> Result<(), String> {
        let ta = self.f.regs[a as usize].clone();
        let (la, lb, ld) = (
            self.reg_local[a as usize],
            self.reg_local[b as usize],
            self.reg_local[d as usize],
        );
        let (ka, kb) = (
            self.consts.ints.get(&a).copied(),
            self.consts.ints.get(&b).copied(),
        );
        if let Some(val) = self.consts.fold_int_bin(&ta, bop, a, b) {
            self.i64_const(val);
            self.local_set(ld);
            return Ok(());
        }
        if let Some(bval) = self.consts.fold_cmp_bin(&ta, bop, a, b) {
            self.i32_const(i32::from(bval));
            self.local_set(ld);
            return Ok(());
        }
        match &ta {
            Ty::Int | Ty::Nat | Ty::Fin(_) => {
                let is_int = matches!(ta, Ty::Int);
                match bop {
                    BinOp::Add if kb == Some(0) => {
                        self.local_get(la);
                        self.local_set(ld);
                    }
                    BinOp::Add if ka == Some(0) => {
                        self.local_get(lb);
                        self.local_set(ld);
                    }
                    BinOp::Add => {
                        self.local_get(la);
                        self.local_get(lb);
                        self.code.push(0x7c);
                        self.local_tee(self.tmp_i64_a);
                        if is_int {
                            self.local_get(la);
                            self.code.push(0x85);
                            self.local_get(self.tmp_i64_a);
                            self.local_get(lb);
                            self.code.extend_from_slice(&[0x85, 0x83]);
                            self.i64_const(0);
                            self.code.push(0x53);
                        } else {
                            self.local_get(la);
                            self.code.push(0x54);
                        }
                        self.emit_if_fault(FAULT_OVERFLOW)?;
                        self.local_get(self.tmp_i64_a);
                        self.local_set(ld);
                    }
                    BinOp::Sub if kb == Some(0) => {
                        self.local_get(la);
                        self.local_set(ld);
                    }
                    BinOp::Sub if is_int => {
                        self.local_get(la);
                        self.local_get(lb);
                        self.code.push(0x7d);
                        self.local_set(self.tmp_i64_a);
                        self.local_get(la);
                        self.local_get(lb);
                        self.code.push(0x85);
                        self.local_get(la);
                        self.local_get(self.tmp_i64_a);
                        self.code.extend_from_slice(&[0x85, 0x83]);
                        self.i64_const(0);
                        self.code.push(0x53);
                        self.emit_if_fault(FAULT_OVERFLOW)?;
                        self.local_get(self.tmp_i64_a);
                        self.local_set(ld);
                    }
                    BinOp::Sub => {
                        self.local_get(la);
                        self.local_get(lb);
                        self.code.push(0x54);
                        self.emit_if_fault(FAULT_OVERFLOW)?;
                        self.local_get(la);
                        self.local_get(lb);
                        self.code.push(0x7d);
                        self.local_set(ld);
                    }
                    BinOp::Mul if ka == Some(0) || kb == Some(0) => {
                        self.i64_const(0);
                        self.local_set(ld);
                    }
                    BinOp::Mul if kb == Some(1) => {
                        self.local_get(la);
                        self.local_set(ld);
                    }
                    BinOp::Mul if ka == Some(1) => {
                        self.local_get(lb);
                        self.local_set(ld);
                    }
                    BinOp::Mul => {
                        self.local_get(la);
                        self.local_get(lb);
                        self.code.push(0x7e);
                        self.local_set(self.tmp_i64_a);
                        self.local_get(lb);
                        self.i64_const(0);
                        self.code.extend_from_slice(&[0x52, 0x04, 0x40]);
                        if is_int {
                            self.local_get(la);
                            self.i64_const(i64::MIN);
                            self.code.push(0x51);
                            self.local_get(lb);
                            self.i64_const(-1);
                            self.code.extend_from_slice(&[0x51, 0x71]);
                            self.emit_if_fault(FAULT_OVERFLOW)?;
                        }
                        self.local_get(self.tmp_i64_a);
                        self.local_get(lb);
                        self.code.push(if is_int { 0x7f } else { 0x80 });
                        self.local_get(la);
                        self.code.push(0x52);
                        self.emit_if_fault(FAULT_OVERFLOW)?;
                        self.code.push(0x0b);
                        self.local_get(self.tmp_i64_a);
                        self.local_set(ld);
                    }
                    BinOp::Div | BinOp::Rem => {
                        let ku = kb.map(|k| k as u64);
                        if kb == Some(1) {
                            if bop == BinOp::Div {
                                self.local_get(la);
                            } else {
                                self.i64_const(0);
                            }
                        } else if !is_int && ku.is_some_and(|k| k != 0 && k.is_power_of_two()) {
                            let k = ku.unwrap();
                            self.local_get(la);
                            self.code.push(0x42);
                            if bop == BinOp::Div {
                                sleb(&mut self.code, i64::from(k.trailing_zeros()));
                                self.code.push(0x88);
                            } else {
                                sleb(&mut self.code, (k - 1) as i64);
                                self.code.push(0x83);
                            }
                        } else {
                            if !matches!(kb, Some(k) if k != 0) {
                                self.local_get(lb);
                                self.code.push(0x50);
                                self.emit_if_fault(FAULT_DIV_ZERO)?;
                            }
                            if is_int && !matches!(kb, Some(k) if k != -1) {
                                self.local_get(la);
                                self.i64_const(i64::MIN);
                                self.code.push(0x51);
                                self.local_get(lb);
                                self.i64_const(-1);
                                self.code.extend_from_slice(&[0x51, 0x71]);
                                self.emit_if_fault(FAULT_OVERFLOW)?;
                            }
                            self.local_get(la);
                            self.local_get(lb);
                            self.code.push(match (is_int, bop) {
                                (true, BinOp::Div) => 0x7f,
                                (true, BinOp::Rem) => 0x81,
                                (false, BinOp::Div) => 0x80,
                                (false, BinOp::Rem) => 0x82,
                                _ => unreachable!(),
                            });
                        }
                        self.local_set(ld);
                    }
                    BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                        self.local_get(la);
                        self.local_get(lb);
                        let ops = if is_int {
                            [0x51u8, 0x52, 0x53, 0x57, 0x55, 0x59]
                        } else {
                            [0x51, 0x52, 0x54, 0x58, 0x56, 0x5a]
                        };
                        self.code.push(match bop {
                            BinOp::Eq => ops[0],
                            BinOp::Ne => ops[1],
                            BinOp::Lt => ops[2],
                            BinOp::Le => ops[3],
                            BinOp::Gt => ops[4],
                            BinOp::Ge => ops[5],
                            _ => unreachable!(),
                        });
                        self.local_set(ld);
                    }
                    _ => return Err("unlowered logical op".into()),
                }
            }
            Ty::F64 => self.emit_float_bin(bop, d, a, b, true)?,
            Ty::F32 => self.emit_float_bin(bop, d, a, b, false)?,
            Ty::Bool => {
                self.local_get(la);
                self.local_get(lb);
                self.code.push(match bop {
                    BinOp::Eq => 0x46,
                    BinOp::Ne => 0x47,
                    _ => return Err(format!("direct WASM unsupported Bool op `{bop:?}`")),
                });
                self.local_set(ld);
            }
            Ty::Vec(elem, _) => self.emit_vec_bin(d, bop, la, lb, elem)?,
            Ty::Tuple(_) | Ty::Named(_, _) => match bop {
                BinOp::Eq | BinOp::Ne => self.emit_adt_eq(d, la, lb, &ta, bop == BinOp::Ne)?,
                _ => return Err(format!("direct WASM unsupported binop `{bop:?}` on `{ta}`")),
            },
            other => return Err(format!("direct WASM unsupported binop type `{other}`")),
        }
        Ok(())
    }
}
