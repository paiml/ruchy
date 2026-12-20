//! Direct-WASM binary arithmetic & comparison codegen (with checked `Int`/`Nat`
//! overflow matching the interpreter specification), extracted from `src/wasm/emit.rs`.

use super::{sleb, FnEmit, FAULT_DIV_ZERO, FAULT_OVERFLOW};
use crate::ast::BinOp;
use crate::ir::Reg;
use crate::types::Ty;

impl FnEmit<'_> {
    pub(super) fn emit_bin(&mut self, d: Reg, bop: BinOp, a: Reg, b: Reg) -> Result<(), String> {
        let ta = &self.f.regs[a as usize];
        let la = self.reg_local[a as usize];
        let lb = self.reg_local[b as usize];
        let ld = self.reg_local[d as usize];
        let ka = self.consts.ints.get(&a).copied();
        let kb = self.consts.ints.get(&b).copied();
        if let Some(val) = self.consts.fold_int_bin(ta, bop, a, b) {
            self.code.push(0x42);
            sleb(&mut self.code, val);
            self.local_set(ld);
            return Ok(());
        }
        if let Some(bval) = self.consts.fold_cmp_bin(ta, bop, a, b) {
            self.code.push(0x41);
            sleb(&mut self.code, i64::from(bval));
            self.local_set(ld);
            return Ok(());
        }
        match ta {
            Ty::Int => match bop {
                BinOp::Add => {
                    if kb == Some(0) {
                        self.local_get(la);
                        self.local_set(ld);
                    } else if ka == Some(0) {
                        self.local_get(lb);
                        self.local_set(ld);
                    } else {
                        self.local_get(la);
                        self.local_get(lb);
                        self.code.push(0x7c); // i64.add
                        self.local_tee(self.tmp_i64_a);
                        self.local_get(la);
                        self.code.push(0x85); // i64.xor (res ^ la)
                        self.local_get(self.tmp_i64_a);
                        self.local_get(lb);
                        self.code.push(0x85); // i64.xor (res ^ lb)
                        self.code.push(0x83); // i64.and
                        self.i64_const(0);
                        self.code.push(0x53); // i64.lt_s
                        self.code.extend_from_slice(&[0x04, 0x40]);
                        self.emit_fault_return(FAULT_OVERFLOW)?;
                        self.code.push(0x0b);
                        self.local_get(self.tmp_i64_a);
                        self.local_set(ld);
                    }
                }
                BinOp::Sub => {
                    if kb == Some(0) {
                        self.local_get(la);
                        self.local_set(ld);
                    } else {
                        self.local_get(la);
                        self.local_get(lb);
                        self.code.push(0x7d); // i64.sub
                        self.local_set(self.tmp_i64_a);
                        self.local_get(la);
                        self.local_get(lb);
                        self.code.push(0x85); // i64.xor (la ^ lb)
                        self.local_get(la);
                        self.local_get(self.tmp_i64_a);
                        self.code.push(0x85); // i64.xor (la ^ res)
                        self.code.push(0x83); // i64.and
                        self.i64_const(0);
                        self.code.push(0x53); // i64.lt_s
                        self.code.extend_from_slice(&[0x04, 0x40]);
                        self.emit_fault_return(FAULT_OVERFLOW)?;
                        self.code.push(0x0b);
                        self.local_get(self.tmp_i64_a);
                        self.local_set(ld);
                    }
                }
                BinOp::Mul => {
                    if ka == Some(0) || kb == Some(0) {
                        self.i64_const(0);
                        self.local_set(ld);
                    } else if kb == Some(1) {
                        self.local_get(la);
                        self.local_set(ld);
                    } else if ka == Some(1) {
                        self.local_get(lb);
                        self.local_set(ld);
                    } else {
                        self.local_get(la);
                        self.local_get(lb);
                        self.code.push(0x7e); // i64.mul
                        self.local_set(self.tmp_i64_a);
                        self.local_get(lb);
                        self.i64_const(0);
                        self.code.push(0x52); // i64.ne
                        self.code.extend_from_slice(&[0x04, 0x40]); // if lb != 0
                        self.local_get(la);
                        self.i64_const(i64::MIN);
                        self.code.push(0x51); // i64.eq
                        self.local_get(lb);
                        self.i64_const(-1);
                        self.code.push(0x51); // i64.eq
                        self.code.push(0x71); // i32.and
                        self.code.extend_from_slice(&[0x04, 0x40]);
                        self.emit_fault_return(FAULT_OVERFLOW)?;
                        self.code.push(0x0b);
                        self.local_get(self.tmp_i64_a);
                        self.local_get(lb);
                        self.code.push(0x7f); // i64.div_s
                        self.local_get(la);
                        self.code.push(0x52); // i64.ne
                        self.code.extend_from_slice(&[0x04, 0x40]);
                        self.emit_fault_return(FAULT_OVERFLOW)?;
                        self.code.push(0x0b);
                        self.code.push(0x0b); // end if lb != 0
                        self.local_get(self.tmp_i64_a);
                        self.local_set(ld);
                    }
                }
                BinOp::Div | BinOp::Rem => {
                    if kb == Some(1) {
                        if bop == BinOp::Div {
                            self.local_get(la);
                        } else {
                            self.i64_const(0);
                        }
                        self.local_set(ld);
                    } else {
                        if !matches!(kb, Some(k) if k != 0) {
                            self.local_get(lb);
                            self.code.push(0x50); // i64.eqz
                            self.code.extend_from_slice(&[0x04, 0x40]);
                            self.emit_fault_return(FAULT_DIV_ZERO)?;
                            self.code.push(0x0b);
                        }
                        if !matches!(kb, Some(k) if k != -1) {
                            self.local_get(la);
                            self.i64_const(i64::MIN);
                            self.code.push(0x51); // i64.eq
                            self.local_get(lb);
                            self.i64_const(-1);
                            self.code.push(0x51); // i64.eq
                            self.code.push(0x71); // i32.and
                            self.code.extend_from_slice(&[0x04, 0x40]);
                            self.emit_fault_return(FAULT_OVERFLOW)?;
                            self.code.push(0x0b);
                        }
                        self.local_get(la);
                        self.local_get(lb);
                        self.code.push(if bop == BinOp::Div { 0x7f } else { 0x81 });
                        self.local_set(ld);
                    }
                }
                BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                    self.local_get(la);
                    self.local_get(lb);
                    self.code.push(match bop {
                        BinOp::Eq => 0x51,
                        BinOp::Ne => 0x52,
                        BinOp::Lt => 0x53,
                        BinOp::Le => 0x57,
                        BinOp::Gt => 0x55,
                        BinOp::Ge => 0x59,
                        _ => unreachable!(),
                    });
                    self.local_set(self.reg_local[d as usize]);
                }
                _ => return Err("unlowered logical op".into()),
            },
            Ty::Nat | Ty::Fin(_) => match bop {
                BinOp::Add => {
                    if kb == Some(0) {
                        self.local_get(la);
                        self.local_set(ld);
                    } else if ka == Some(0) {
                        self.local_get(lb);
                        self.local_set(ld);
                    } else {
                        self.local_get(la);
                        self.local_get(lb);
                        self.code.push(0x7c); // i64.add
                        self.local_tee(self.tmp_i64_a);
                        self.local_get(la);
                        self.code.push(0x54); // i64.lt_u (wrapped)
                        self.code.extend_from_slice(&[0x04, 0x40]);
                        self.emit_fault_return(FAULT_OVERFLOW)?;
                        self.code.push(0x0b);
                        self.local_get(self.tmp_i64_a);
                        self.local_set(ld);
                    }
                }
                BinOp::Sub => {
                    if kb == Some(0) {
                        self.local_get(la);
                        self.local_set(ld);
                    } else {
                        self.local_get(la);
                        self.local_get(lb);
                        self.code.push(0x54); // i64.lt_u (underflow)
                        self.code.extend_from_slice(&[0x04, 0x40]);
                        self.emit_fault_return(FAULT_OVERFLOW)?;
                        self.code.push(0x0b);
                        self.local_get(la);
                        self.local_get(lb);
                        self.code.push(0x7d); // i64.sub
                        self.local_set(ld);
                    }
                }
                BinOp::Mul => {
                    if ka == Some(0) || kb == Some(0) {
                        self.i64_const(0);
                        self.local_set(ld);
                    } else if kb == Some(1) {
                        self.local_get(la);
                        self.local_set(ld);
                    } else if ka == Some(1) {
                        self.local_get(lb);
                        self.local_set(ld);
                    } else {
                        self.local_get(la);
                        self.local_get(lb);
                        self.code.push(0x7e); // i64.mul
                        self.local_set(self.tmp_i64_a);
                        self.local_get(lb);
                        self.i64_const(0);
                        self.code.push(0x52); // i64.ne
                        self.code.extend_from_slice(&[0x04, 0x40]);
                        self.local_get(self.tmp_i64_a);
                        self.local_get(lb);
                        self.code.push(0x80); // i64.div_u
                        self.local_get(la);
                        self.code.push(0x52); // i64.ne
                        self.code.extend_from_slice(&[0x04, 0x40]);
                        self.emit_fault_return(FAULT_OVERFLOW)?;
                        self.code.push(0x0b);
                        self.code.push(0x0b);
                        self.local_get(self.tmp_i64_a);
                        self.local_set(ld);
                    }
                }
                BinOp::Div | BinOp::Rem => {
                    let ku = kb.map(|k| k as u64);
                    if ku == Some(1) {
                        if bop == BinOp::Div {
                            self.local_get(la);
                        } else {
                            self.code.push(0x42);
                            sleb(&mut self.code, 0);
                        }
                    } else if let Some(k) = ku.filter(|k| *k != 0 && k.is_power_of_two()) {
                        self.local_get(la);
                        self.code.push(0x42);
                        if bop == BinOp::Div {
                            sleb(&mut self.code, i64::from(k.trailing_zeros()));
                            self.code.push(0x88); // i64.shr_u
                        } else {
                            sleb(&mut self.code, (k - 1) as i64);
                            self.code.push(0x83); // i64.and
                        }
                    } else {
                        if !matches!(ku, Some(k) if k != 0) {
                            self.local_get(lb);
                            self.code.push(0x50);
                            self.code.push(0x04);
                            self.code.push(0x40);
                            self.emit_fault_return(FAULT_DIV_ZERO)?;
                            self.code.push(0x0b);
                        }
                        self.local_get(la);
                        self.local_get(lb);
                        self.code.push(if bop == BinOp::Div { 0x80 } else { 0x82 });
                    }
                    self.local_set(ld);
                }
                BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                    self.local_get(la);
                    self.local_get(lb);
                    self.code.push(match bop {
                        BinOp::Eq => 0x51,
                        BinOp::Ne => 0x52,
                        BinOp::Lt => 0x54,
                        BinOp::Le => 0x58,
                        BinOp::Gt => 0x56,
                        BinOp::Ge => 0x5a,
                        _ => unreachable!(),
                    });
                    self.local_set(self.reg_local[d as usize]);
                }
                _ => return Err("unlowered logical op".into()),
            },
            Ty::F64 => {
                if let Some(r) = self.consts.fold_f64_bin(bop, a, b) {
                    self.f64_const(r);
                    self.local_set(ld);
                    return Ok(());
                }
                match bop {
                    BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div => {
                        let fa = self.consts.f64s.get(&a).copied();
                        let fb = self.consts.f64s.get(&b).copied();
                        if bop == BinOp::Mul && fb == Some(1.0)
                            || bop == BinOp::Div && fb == Some(1.0)
                        {
                            self.local_get(la);
                        } else if bop == BinOp::Mul && fa == Some(1.0) {
                            self.local_get(lb);
                        } else if bop == BinOp::Mul && fb == Some(-1.0) {
                            self.local_get(la);
                            self.code.push(0x9a); // f64.neg
                            self.emit_canon_f64();
                        } else if bop == BinOp::Mul && fa == Some(-1.0) {
                            self.local_get(lb);
                            self.code.push(0x9a); // f64.neg
                            self.emit_canon_f64();
                        } else {
                            self.local_get(la);
                            self.local_get(lb);
                            self.code.push(match bop {
                                BinOp::Add => 0xa0,
                                BinOp::Sub => 0xa1,
                                BinOp::Mul => 0xa2,
                                BinOp::Div => 0xa3,
                                _ => unreachable!(),
                            });
                            self.emit_canon_f64();
                        }
                        self.local_set(self.reg_local[d as usize]);
                    }
                    BinOp::Rem => {
                        // a - trunc(a / b) * b
                        self.local_get(la);
                        self.local_get(la);
                        self.local_get(lb);
                        self.code.push(0xa3); // f64.div
                        self.code.push(0x9d); // f64.trunc
                        self.local_get(lb);
                        self.code.push(0xa2); // f64.mul
                        self.code.push(0xa1); // f64.sub
                        self.emit_canon_f64();
                        self.local_set(self.reg_local[d as usize]);
                    }
                    BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                        self.local_get(la);
                        self.local_get(lb);
                        self.code.push(match bop {
                            BinOp::Eq => 0x61,
                            BinOp::Ne => 0x62,
                            BinOp::Lt => 0x63,
                            BinOp::Le => 0x65,
                            BinOp::Gt => 0x64,
                            BinOp::Ge => 0x66,
                            _ => unreachable!(),
                        });
                        self.local_set(self.reg_local[d as usize]);
                    }
                    _ => return Err(format!("direct WASM unsupported f64 op `{bop:?}`")),
                }
            }
            Ty::F32 => {
                if let Some(r) = self.consts.fold_f32_bin(bop, a, b) {
                    self.f32_const(r);
                    self.local_set(ld);
                    return Ok(());
                }
                match bop {
                    BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div => {
                        let fa = self.consts.f32s.get(&a).copied();
                        let fb = self.consts.f32s.get(&b).copied();
                        if bop == BinOp::Mul && fb == Some(1.0)
                            || bop == BinOp::Div && fb == Some(1.0)
                        {
                            self.local_get(la);
                        } else if bop == BinOp::Mul && fa == Some(1.0) {
                            self.local_get(lb);
                        } else if bop == BinOp::Mul && fb == Some(-1.0) {
                            self.local_get(la);
                            self.code.push(0x8c); // f32.neg
                            self.emit_canon_f32();
                        } else if bop == BinOp::Mul && fa == Some(-1.0) {
                            self.local_get(lb);
                            self.code.push(0x8c); // f32.neg
                            self.emit_canon_f32();
                        } else {
                            self.local_get(la);
                            self.local_get(lb);
                            self.code.push(match bop {
                                BinOp::Add => 0x92,
                                BinOp::Sub => 0x93,
                                BinOp::Mul => 0x94,
                                BinOp::Div => 0x95,
                                _ => unreachable!(),
                            });
                            self.emit_canon_f32();
                        }
                        self.local_set(self.reg_local[d as usize]);
                    }
                    BinOp::Rem => {
                        self.local_get(la);
                        self.local_get(la);
                        self.local_get(lb);
                        self.code.push(0x95); // f32.div
                        self.code.push(0x8f); // f32.trunc
                        self.local_get(lb);
                        self.code.push(0x94); // f32.mul
                        self.code.push(0x93); // f32.sub
                        self.emit_canon_f32();
                        self.local_set(self.reg_local[d as usize]);
                    }
                    BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                        self.local_get(la);
                        self.local_get(lb);
                        self.code.push(match bop {
                            BinOp::Eq => 0x5b,
                            BinOp::Ne => 0x5c,
                            BinOp::Lt => 0x5d,
                            BinOp::Le => 0x5f,
                            BinOp::Gt => 0x5e,
                            BinOp::Ge => 0x60,
                            _ => unreachable!(),
                        });
                        self.local_set(self.reg_local[d as usize]);
                    }
                    _ => return Err(format!("direct WASM unsupported f32 op `{bop:?}`")),
                }
            }
            Ty::Bool => {
                self.local_get(la);
                self.local_get(lb);
                self.code.push(match bop {
                    BinOp::Eq => 0x46,
                    BinOp::Ne => 0x47,
                    _ => return Err(format!("direct WASM unsupported Bool op `{bop:?}`")),
                });
                self.local_set(self.reg_local[d as usize]);
            }
            Ty::Vec(elem, _) => {
                let elem = elem.as_ref().clone();
                self.emit_vec_bin(d, bop, la, lb, &elem)?;
            }
            Ty::Tuple(_) | Ty::Named(_, _) => match bop {
                BinOp::Eq | BinOp::Ne => {
                    self.emit_adt_eq(d, la, lb, ta, bop == BinOp::Ne)?;
                }
                _ => return Err(format!("direct WASM unsupported binop `{bop:?}` on `{ta}`")),
            },
            other => return Err(format!("direct WASM unsupported binop type `{other}`")),
        }
        Ok(())
    }
}
