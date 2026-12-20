//! Direct-WASM primitive codegen (`zeros`, `fill`, `int_to_f64`, `f64_to_f32`,
//! `f32_to_f64`, `nat`, `fin`, `sum`, `map`, `fold`) extracted from `src/wasm/emit.rs`.

use super::{elem_size, uleb, FnEmit, HelperKind, FAULT_INDEX, G_FAULT};
use crate::ir::Reg;
use crate::types::Ty;

impl FnEmit<'_> {
    pub(super) fn emit_prim(&mut self, d: Reg, name: &str, args: &[Reg]) -> Result<(), String> {
        match name {
            "zeros" => {
                // zeros(n : Nat) -> Vec f64
                if self.consts.ints.get(&args[0]) == Some(&0) {
                    self.i32_const(8);
                    self.local_set(self.tmp_i32_b);
                    self.emit_alloc()?;
                    self.local_get(self.tmp_i32_a);
                    self.i32_const(0);
                    self.code.extend_from_slice(&[0x36, 0x02, 0x00]); // len = 0
                    self.local_get(self.tmp_i32_a);
                    self.local_set(self.reg_local[d as usize]);
                    return Ok(());
                }
                if let Some(&n) = self.consts.ints.get(&args[0]) {
                    if (1..=4).contains(&n) {
                        self.i32_const(8 + (n as i32) * 8);
                        self.local_set(self.tmp_i32_b);
                        self.emit_alloc()?;
                        self.local_get(self.tmp_i32_a);
                        self.i32_const(n as i32);
                        self.code.extend_from_slice(&[0x36, 0x02, 0x00]);
                        for k in 0..(n as u8) {
                            self.local_get(self.tmp_i32_a);
                            self.f64_const(0.0);
                            self.code.extend_from_slice(&[0x39, 0x03, 8 + k * 8]);
                        }
                        self.local_get(self.tmp_i32_a);
                        self.local_set(self.reg_local[d as usize]);
                        return Ok(());
                    }
                }
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.push(0xa7); // i32.wrap_i64
                self.local_tee(self.tmp_i32_b);
                self.i32_const(8);
                self.code.push(0x6c); // n * 8
                self.i32_const(8);
                self.code.push(0x6a); // + 8 header
                self.local_set(self.tmp_i32_b);
                self.emit_alloc()?;
                // store len
                self.local_get(self.tmp_i32_a);
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.push(0xa7);
                self.code.extend_from_slice(&[0x36, 0x02, 0x00]);
                // Explicit zero-fill loop so arena/heap reuse never exposes dirty bytes
                let dst_loc = self.reg_local[d as usize];
                self.local_get(self.tmp_i32_a);
                self.local_set(dst_loc);
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.push(0xa7); // i32.wrap_i64
                self.local_set(self.tmp_i32_a); // len
                self.i32_const(0);
                self.local_set(self.tmp_i32_b); // i = 0
                self.code.extend_from_slice(&[0x02, 0x40, 0x03, 0x40]); // block { loop {
                self.local_get(self.tmp_i32_b);
                self.local_get(self.tmp_i32_a);
                self.code.push(0x4f); // i32.ge_u
                self.code.extend_from_slice(&[0x0d, 0x01]); // br_if 1
                self.local_get(dst_loc);
                self.local_get(self.tmp_i32_b);
                self.i32_const(8);
                self.code.push(0x6c); // i * 8
                self.code.push(0x6a); // dst + i*8
                self.i64_const(0);
                self.code.extend_from_slice(&[0x37, 0x03, 0x08]); // i64.store offset=8
                self.local_get(self.tmp_i32_b);
                self.i32_const(1);
                self.code.push(0x6a); // i + 1
                self.local_set(self.tmp_i32_b);
                self.code.extend_from_slice(&[0x0c, 0x00]); // br 0
                self.code.extend_from_slice(&[0x0b, 0x0b]); // end loop, end block
            }
            "int_to_f64" => {
                if let Some(&x) = self.consts.ints.get(&args[0]) {
                    self.f64_const(x as f64);
                } else {
                    self.local_get(self.reg_local[args[0] as usize]);
                    self.code.push(0xb9); // f64.convert_i64_s
                }
                self.local_set(self.reg_local[d as usize]);
            }
            "f64_to_f32" => {
                if let Some(x) = self
                    .consts
                    .f64s
                    .get(&args[0])
                    .map(|&v| v as f32)
                    .filter(|v| v.is_finite())
                {
                    self.f32_const(x);
                } else {
                    self.local_get(self.reg_local[args[0] as usize]);
                    self.code.push(0xb6); // f32.demote_f64
                    self.emit_canon_f32();
                }
                self.local_set(self.reg_local[d as usize]);
            }
            "f32_to_f64" => {
                if let Some(&x) = self.consts.f32s.get(&args[0]) {
                    self.f64_const(f64::from(x));
                } else {
                    self.local_get(self.reg_local[args[0] as usize]);
                    self.code.push(0xbb); // f64.promote_f32
                    self.emit_canon_f64();
                }
                self.local_set(self.reg_local[d as usize]);
            }
            "fill" => {
                // fill(n : Nat, v : T) -> Vec T
                let elem = match &self.f.regs[d as usize] {
                    Ty::Vec(e, _) => e.as_ref().clone(),
                    other => return Err(format!("direct WASM `fill` non-Vec `{other}`")),
                };
                if self.consts.ints.get(&args[0]) == Some(&0) {
                    self.i32_const(8);
                    self.local_set(self.tmp_i32_b);
                    self.emit_alloc()?;
                    self.local_get(self.tmp_i32_a);
                    self.i32_const(0);
                    self.code.extend_from_slice(&[0x36, 0x02, 0x00]); // len = 0
                    self.local_get(self.tmp_i32_a);
                    self.local_set(self.reg_local[d as usize]);
                    return Ok(());
                }
                if let Some(&n) = self.consts.ints.get(&args[0]) {
                    if (1..=4).contains(&n) && !matches!(elem, Ty::Vec(..)) {
                        let esz = elem_size(&elem)?;
                        self.i32_const(8 + (n as i32) * esz);
                        self.local_set(self.tmp_i32_b);
                        self.emit_alloc()?;
                        self.local_get(self.tmp_i32_a);
                        self.i32_const(n as i32);
                        self.code.extend_from_slice(&[0x36, 0x02, 0x00]);
                        for k in 0..(n as u8) {
                            let off = 8 + k * (esz as u8);
                            self.local_get(self.tmp_i32_a);
                            self.local_get(self.reg_local[args[1] as usize]);
                            match &elem {
                                Ty::F64 => self.code.extend_from_slice(&[0x39, 0x03, off]),
                                Ty::F32 => self.code.extend_from_slice(&[0x38, 0x02, off]),
                                Ty::Int | Ty::Nat | Ty::Fin(_) => {
                                    self.code.extend_from_slice(&[0x37, 0x03, off])
                                }
                                _ => self.code.extend_from_slice(&[0x36, 0x02, off]),
                            }
                        }
                        self.local_get(self.tmp_i32_a);
                        self.local_set(self.reg_local[d as usize]);
                        return Ok(());
                    }
                }
                let esz = elem_size(&elem)?;
                let n_loc = self.reg_local[args[0] as usize];
                let v_loc = self.reg_local[args[1] as usize];
                let dst_loc = self.reg_local[d as usize];
                // When filling a Vec with a heap-allocated Vec, mark the prototype shared
                // so mutating any row triggers COW instead of aliasing all rows.
                if matches!(elem, Ty::Vec(..)) {
                    self.local_get(v_loc);
                    self.i32_const(1);
                    self.code.extend_from_slice(&[0x36, 0x02, 0x04]); // i32.store offset=4
                }
                // total bytes = n * esz + 8
                self.local_get(n_loc);
                self.code.push(0xa7); // i32.wrap_i64
                self.i32_const(esz);
                self.code.push(0x6c);
                self.i32_const(8);
                self.code.push(0x6a);
                self.local_set(self.tmp_i32_b);
                self.emit_alloc()?;
                // tmp_i32_a = ptr; store len at [ptr]
                self.local_get(self.tmp_i32_a);
                self.local_get(n_loc);
                self.code.push(0xa7);
                self.code.extend_from_slice(&[0x36, 0x02, 0x00]); // i32.store len
                                                                  // dst_loc = ptr
                self.local_get(self.tmp_i32_a);
                self.local_set(dst_loc);
                // tmp_i32_a = len, tmp_i32_b = 0
                self.local_get(n_loc);
                self.code.push(0xa7);
                self.local_set(self.tmp_i32_a);
                self.i32_const(0);
                self.local_set(self.tmp_i32_b);
                // block { loop { br_if 1 (i >= len); store(dst + 8 + i*esz, v); i += 1; br 0 } }
                self.code.extend_from_slice(&[0x02, 0x40, 0x03, 0x40]);
                self.local_get(self.tmp_i32_b);
                self.local_get(self.tmp_i32_a);
                self.code.push(0x4f); // i32.ge_u
                self.code.extend_from_slice(&[0x0d, 0x01]);
                self.local_get(dst_loc);
                self.local_get(self.tmp_i32_b);
                self.i32_const(esz);
                self.code.push(0x6c);
                self.code.push(0x6a);
                self.local_get(v_loc);
                match elem {
                    Ty::Int | Ty::Nat | Ty::Fin(_) => {
                        self.code.extend_from_slice(&[0x37, 0x03, 0x08])
                    } // i64.store offset=8
                    Ty::F64 => self.code.extend_from_slice(&[0x39, 0x03, 0x08]), // f64.store offset=8
                    Ty::F32 => self.code.extend_from_slice(&[0x38, 0x02, 0x08]), // f32.store offset=8
                    Ty::Bool | Ty::Tuple(_) | Ty::Named(_, _) | Ty::Vec(..) | Ty::Fn(..) => {
                        self.code.extend_from_slice(&[0x36, 0x02, 0x08])
                    } // i32.store offset=8
                    other => {
                        return Err(format!("direct WASM `fill` unsupported element `{other}`"))
                    }
                }
                self.local_get(self.tmp_i32_b);
                self.i32_const(1);
                self.code.push(0x6a);
                self.local_set(self.tmp_i32_b);
                self.code.extend_from_slice(&[0x0c, 0x00]);
                self.code.extend_from_slice(&[0x0b, 0x0b]);
            }
            "nat" => {
                self.local_get(self.reg_local[args[0] as usize]);
                self.local_set(self.reg_local[d as usize]);
            }
            "fin" => {
                // fin(v : Vec T, i : Nat) -> Fin n: traps with FAULT_INDEX if i >= v.len.
                let vec_loc = self.reg_local[args[0] as usize];
                let idx_loc = self.reg_local[args[1] as usize];
                let dst_loc = self.reg_local[d as usize];
                let known = self
                    .consts
                    .vec_lens
                    .get(&args[0])
                    .zip(self.consts.ints.get(&args[1]))
                    .and_then(|(&len, &idx)| (idx >= 0 && idx < len).then_some(idx));
                if let Some(idx) = known {
                    self.i64_const(idx);
                } else {
                    self.local_get(idx_loc);
                    self.local_get(vec_loc);
                    self.code.extend_from_slice(&[0x28, 0x02, 0x00]); // i32.load len
                    self.code.push(0xad); // i64.extend_i32_u
                    self.code.push(0x59); // i64.ge_u
                    self.code.extend_from_slice(&[0x04, 0x40]); // if
                    self.emit_fault_return(FAULT_INDEX)?;
                    self.code.push(0x0b); // end if
                    self.local_get(idx_loc);
                }
                self.local_set(dst_loc);
            }
            "nat_to_f64" => {
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.push(0xba); // f64.convert_i64_u
                self.local_set(self.reg_local[d as usize]);
            }
            "nat_to_f32" => {
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.push(0xb5); // f32.convert_i64_u
                self.local_set(self.reg_local[d as usize]);
            }
            "sqrt_f64" => {
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.push(0x9f); // f64.sqrt
                self.emit_canon_f64();
                self.local_set(self.reg_local[d as usize]);
            }
            "sqrt_f32" => {
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.push(0x91); // f32.sqrt
                self.emit_canon_f32();
                self.local_set(self.reg_local[d as usize]);
            }
            "abs_f32" => {
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.push(0x8b); // f32.abs
                self.local_set(self.reg_local[d as usize]);
            }
            "ceil_f32" => {
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.push(0x8d); // f32.ceil
                self.local_set(self.reg_local[d as usize]);
            }
            "floor_f32" => {
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.push(0x8e); // f32.floor
                self.local_set(self.reg_local[d as usize]);
            }
            "trunc_f32" => {
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.push(0x8f); // f32.trunc
                self.local_set(self.reg_local[d as usize]);
            }
            "nearest_f32" => {
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.push(0x90); // f32.nearest
                self.local_set(self.reg_local[d as usize]);
            }
            "min_f32" => {
                self.local_get(self.reg_local[args[0] as usize]);
                self.local_get(self.reg_local[args[1] as usize]);
                self.code.push(0x96); // f32.min
                self.local_set(self.reg_local[d as usize]);
            }
            "max_f32" => {
                self.local_get(self.reg_local[args[0] as usize]);
                self.local_get(self.reg_local[args[1] as usize]);
                self.code.push(0x97); // f32.max
                self.local_set(self.reg_local[d as usize]);
            }
            "copysign_f32" => {
                self.local_get(self.reg_local[args[0] as usize]);
                self.local_get(self.reg_local[args[1] as usize]);
                self.code.push(0x98); // f32.copysign
                self.local_set(self.reg_local[d as usize]);
            }
            "clamp_f32" => {
                self.local_get(self.reg_local[args[2] as usize]);
                self.local_get(self.reg_local[args[1] as usize]);
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.push(0x97); // f32.max
                self.code.push(0x96); // f32.min
                self.local_set(self.reg_local[d as usize]);
            }
            "lerp_f32" => {
                let a = self.reg_local[args[0] as usize];
                let b = self.reg_local[args[1] as usize];
                let t = self.reg_local[args[2] as usize];
                self.local_get(a);
                self.local_get(b);
                self.local_get(a);
                self.code.push(0x93); // f32.sub
                self.local_get(t);
                self.code.push(0x94); // f32.mul
                self.code.push(0x92); // f32.add
                self.local_set(self.reg_local[d as usize]);
            }
            "smoothstep_f32" => {
                let e0 = self.reg_local[args[0] as usize];
                let e1 = self.reg_local[args[1] as usize];
                let x = self.reg_local[args[2] as usize];
                let dst = self.reg_local[d as usize];
                self.f32_const(1.0);
                self.f32_const(0.0);
                self.local_get(x);
                self.local_get(e0);
                self.code.push(0x93); // x - e0
                self.local_get(e1);
                self.local_get(e0);
                self.code.push(0x93); // e1 - e0
                self.code.push(0x95); // f32.div
                self.code.push(0x97); // f32.max
                self.code.push(0x96); // f32.min
                self.local_set(dst);
                self.local_get(dst);
                self.local_get(dst);
                self.code.push(0x94); // t * t
                self.f32_const(3.0);
                self.f32_const(2.0);
                self.local_get(dst);
                self.code.push(0x94); // 2 * t
                self.code.push(0x93); // 3 - 2 * t
                self.code.push(0x94); // t * t * (3 - 2 * t)
                self.local_set(dst);
            }
            "hypot_f32" => {
                let x = self.reg_local[args[0] as usize];
                let y = self.reg_local[args[1] as usize];
                self.local_get(x);
                self.local_get(x);
                self.code.push(0x94); // f32.mul
                self.local_get(y);
                self.local_get(y);
                self.code.push(0x94); // f32.mul
                self.code.push(0x92); // f32.add
                self.code.push(0x91); // f32.sqrt
                self.local_set(self.reg_local[d as usize]);
            }
            "silu_f64" => {
                let exp_idx = self.helper_idx(HelperKind::ExpF64);
                let x = self.reg_local[args[0] as usize];
                self.local_get(x);
                self.f64_const(1.0);
                self.f64_const(0.0);
                self.local_get(x);
                self.code.push(0xa1); // 0.0 - x
                self.code.push(0x10);
                uleb(&mut self.code, u64::from(exp_idx));
                self.code.push(0xa0); // 1.0 + exp(-x)
                self.code.push(0xa3); // x / (...)
                self.local_set(self.reg_local[d as usize]);
            }
            "sign_f64" => {
                let x = self.reg_local[args[0] as usize];
                self.local_get(x);
                self.f64_const(0.0);
                self.code.push(0x61); // x == 0.0
                self.local_get(x);
                self.local_get(x);
                self.code.push(0x62); // x != x (NaN)
                self.code.push(0x72); // i32.or
                self.code.extend_from_slice(&[0x04, super::F64]);
                self.local_get(x);
                self.code.push(0x05);
                self.f64_const(1.0);
                self.local_get(x);
                self.code.push(0xa6); // f64.copysign
                self.code.push(0x0b);
                self.local_set(self.reg_local[d as usize]);
            }
            "relu_f64" => {
                self.f64_const(0.0);
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.push(0xa5); // f64.max
                self.local_set(self.reg_local[d as usize]);
            }
            "relu_f32" => {
                self.f32_const(0.0);
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.push(0x97); // f32.max
                self.local_set(self.reg_local[d as usize]);
            }
            "exp2_f64" => {
                let exp_idx = self.helper_idx(HelperKind::ExpF64);
                self.local_get(self.reg_local[args[0] as usize]);
                self.f64_const(std::f64::consts::LN_2);
                self.code.push(0xa2); // f64.mul
                self.code.push(0x10);
                uleb(&mut self.code, u64::from(exp_idx));
                self.local_set(self.reg_local[d as usize]);
            }
            "cbrt_f64" => {
                let ln_idx = self.helper_idx(HelperKind::LnF64);
                let exp_idx = self.helper_idx(HelperKind::ExpF64);
                let x = self.reg_local[args[0] as usize];
                self.local_get(x);
                self.f64_const(0.0);
                self.code.push(0x61); // f64.eq
                self.code.extend_from_slice(&[0x04, super::F64]);
                self.local_get(x);
                self.code.push(0x05);
                self.local_get(x);
                self.code.push(0x99); // f64.abs
                self.code.push(0x10);
                uleb(&mut self.code, u64::from(ln_idx));
                self.f64_const(1.0 / 3.0);
                self.code.push(0xa2);
                self.code.push(0x10);
                uleb(&mut self.code, u64::from(exp_idx));
                self.local_get(x);
                self.code.push(0xa6); // f64.copysign
                self.code.push(0x0b);
                self.local_set(self.reg_local[d as usize]);
            }
            "erf_f64" => {
                let exp_idx = self.helper_idx(HelperKind::ExpF64);
                let erf_idx = self.helper_idx(HelperKind::ErfF64);
                let x = self.reg_local[args[0] as usize];
                self.local_get(x);
                self.f64_const(0.0);
                self.local_get(x);
                self.code.push(0x99); // abs(x)
                self.local_get(x);
                self.code.push(0x99); // abs(x)
                self.code.push(0xa2); // ax * ax
                self.code.push(0xa1); // 0.0 - ax * ax
                self.code.push(0x10);
                uleb(&mut self.code, u64::from(exp_idx));
                self.code.push(0x10);
                uleb(&mut self.code, u64::from(erf_idx));
                self.local_set(self.reg_local[d as usize]);
            }
            "gelu_f64" => {
                let exp_idx = self.helper_idx(HelperKind::ExpF64);
                let erf_idx = self.helper_idx(HelperKind::ErfF64);
                let x = self.reg_local[args[0] as usize];
                self.f64_const(0.5);
                self.local_get(x);
                self.code.push(0xa2); // 0.5 * x
                self.f64_const(1.0);
                // z = x * FRAC_1_SQRT_2
                self.local_get(x);
                self.f64_const(std::f64::consts::FRAC_1_SQRT_2);
                self.code.push(0xa2);
                // exp(0.0 - abs(z) * abs(z))
                self.f64_const(0.0);
                self.local_get(x);
                self.f64_const(std::f64::consts::FRAC_1_SQRT_2);
                self.code.push(0xa2);
                self.code.push(0x99);
                self.local_get(x);
                self.f64_const(std::f64::consts::FRAC_1_SQRT_2);
                self.code.push(0xa2);
                self.code.push(0x99);
                self.code.push(0xa2);
                self.code.push(0xa1);
                self.code.push(0x10);
                uleb(&mut self.code, u64::from(exp_idx));
                self.code.push(0x10);
                uleb(&mut self.code, u64::from(erf_idx));
                self.code.push(0xa0); // 1.0 + erf(z)
                self.code.push(0xa2); // 0.5 * x * (1.0 + erf(z))
                self.local_set(self.reg_local[d as usize]);
            }
            "is_finite_f64" => {
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.push(0xbd); // i64.reinterpret_f64
                self.i64_const(0x7ff0_0000_0000_0000);
                self.code.push(0x83); // i64.and
                self.i64_const(0x7ff0_0000_0000_0000);
                self.code.push(0x52); // i64.ne
                self.local_set(self.reg_local[d as usize]);
            }
            "is_finite_f32" => {
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.push(0xbc); // i32.reinterpret_f32
                self.i32_const(0x7f80_0000);
                self.code.push(0x71); // i32.and
                self.i32_const(0x7f80_0000);
                self.code.push(0x47); // i32.ne
                self.local_set(self.reg_local[d as usize]);
            }
            "exp_f64" => {
                let idx = self.helper_idx(HelperKind::ExpF64);
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.push(0x10);
                uleb(&mut self.code, u64::from(idx));
                self.local_set(self.reg_local[d as usize]);
            }
            "ln_f64" => {
                let idx = self.helper_idx(HelperKind::LnF64);
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.push(0x10);
                uleb(&mut self.code, u64::from(idx));
                self.local_set(self.reg_local[d as usize]);
            }
            "sin_f64" => {
                let idx = self.helper_idx(HelperKind::SinF64);
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.push(0x10);
                uleb(&mut self.code, u64::from(idx));
                self.local_set(self.reg_local[d as usize]);
            }
            "cos_f64" => {
                let idx = self.helper_idx(HelperKind::CosF64);
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.push(0x10);
                uleb(&mut self.code, u64::from(idx));
                self.local_set(self.reg_local[d as usize]);
            }
            "abs_f64" => {
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.push(0x99); // f64.abs
                self.local_set(self.reg_local[d as usize]);
            }
            "ceil_f64" => {
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.push(0x9b); // f64.ceil
                self.local_set(self.reg_local[d as usize]);
            }
            "floor_f64" => {
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.push(0x9c); // f64.floor
                self.local_set(self.reg_local[d as usize]);
            }
            "trunc_f64" => {
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.push(0x9d); // f64.trunc
                self.local_set(self.reg_local[d as usize]);
            }
            "min_f64" => {
                self.local_get(self.reg_local[args[0] as usize]);
                self.local_get(self.reg_local[args[1] as usize]);
                self.code.push(0xa4); // f64.min
                self.local_set(self.reg_local[d as usize]);
            }
            "max_f64" => {
                self.local_get(self.reg_local[args[0] as usize]);
                self.local_get(self.reg_local[args[1] as usize]);
                self.code.push(0xa5); // f64.max
                self.local_set(self.reg_local[d as usize]);
            }
            "nearest_f64" => {
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.push(0x9e); // f64.nearest
                self.local_set(self.reg_local[d as usize]);
            }
            "copysign_f64" => {
                self.local_get(self.reg_local[args[0] as usize]);
                self.local_get(self.reg_local[args[1] as usize]);
                self.code.push(0xa6); // f64.copysign
                self.local_set(self.reg_local[d as usize]);
            }
            "atan2_f64" => {
                let idx = self.helper_idx(HelperKind::Atan2F64);
                self.local_get(self.reg_local[args[0] as usize]);
                self.local_get(self.reg_local[args[1] as usize]);
                self.code.push(0x10);
                uleb(&mut self.code, u64::from(idx));
                self.local_set(self.reg_local[d as usize]);
            }
            "atan_f64" => {
                let idx = self.helper_idx(HelperKind::Atan2F64);
                self.local_get(self.reg_local[args[0] as usize]);
                self.f64_const(1.0);
                self.code.push(0x10);
                uleb(&mut self.code, u64::from(idx));
                self.local_set(self.reg_local[d as usize]);
            }
            "asin_f64" => {
                let idx = self.helper_idx(HelperKind::Atan2F64);
                let x = self.reg_local[args[0] as usize];
                self.local_get(x);
                self.f64_const(1.0);
                self.local_get(x);
                self.local_get(x);
                self.code.push(0xa2); // f64.mul
                self.code.push(0xa1); // f64.sub
                self.code.push(0x9f); // f64.sqrt
                self.code.push(0x10);
                uleb(&mut self.code, u64::from(idx));
                self.local_set(self.reg_local[d as usize]);
            }
            "acos_f64" => {
                let idx = self.helper_idx(HelperKind::Atan2F64);
                let x = self.reg_local[args[0] as usize];
                self.f64_const(1.0);
                self.local_get(x);
                self.local_get(x);
                self.code.push(0xa2); // f64.mul
                self.code.push(0xa1); // f64.sub
                self.code.push(0x9f); // f64.sqrt
                self.local_get(x);
                self.code.push(0x10);
                uleb(&mut self.code, u64::from(idx));
                self.local_set(self.reg_local[d as usize]);
            }
            "sinh_f64" => {
                let exp_idx = self.helper_idx(HelperKind::ExpF64);
                let x = self.reg_local[args[0] as usize];
                self.local_get(x);
                self.f64_const(0.0);
                self.code.push(0x61); // f64.eq
                self.code.extend_from_slice(&[0x04, super::F64]);
                self.local_get(x);
                self.code.push(0x05);
                self.f64_const(0.5);
                self.local_get(x);
                self.code.push(0x10);
                uleb(&mut self.code, u64::from(exp_idx));
                self.local_get(x);
                self.code.push(0x9a); // f64.neg
                self.code.push(0x10);
                uleb(&mut self.code, u64::from(exp_idx));
                self.code.push(0xa1); // f64.sub
                self.code.push(0xa2); // f64.mul
                self.code.push(0x0b);
                self.local_set(self.reg_local[d as usize]);
            }
            "cosh_f64" => {
                let exp_idx = self.helper_idx(HelperKind::ExpF64);
                let x = self.reg_local[args[0] as usize];
                self.f64_const(0.5);
                self.local_get(x);
                self.code.push(0x10);
                uleb(&mut self.code, u64::from(exp_idx));
                self.local_get(x);
                self.code.push(0x9a); // f64.neg
                self.code.push(0x10);
                uleb(&mut self.code, u64::from(exp_idx));
                self.code.push(0xa0); // f64.add
                self.code.push(0xa2); // f64.mul
                self.local_set(self.reg_local[d as usize]);
            }
            "log2_f64" => {
                let ln_idx = self.helper_idx(HelperKind::LnF64);
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.push(0x10);
                uleb(&mut self.code, u64::from(ln_idx));
                self.f64_const(std::f64::consts::LOG2_E);
                self.code.push(0xa2); // f64.mul
                self.local_set(self.reg_local[d as usize]);
            }
            "log10_f64" => {
                let ln_idx = self.helper_idx(HelperKind::LnF64);
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.push(0x10);
                uleb(&mut self.code, u64::from(ln_idx));
                self.f64_const(std::f64::consts::LOG10_E);
                self.code.push(0xa2); // f64.mul
                self.local_set(self.reg_local[d as usize]);
            }
            "tan_f64" => {
                let sin_idx = self.helper_idx(HelperKind::SinF64);
                let cos_idx = self.helper_idx(HelperKind::CosF64);
                let x = self.reg_local[args[0] as usize];
                self.local_get(x);
                self.code.push(0x10);
                uleb(&mut self.code, u64::from(sin_idx));
                self.local_get(x);
                self.code.push(0x10);
                uleb(&mut self.code, u64::from(cos_idx));
                self.code.push(0xa3); // f64.div
                self.local_set(self.reg_local[d as usize]);
            }
            "hypot_f64" => {
                let x = self.reg_local[args[0] as usize];
                let y = self.reg_local[args[1] as usize];
                self.local_get(x);
                self.local_get(x);
                self.code.push(0xa2); // f64.mul
                self.local_get(y);
                self.local_get(y);
                self.code.push(0xa2); // f64.mul
                self.code.push(0xa0); // f64.add
                self.code.push(0x9f); // f64.sqrt
                self.local_set(self.reg_local[d as usize]);
            }
            "expm1_f64" => {
                let exp_idx = self.helper_idx(HelperKind::ExpF64);
                let x = self.reg_local[args[0] as usize];
                self.local_get(x);
                self.code.push(0x99); // f64.abs
                self.f64_const(1.0e-4);
                self.code.push(0x63); // f64.lt
                self.code.extend_from_slice(&[0x04, super::F64]);
                self.local_get(x);
                self.f64_const(1.0);
                self.local_get(x);
                self.f64_const(0.5);
                self.local_get(x);
                self.f64_const(1.0 / 6.0);
                self.code.push(0xa2);
                self.code.push(0xa0);
                self.code.push(0xa2);
                self.code.push(0xa0);
                self.code.push(0xa2);
                self.code.push(0x05);
                self.local_get(x);
                self.code.push(0x10);
                uleb(&mut self.code, u64::from(exp_idx));
                self.f64_const(1.0);
                self.code.push(0xa1); // f64.sub
                self.code.push(0x0b);
                self.local_set(self.reg_local[d as usize]);
            }
            "ln1p_f64" => {
                let ln_idx = self.helper_idx(HelperKind::LnF64);
                let x = self.reg_local[args[0] as usize];
                self.local_get(x);
                self.code.push(0x99); // f64.abs
                self.f64_const(1.0e-4);
                self.code.push(0x63); // f64.lt
                self.code.extend_from_slice(&[0x04, super::F64]);
                self.local_get(x);
                self.f64_const(1.0);
                self.local_get(x);
                self.f64_const(0.5);
                self.local_get(x);
                self.f64_const(1.0 / 3.0);
                self.code.push(0xa2);
                self.code.push(0xa1);
                self.code.push(0xa2);
                self.code.push(0xa1);
                self.code.push(0xa2);
                self.code.push(0x05);
                self.f64_const(1.0);
                self.local_get(x);
                self.code.push(0xa0); // f64.add
                self.code.push(0x10);
                uleb(&mut self.code, u64::from(ln_idx));
                self.code.push(0x0b);
                self.local_set(self.reg_local[d as usize]);
            }
            "sigmoid_f64" => {
                let exp_idx = self.helper_idx(HelperKind::ExpF64);
                let x = self.reg_local[args[0] as usize];
                self.f64_const(1.0);
                self.f64_const(1.0);
                self.f64_const(0.0);
                self.local_get(x);
                self.code.push(0xa1); // f64.sub
                self.code.push(0x10);
                uleb(&mut self.code, u64::from(exp_idx));
                self.code.push(0xa0); // f64.add
                self.code.push(0xa3); // f64.div
                self.local_set(self.reg_local[d as usize]);
            }
            "softplus_f64" => {
                let exp_idx = self.helper_idx(HelperKind::ExpF64);
                let ln_idx = self.helper_idx(HelperKind::LnF64);
                let x = self.reg_local[args[0] as usize];
                self.local_get(x);
                self.f64_const(20.0);
                self.code.push(0x64); // f64.gt
                self.code.extend_from_slice(&[0x04, super::F64]);
                self.local_get(x);
                self.code.push(0x05);
                self.f64_const(1.0);
                self.local_get(x);
                self.code.push(0x10);
                uleb(&mut self.code, u64::from(exp_idx));
                self.code.push(0xa0); // f64.add
                self.code.push(0x10);
                uleb(&mut self.code, u64::from(ln_idx));
                self.code.push(0x0b);
                self.local_set(self.reg_local[d as usize]);
            }
            "clamp_f64" => {
                self.local_get(self.reg_local[args[2] as usize]); // hi
                self.local_get(self.reg_local[args[1] as usize]); // lo
                self.local_get(self.reg_local[args[0] as usize]); // x
                self.code.push(0xa5); // f64.max(lo, x)
                self.code.push(0xa4); // f64.min(hi, ...)
                self.local_set(self.reg_local[d as usize]);
            }
            "lerp_f64" => {
                let a = self.reg_local[args[0] as usize];
                let b = self.reg_local[args[1] as usize];
                let t = self.reg_local[args[2] as usize];
                self.local_get(a);
                self.local_get(b);
                self.local_get(a);
                self.code.push(0xa1); // b - a
                self.local_get(t);
                self.code.push(0xa2); // (b - a) * t
                self.code.push(0xa0); // a + ...
                self.local_set(self.reg_local[d as usize]);
            }
            "smoothstep_f64" => {
                let e0 = self.reg_local[args[0] as usize];
                let e1 = self.reg_local[args[1] as usize];
                let x = self.reg_local[args[2] as usize];
                let dst = self.reg_local[d as usize];
                self.f64_const(1.0);
                self.f64_const(0.0);
                self.local_get(x);
                self.local_get(e0);
                self.code.push(0xa1); // x - e0
                self.local_get(e1);
                self.local_get(e0);
                self.code.push(0xa1); // e1 - e0
                self.code.push(0xa3); // (x - e0) / (e1 - e0)
                self.code.push(0xa5); // max(0.0, ...)
                self.code.push(0xa4); // min(1.0, ...)
                self.local_set(dst); // t
                self.local_get(dst);
                self.local_get(dst);
                self.code.push(0xa2); // t * t
                self.f64_const(3.0);
                self.f64_const(2.0);
                self.local_get(dst);
                self.code.push(0xa2); // 2.0 * t
                self.code.push(0xa1); // 3.0 - 2.0 * t
                self.code.push(0xa2); // t * t * (3.0 - 2.0 * t)
                self.local_set(dst);
            }
            "pow_f64" => {
                let ln_idx = self.helper_idx(HelperKind::LnF64);
                let exp_idx = self.helper_idx(HelperKind::ExpF64);
                let b = self.reg_local[args[0] as usize];
                let e = self.reg_local[args[1] as usize];
                let dst = self.reg_local[d as usize];
                // if e == 0.0 || b == 1.0 { 1.0 }
                // else if b != b || e != e { NaN }
                // else if b == 0.0 { if e > 0.0 { 0.0 } else { inf } }
                // else if b < 0.0 { NaN }
                // else { exp_f64(e * ln_f64(b)) }
                self.local_get(e);
                self.f64_const(0.0);
                self.code.push(0x61); // f64.eq
                self.local_get(b);
                self.f64_const(1.0);
                self.code.push(0x61);
                self.code.push(0x72); // i32.or
                self.code.extend_from_slice(&[0x04, super::F64]);
                self.f64_const(1.0);
                self.code.push(0x05);
                self.local_get(b);
                self.local_get(b);
                self.code.push(0x62);
                self.local_get(e);
                self.local_get(e);
                self.code.push(0x62);
                self.code.push(0x72);
                self.code.extend_from_slice(&[0x04, super::F64]);
                self.f64_const(f64::NAN);
                self.code.push(0x05);
                self.local_get(b);
                self.f64_const(0.0);
                self.code.push(0x61);
                self.code.extend_from_slice(&[0x04, super::F64]);
                self.local_get(e);
                self.f64_const(0.0);
                self.code.push(0x64); // f64.gt
                self.code.extend_from_slice(&[0x04, super::F64]);
                self.f64_const(0.0);
                self.code.push(0x05);
                self.f64_const(f64::INFINITY);
                self.code.push(0x0b);
                self.code.push(0x05);
                self.local_get(b);
                self.f64_const(0.0);
                self.code.push(0x63); // f64.lt
                self.code.extend_from_slice(&[0x04, super::F64]);
                self.f64_const(f64::NAN);
                self.code.push(0x05);
                self.local_get(e);
                self.local_get(b);
                self.code.push(0x10);
                uleb(&mut self.code, u64::from(ln_idx));
                self.code.push(0xa2); // e * ln_f64(b)
                self.code.push(0x10);
                uleb(&mut self.code, u64::from(exp_idx));
                self.code.push(0x0b);
                self.code.push(0x0b);
                self.code.push(0x0b);
                self.code.push(0x0b);
                self.local_set(dst);
            }
            "tanh_f64" => {
                let exp_idx = self.helper_idx(HelperKind::ExpF64);
                let x = self.reg_local[args[0] as usize];
                let dst = self.reg_local[d as usize];
                // if x != x { NaN } else if x >= 20.0 { 1.0 } else if x <= -20.0 { -1.0 }
                // else if abs(x) < 1e-4 { x * (1.0 - x*x*(1/3)) }
                // else { let e = exp_f64(2.0*x); (e - 1.0) / (e + 1.0) }
                self.local_get(x);
                self.local_get(x);
                self.code.push(0x62); // f64.ne (NaN check)
                self.code.extend_from_slice(&[0x04, super::F64]);
                self.f64_const(f64::NAN);
                self.code.push(0x05);
                self.local_get(x);
                self.f64_const(20.0);
                self.code.push(0x66); // f64.ge
                self.code.extend_from_slice(&[0x04, super::F64]);
                self.f64_const(1.0);
                self.code.push(0x05);
                self.local_get(x);
                self.f64_const(-20.0);
                self.code.push(0x65); // f64.le
                self.code.extend_from_slice(&[0x04, super::F64]);
                self.f64_const(-1.0);
                self.code.push(0x05);
                // ax = if x < 0.0 { 0.0 - x } else { x }
                self.local_get(x);
                self.f64_const(0.0);
                self.code.push(0x63); // f64.lt
                self.code.extend_from_slice(&[0x04, super::F64]);
                self.f64_const(0.0);
                self.local_get(x);
                self.code.push(0xa1); // f64.sub
                self.code.push(0x05);
                self.local_get(x);
                self.code.push(0x0b);
                self.f64_const(1.0e-4);
                self.code.push(0x63); // f64.lt
                self.code.extend_from_slice(&[0x04, super::F64]);
                self.local_get(x);
                self.f64_const(1.0);
                self.local_get(x);
                self.local_get(x);
                self.code.push(0xa2); // x*x
                self.f64_const(1.0 / 3.0);
                self.code.push(0xa2); // x*x*(1/3)
                self.code.push(0xa1); // 1.0 - ...
                self.code.push(0xa2); // x * (...)
                self.code.push(0x05);
                self.f64_const(2.0);
                self.local_get(x);
                self.code.push(0xa2); // 2.0 * x
                self.code.push(0x10);
                uleb(&mut self.code, u64::from(exp_idx));
                self.local_tee(dst);
                self.f64_const(1.0);
                self.code.push(0xa1); // e - 1.0
                self.local_get(dst);
                self.f64_const(1.0);
                self.code.push(0xa0); // e + 1.0
                self.code.push(0xa3); // (e - 1.0) / (e + 1.0)
                self.code.push(0x0b);
                self.code.push(0x0b);
                self.code.push(0x0b);
                self.code.push(0x0b);
                self.local_set(dst);
            }
            "threefry" => {
                let idx = self.helper_idx(HelperKind::Threefry);
                self.local_get(self.reg_local[args[0] as usize]);
                self.local_get(self.reg_local[args[1] as usize]);
                self.code.push(0x10);
                uleb(&mut self.code, u64::from(idx));
                self.local_set(self.reg_local[d as usize]);
                self.global_get(G_FAULT);
                self.code.extend_from_slice(&[0x04, 0x40]);
                self.emit_default_ret()?;
                self.code.push(0x0f);
                self.code.push(0x0b);
            }
            "threefry_f64" => {
                let tf_idx = self.helper_idx(HelperKind::Threefry);
                let cvt_idx = self.helper_idx(HelperKind::U64x4ToF64x4);
                self.local_get(self.reg_local[args[0] as usize]);
                self.local_get(self.reg_local[args[1] as usize]);
                self.code.push(0x10);
                uleb(&mut self.code, u64::from(tf_idx));
                self.local_set(self.reg_local[d as usize]);
                self.global_get(G_FAULT);
                self.code.extend_from_slice(&[0x04, 0x40]);
                self.emit_default_ret()?;
                self.code.push(0x0f);
                self.code.push(0x0b);
                self.local_get(self.reg_local[d as usize]);
                self.code.push(0x10);
                uleb(&mut self.code, u64::from(cvt_idx));
                self.local_set(self.reg_local[d as usize]);
            }
            "sum" | "sum_f32" => {
                // sum(xs : Vec f64 | Vec f32) -> f64 | f32: left-to-right IEEE-754 accumulation.
                let is_f32 = matches!(self.f.regs[d as usize], Ty::F32);
                let dst_loc = self.reg_local[d as usize];
                if is_f32 {
                    if let Some(v) = self.consts.fold_vec_sum_f32(args[0]) {
                        self.f32_const(v);
                        self.local_set(dst_loc);
                        return Ok(());
                    }
                } else if let Some(v) = self.consts.fold_vec_sum(args[0]) {
                    self.f64_const(v);
                    self.local_set(dst_loc);
                    return Ok(());
                }
                let stride: i32 = if is_f32 { 4 } else { 8 };
                let vec_loc = self.reg_local[args[0] as usize];
                if let Some(&n) = self.consts.vec_lens.get(&args[0]) {
                    if (1..=4).contains(&n) {
                        if is_f32 {
                            self.f32_const(0.0);
                        } else {
                            self.f64_const(0.0);
                        }
                        for k in 0..(n as u8) {
                            let off = 8 + k * (stride as u8);
                            self.local_get(vec_loc);
                            if is_f32 {
                                self.code.extend_from_slice(&[0x2a, 0x02, off]);
                                self.code.push(0x92); // f32.add
                                self.emit_canon_f32();
                            } else {
                                self.code.extend_from_slice(&[0x2b, 0x03, off]);
                                self.code.push(0xa0); // f64.add
                                self.emit_canon_f64();
                            }
                        }
                        self.local_set(dst_loc);
                        return Ok(());
                    }
                }
                self.local_get(vec_loc);
                self.code.extend_from_slice(&[0x28, 0x02, 0x00]); // i32.load len
                self.local_set(self.tmp_i32_a);
                self.i32_const(0);
                self.local_set(self.tmp_i32_b);
                if is_f32 {
                    self.code.push(0x43); // f32.const 0.0
                    self.code.extend_from_slice(&0.0f32.to_le_bytes());
                } else {
                    self.code.push(0x44); // f64.const 0.0
                    self.code.extend_from_slice(&0.0f64.to_le_bytes());
                }
                self.local_set(dst_loc);
                self.code.extend_from_slice(&[0x02, 0x40, 0x03, 0x40]);
                self.local_get(self.tmp_i32_b);
                self.local_get(self.tmp_i32_a);
                self.code.push(0x4f); // i32.ge_u
                self.code.extend_from_slice(&[0x0d, 0x01]); // br_if 1
                self.local_get(dst_loc);
                self.local_get(vec_loc);
                self.local_get(self.tmp_i32_b);
                self.i32_const(stride);
                self.code.push(0x6c);
                self.code.push(0x6a);
                if is_f32 {
                    self.code.extend_from_slice(&[0x2a, 0x02, 0x08]); // f32.load offset=8
                    self.code.push(0x92); // f32.add
                    self.emit_canon_f32();
                } else {
                    self.code.extend_from_slice(&[0x2b, 0x03, 0x08]); // f64.load offset=8
                    self.code.push(0xa0); // f64.add
                    self.emit_canon_f64();
                }
                self.local_set(dst_loc);
                self.local_get(self.tmp_i32_b);
                self.i32_const(1);
                self.code.push(0x6a);
                self.local_set(self.tmp_i32_b);
                self.code.extend_from_slice(&[0x0c, 0x00]); // br 0
                self.code.extend_from_slice(&[0x0b, 0x0b]); // end loop, end block
            }
            "map" => self.emit_vec_map(d, args)?,
            "fold" => self.emit_vec_fold(d, args)?,
            other => {
                return Err(format!(
                    "direct WASM refuses unsupported built-in `{other}` (use explicit linking in M6 or `ruchy wasm` with RUCHY_WASM_RUNTIME)"
                ));
            }
        }
        Ok(())
    }
}
