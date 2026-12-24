//! Direct-WASM primitive codegen (`zeros`, `fill`, `int_to_f64`, `f64_to_f32`,
//! `f32_to_f64`, `nat`, `fin`, `sum`, `map`, `fold`, math) extracted from `src/wasm/emit.rs`.

use super::{elem_size, FnEmit, HelperKind, FAULT_INDEX, FAULT_MEMORY, MAX_MEM_BYTES};
use crate::ir::Reg;
use crate::types::Ty;

impl FnEmit<'_> {
    fn emit_float_clamp_lerp_smooth_hypot(
        &mut self,
        name: &str,
        d: Reg,
        args: &[Reg],
        f64_mode: bool,
    ) -> bool {
        let (add, sub, mul, div, sqrt, min, max) = if f64_mode {
            (0xa0u8, 0xa1, 0xa2, 0xa3, 0x9f, 0xa4, 0xa5)
        } else {
            (0x92u8, 0x93, 0x94, 0x95, 0x91, 0x96, 0x97)
        };
        let dst = self.reg_local[d as usize];
        let push_c = |e: &mut Self, v: f64| {
            if f64_mode {
                e.f64_const(v);
            } else {
                e.f32_const(v as f32);
            }
        };
        match name {
            "clamp_f64" | "clamp_f32" => {
                self.local_get(self.reg_local[args[2] as usize]);
                self.local_get(self.reg_local[args[1] as usize]);
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.extend_from_slice(&[max, min]);
            }
            "lerp_f64" | "lerp_f32" => {
                let (a, b, t) = (
                    self.reg_local[args[0] as usize],
                    self.reg_local[args[1] as usize],
                    self.reg_local[args[2] as usize],
                );
                self.local_get(a);
                self.local_get(b);
                self.local_get(a);
                self.code.push(sub);
                self.local_get(t);
                self.code.extend_from_slice(&[mul, add]);
            }
            "smoothstep_f64" | "smoothstep_f32" => {
                let (e0, e1, x) = (
                    self.reg_local[args[0] as usize],
                    self.reg_local[args[1] as usize],
                    self.reg_local[args[2] as usize],
                );
                push_c(self, 1.0);
                push_c(self, 0.0);
                self.local_get(x);
                self.local_get(e0);
                self.code.push(sub);
                self.local_get(e1);
                self.local_get(e0);
                self.code.extend_from_slice(&[sub, div, max, min]);
                self.local_set(dst);
                self.local_get(dst);
                self.local_get(dst);
                self.code.push(mul);
                push_c(self, 3.0);
                push_c(self, 2.0);
                self.local_get(dst);
                self.code.extend_from_slice(&[mul, sub, mul]);
            }
            "hypot_f64" | "hypot_f32" => {
                let (x, y) = (
                    self.reg_local[args[0] as usize],
                    self.reg_local[args[1] as usize],
                );
                self.local_get(x);
                self.local_get(x);
                self.code.push(mul);
                self.local_get(y);
                self.local_get(y);
                self.code.extend_from_slice(&[mul, add, sqrt]);
            }
            "relu_f64" | "relu_f32" => {
                push_c(self, 0.0);
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.push(max);
            }
            _ => return false,
        }
        self.local_set(dst);
        true
    }

    /// The one NaN the interpreter knows, for whichever is on the stack.
    pub(super) fn emit_canon(&mut self, f64_mode: bool) {
        if f64_mode {
            self.emit_canon_f64();
        } else {
            self.emit_canon_f32();
        }
    }

    fn emit_empty_vec(&mut self, d: Reg) -> Result<(), String> {
        self.i32_const(8);
        self.local_set(self.tmp_i32_b);
        self.emit_alloc()?;
        self.local_get(self.tmp_i32_a);
        self.i32_const(0);
        self.code.extend_from_slice(&[0x36, 0x02, 0x00]);
        self.local_get(self.tmp_i32_a);
        self.local_set(self.reg_local[d as usize]);
        Ok(())
    }

    /// A vector of zeros.
    /// A fault if so many elements cannot fit in memory: what follows works on
    /// the low 32 bits of the count and of the size in bytes.
    fn emit_count_fits(&mut self, count: u32, size: i32) -> Result<(), String> {
        self.local_get(count);
        self.i64_const(i64::from(MAX_MEM_BYTES / size));
        self.code.push(0x56); // i64.gt_u
        self.emit_if_fault(FAULT_MEMORY)
    }

    fn emit_zeros(&mut self, d: Reg, args: &[Reg]) -> Result<(), String> {
        let dst = self.reg_local[d as usize];
        if self.consts.ints.get(&args[0]) == Some(&0) {
            return self.emit_empty_vec(d);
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
                self.local_set(dst);
                return Ok(());
            }
        }
        let n_loc = self.reg_local[args[0] as usize];
        self.emit_count_fits(n_loc, 8)?;
        self.local_get(n_loc);
        self.code.push(0xa7);
        self.local_tee(self.tmp_i32_b);
        self.i32_const(8);
        self.code.push(0x6c);
        self.i32_const(8);
        self.code.push(0x6a);
        self.local_set(self.tmp_i32_b);
        self.emit_alloc()?;
        self.local_get(self.tmp_i32_a);
        self.local_get(n_loc);
        self.code.extend_from_slice(&[0xa7, 0x36, 0x02, 0x00]);
        self.local_get(self.tmp_i32_a);
        self.local_set(dst);
        self.local_get(n_loc);
        self.code.push(0xa7);
        self.local_set(self.tmp_i32_a);
        self.emit_loop_start();
        self.emit_elem_addr(dst, 8);
        self.i64_const(0);
        self.code.extend_from_slice(&[0x37, 0x03, 0x08]);
        self.emit_loop_step_end();
        Ok(())
    }

    /// A vector of one value.
    fn emit_fill(&mut self, d: Reg, args: &[Reg]) -> Result<(), String> {
        let dst = self.reg_local[d as usize];
        let Ty::Vec(e, _) = &self.f.regs[d as usize] else {
            return Err(format!(
                "direct WASM `fill` non-Vec `{}`",
                self.f.regs[d as usize]
            ));
        };
        let elem = e.as_ref().clone();
        if self.consts.ints.get(&args[0]) == Some(&0) {
            return self.emit_empty_vec(d);
        }
        let esz = elem_size(&elem)?;
        let (n_loc, v_loc) = (
            self.reg_local[args[0] as usize],
            self.reg_local[args[1] as usize],
        );
        if let Some(&n) = self.consts.ints.get(&args[0]) {
            if (1..=4).contains(&n) && !matches!(elem, Ty::Vec(..)) {
                self.i32_const(8 + (n as i32) * esz);
                self.local_set(self.tmp_i32_b);
                self.emit_alloc()?;
                self.local_get(self.tmp_i32_a);
                self.i32_const(n as i32);
                self.code.extend_from_slice(&[0x36, 0x02, 0x00]);
                for k in 0..(n as u8) {
                    let off = 8 + k * (esz as u8);
                    self.local_get(self.tmp_i32_a);
                    self.local_get(v_loc);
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
                self.local_set(dst);
                return Ok(());
            }
        }
        if matches!(elem, Ty::Vec(..)) {
            self.local_get(v_loc);
            self.i32_const(1);
            self.code.extend_from_slice(&[0x36, 0x02, 0x04]);
        }
        self.emit_count_fits(n_loc, esz)?;
        self.local_get(n_loc);
        self.code.push(0xa7);
        self.i32_const(esz);
        self.code.push(0x6c);
        self.i32_const(8);
        self.code.push(0x6a);
        self.local_set(self.tmp_i32_b);
        self.emit_alloc()?;
        self.local_get(self.tmp_i32_a);
        self.local_get(n_loc);
        self.code.extend_from_slice(&[0xa7, 0x36, 0x02, 0x00]);
        self.local_get(self.tmp_i32_a);
        self.local_set(dst);
        self.local_get(n_loc);
        self.code.push(0xa7);
        self.local_set(self.tmp_i32_a);
        self.emit_loop_start();
        self.emit_elem_addr(dst, esz);
        self.local_get(v_loc);
        match elem {
            Ty::Int | Ty::Nat | Ty::Fin(_) => self.code.extend_from_slice(&[0x37, 0x03, 0x08]),
            Ty::F64 => self.code.extend_from_slice(&[0x39, 0x03, 0x08]),
            Ty::F32 => self.code.extend_from_slice(&[0x38, 0x02, 0x08]),
            Ty::Bool | Ty::Tuple(_) | Ty::Named(_, _) | Ty::Vec(..) | Ty::Fn(..) => {
                self.code.extend_from_slice(&[0x36, 0x02, 0x08])
            }
            other => return Err(format!("direct WASM `fill` unsupported element `{other}`")),
        }
        self.emit_loop_step_end();
        Ok(())
    }

    /// The place of a vector, checked.
    fn emit_fin(&mut self, d: Reg, args: &[Reg]) -> Result<(), String> {
        let dst = self.reg_local[d as usize];
        let (vec_loc, idx_loc) = (
            self.reg_local[args[0] as usize],
            self.reg_local[args[1] as usize],
        );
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
            self.emit_vec_len(vec_loc);
            // i64.extend_i32_u; i64.ge_u: an index of 2^63 or more is outside too.
            self.code.extend_from_slice(&[0xad, 0x5a, 0x04, 0x40]);
            self.emit_fault_return(FAULT_INDEX)?;
            self.code.push(0x0b);
            self.local_get(idx_loc);
        }
        self.local_set(dst);
        Ok(())
    }

    /// The sum of a vector, left to right.
    fn emit_sum(&mut self, d: Reg, args: &[Reg]) -> Result<(), String> {
        let dst = self.reg_local[d as usize];
        let is_f32 = matches!(self.f.regs[d as usize], Ty::F32);
        if is_f32 {
            if let Some(v) = self.consts.fold_vec_sum_f32(args[0]) {
                self.f32_const(v);
                self.local_set(dst);
                return Ok(());
            }
        } else if let Some(v) = self.consts.fold_vec_sum(args[0]) {
            self.f64_const(v);
            self.local_set(dst);
            return Ok(());
        }
        let stride: i32 = if is_f32 { 4 } else { 8 };
        let vec_loc = self.reg_local[args[0] as usize];
        if let Some(&n) = self.consts.vec_lens.get(&args[0]) {
            if (1..=4).contains(&n) {
                self.emit_zero(is_f32);
                for k in 0..(n as u8) {
                    let off = 8 + k * (stride as u8);
                    self.local_get(vec_loc);
                    self.emit_add_elem(is_f32, off);
                }
                self.local_set(dst);
                return Ok(());
            }
        }
        self.emit_vec_len(vec_loc);
        self.local_set(self.tmp_i32_a);
        self.emit_zero(is_f32);
        self.local_set(dst);
        self.emit_loop_start();
        self.local_get(dst);
        self.emit_elem_addr(vec_loc, stride);
        self.emit_add_elem(is_f32, 0x08);
        self.local_set(dst);
        self.emit_loop_step_end();
        Ok(())
    }

    fn emit_zero(&mut self, is_f32: bool) {
        if is_f32 {
            self.f32_const(0.0);
        } else {
            self.f64_const(0.0);
        }
    }

    /// Adds the element `off` bytes after the address on the stack to the
    /// number under it.
    fn emit_add_elem(&mut self, is_f32: bool, off: u8) {
        if is_f32 {
            self.code.extend_from_slice(&[0x2a, 0x02, off, 0x92]);
            self.emit_canon_f32();
        } else {
            self.code.extend_from_slice(&[0x2b, 0x03, off, 0xa0]);
            self.emit_canon_f64();
        }
    }

    /// A change of type, a square root or a test for a finite number.
    /// Gives whether `name` is one of them.
    fn emit_conversion(&mut self, name: &str, dst: u32, args: &[Reg]) -> bool {
        match name {
            "int_to_f64" => {
                if let Some(&x) = self.consts.ints.get(&args[0]) {
                    self.f64_const(x as f64);
                } else {
                    self.local_get(self.reg_local[args[0] as usize]);
                    self.code.push(0xb9);
                }
                self.local_set(dst);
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
                    self.code.push(0xb6);
                    self.emit_canon_f32();
                }
                self.local_set(dst);
            }
            "f32_to_f64" => {
                if let Some(&x) = self.consts.f32s.get(&args[0]) {
                    self.f64_const(f64::from(x));
                } else {
                    self.local_get(self.reg_local[args[0] as usize]);
                    self.code.push(0xbb);
                    self.emit_canon_f64();
                }
                self.local_set(dst);
            }
            "nat" => {
                self.local_get(self.reg_local[args[0] as usize]);
                self.local_set(dst);
            }
            "sqrt_f64" => {
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.push(0x9f);
                self.emit_canon_f64();
                self.local_set(dst);
            }
            "sqrt_f32" => {
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.push(0x91);
                self.emit_canon_f32();
                self.local_set(dst);
            }
            "is_finite_f64" => {
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.push(0xbd);
                self.i64_const(0x7ff0_0000_0000_0000);
                self.code.push(0x83);
                self.i64_const(0x7ff0_0000_0000_0000);
                self.code.push(0x52);
                self.local_set(dst);
            }
            "is_finite_f32" => {
                self.local_get(self.reg_local[args[0] as usize]);
                self.code.push(0xbc);
                self.i32_const(0x7f80_0000);
                self.code.push(0x71);
                self.i32_const(0x7f80_0000);
                self.code.push(0x47);
                self.local_set(dst);
            }
            _ => return false,
        }
        true
    }

    /// The built-ins made of `exp`.
    /// Gives whether `name` is one of them.
    fn emit_exp_family(&mut self, name: &str, dst: u32, args: &[Reg]) -> bool {
        match name {
            "silu_f64" | "sigmoid_f64" => {
                let x = self.reg_local[args[0] as usize];
                if name == "silu_f64" {
                    self.local_get(x);
                } else {
                    self.f64_const(1.0);
                }
                self.f64_const(1.0);
                self.f64_const(0.0);
                self.local_get(x);
                self.code.push(0xa1);
                self.emit_call_helper(HelperKind::ExpF64);
                self.code.extend_from_slice(&[0xa0, 0xa3]);
                self.local_set(dst);
            }
            "sign_f64" => {
                let x = self.reg_local[args[0] as usize];
                self.local_get(x);
                self.f64_const(0.0);
                self.code.push(0x61);
                self.local_get(x);
                self.local_get(x);
                self.code.extend_from_slice(&[0x62, 0x72, 0x04, super::F64]);
                self.local_get(x);
                self.code.push(0x05);
                self.f64_const(1.0);
                self.local_get(x);
                self.code.extend_from_slice(&[0xa6, 0x0b]);
                self.local_set(dst);
            }
            "exp2_f64" => {
                self.local_get(self.reg_local[args[0] as usize]);
                self.f64_const(std::f64::consts::LN_2);
                self.code.push(0xa2);
                self.emit_call_helper(HelperKind::ExpF64);
                self.local_set(dst);
            }
            "cbrt_f64" => {
                let x = self.reg_local[args[0] as usize];
                self.local_get(x);
                self.f64_const(0.0);
                self.code.extend_from_slice(&[0x61, 0x04, super::F64]);
                self.local_get(x);
                self.code.push(0x05);
                self.local_get(x);
                self.code.push(0x99);
                self.emit_call_helper(HelperKind::LnF64);
                self.f64_const(1.0 / 3.0);
                self.code.push(0xa2);
                self.emit_call_helper(HelperKind::ExpF64);
                self.local_get(x);
                self.code.extend_from_slice(&[0xa6, 0x0b]);
                self.local_set(dst);
            }
            "erf_f64" => {
                let x = self.reg_local[args[0] as usize];
                self.local_get(x);
                self.f64_const(0.0);
                self.local_get(x);
                self.code.push(0x99);
                self.local_get(x);
                self.code.extend_from_slice(&[0x99, 0xa2, 0xa1]);
                self.emit_call_helper(HelperKind::ExpF64);
                self.emit_call_helper(HelperKind::ErfF64);
                self.local_set(dst);
            }
            "gelu_f64" => {
                let x = self.reg_local[args[0] as usize];
                let c = std::f64::consts::FRAC_1_SQRT_2;
                self.f64_const(0.5);
                self.local_get(x);
                self.code.push(0xa2);
                self.f64_const(1.0);
                self.local_get(x);
                self.f64_const(c);
                self.code.push(0xa2);
                self.f64_const(0.0);
                self.local_get(x);
                self.f64_const(c);
                self.code.extend_from_slice(&[0xa2, 0x99]);
                self.local_get(x);
                self.f64_const(c);
                self.code.extend_from_slice(&[0xa2, 0x99, 0xa2, 0xa1]);
                self.emit_call_helper(HelperKind::ExpF64);
                self.emit_call_helper(HelperKind::ErfF64);
                self.code.extend_from_slice(&[0xa0, 0xa2]);
                self.local_set(dst);
            }
            "sinh_f64" => {
                let x = self.reg_local[args[0] as usize];
                self.local_get(x);
                self.f64_const(0.0);
                self.code.extend_from_slice(&[0x61, 0x04, super::F64]);
                self.local_get(x);
                self.code.push(0x05);
                self.f64_const(0.5);
                self.local_get(x);
                self.emit_call_helper(HelperKind::ExpF64);
                self.local_get(x);
                self.code.push(0x9a);
                self.emit_call_helper(HelperKind::ExpF64);
                self.code.extend_from_slice(&[0xa1, 0xa2, 0x0b]);
                self.local_set(dst);
            }
            "cosh_f64" => {
                let x = self.reg_local[args[0] as usize];
                self.f64_const(0.5);
                self.local_get(x);
                self.emit_call_helper(HelperKind::ExpF64);
                self.local_get(x);
                self.code.push(0x9a);
                self.emit_call_helper(HelperKind::ExpF64);
                self.code.extend_from_slice(&[0xa0, 0xa2]);
                self.local_set(dst);
            }
            "softplus_f64" => {
                let x = self.reg_local[args[0] as usize];
                self.local_get(x);
                self.f64_const(20.0);
                self.code.extend_from_slice(&[0x64, 0x04, super::F64]);
                self.local_get(x);
                self.code.push(0x05);
                self.f64_const(1.0);
                self.local_get(x);
                self.emit_call_helper(HelperKind::ExpF64);
                self.code.push(0xa0);
                self.emit_call_helper(HelperKind::LnF64);
                self.code.push(0x0b);
                self.local_set(dst);
            }
            "tanh_f64" => {
                let x = self.reg_local[args[0] as usize];
                self.local_get(x);
                self.local_get(x);
                self.code.extend_from_slice(&[0x62, 0x04, super::F64]);
                self.f64_const(f64::NAN);
                self.code.push(0x05);
                self.local_get(x);
                self.f64_const(20.0);
                self.code.extend_from_slice(&[0x66, 0x04, super::F64]);
                self.f64_const(1.0);
                self.code.push(0x05);
                self.local_get(x);
                self.f64_const(-20.0);
                self.code.extend_from_slice(&[0x65, 0x04, super::F64]);
                self.f64_const(-1.0);
                self.code.push(0x05);
                self.local_get(x);
                self.f64_const(0.0);
                self.code.extend_from_slice(&[0x63, 0x04, super::F64]);
                self.f64_const(0.0);
                self.local_get(x);
                self.code.extend_from_slice(&[0xa1, 0x05]);
                self.local_get(x);
                self.code.push(0x0b);
                self.f64_const(1.0e-4);
                self.code.extend_from_slice(&[0x63, 0x04, super::F64]);
                self.local_get(x);
                self.f64_const(1.0);
                self.local_get(x);
                self.local_get(x);
                self.code.push(0xa2);
                self.f64_const(1.0 / 3.0);
                self.code.extend_from_slice(&[0xa2, 0xa1, 0xa2, 0x05]);
                self.f64_const(2.0);
                self.local_get(x);
                self.code.push(0xa2);
                self.emit_call_helper(HelperKind::ExpF64);
                self.local_tee(dst);
                self.f64_const(1.0);
                self.code.push(0xa1);
                self.local_get(dst);
                self.f64_const(1.0);
                self.code
                    .extend_from_slice(&[0xa0, 0xa3, 0x0b, 0x0b, 0x0b, 0x0b]);
                self.local_set(dst);
            }
            _ => return false,
        }
        true
    }

    /// The built-ins made of `ln`, `atan2`, `sin` and `cos`.
    /// Gives whether `name` is one of them.
    fn emit_log_trig_pow(&mut self, name: &str, dst: u32, args: &[Reg]) -> bool {
        match name {
            "atan_f64" => {
                self.local_get(self.reg_local[args[0] as usize]);
                self.f64_const(1.0);
                self.emit_call_helper(HelperKind::Atan2F64);
                self.local_set(dst);
            }
            "asin_f64" | "acos_f64" => {
                let x = self.reg_local[args[0] as usize];
                if name == "asin_f64" {
                    self.local_get(x);
                }
                self.f64_const(1.0);
                self.local_get(x);
                self.local_get(x);
                self.code.extend_from_slice(&[0xa2, 0xa1, 0x9f]);
                if name == "acos_f64" {
                    self.local_get(x);
                }
                self.emit_call_helper(HelperKind::Atan2F64);
                self.local_set(dst);
            }
            "log2_f64" | "log10_f64" => {
                self.local_get(self.reg_local[args[0] as usize]);
                self.emit_call_helper(HelperKind::LnF64);
                self.f64_const(if name == "log2_f64" {
                    std::f64::consts::LOG2_E
                } else {
                    std::f64::consts::LOG10_E
                });
                self.code.push(0xa2);
                self.local_set(dst);
            }
            "tan_f64" => {
                let x = self.reg_local[args[0] as usize];
                self.local_get(x);
                self.emit_call_helper(HelperKind::SinF64);
                self.local_get(x);
                self.emit_call_helper(HelperKind::CosF64);
                self.code.push(0xa3);
                self.local_set(dst);
            }
            "expm1_f64" | "ln1p_f64" => {
                let x = self.reg_local[args[0] as usize];
                let is_exp = name == "expm1_f64";
                self.local_get(x);
                self.code.push(0x99);
                self.f64_const(1.0e-4);
                self.code.extend_from_slice(&[0x63, 0x04, super::F64]);
                self.local_get(x);
                self.f64_const(1.0);
                self.local_get(x);
                self.f64_const(0.5);
                self.local_get(x);
                self.f64_const(if is_exp { 1.0 / 6.0 } else { 1.0 / 3.0 });
                let op = if is_exp { 0xa0 } else { 0xa1 };
                self.code
                    .extend_from_slice(&[0xa2, op, 0xa2, op, 0xa2, 0x05]);
                if is_exp {
                    self.local_get(x);
                    self.emit_call_helper(HelperKind::ExpF64);
                    self.f64_const(1.0);
                    self.code.push(0xa1);
                } else {
                    self.f64_const(1.0);
                    self.local_get(x);
                    self.code.push(0xa0);
                    self.emit_call_helper(HelperKind::LnF64);
                }
                self.code.push(0x0b);
                self.local_set(dst);
            }
            "pow_f64" => {
                let (b, e) = (
                    self.reg_local[args[0] as usize],
                    self.reg_local[args[1] as usize],
                );
                self.local_get(e);
                self.f64_const(0.0);
                self.code.push(0x61);
                self.local_get(b);
                self.f64_const(1.0);
                self.code.extend_from_slice(&[0x61, 0x72, 0x04, super::F64]);
                self.f64_const(1.0);
                self.code.push(0x05);
                self.local_get(b);
                self.local_get(b);
                self.code.push(0x62);
                self.local_get(e);
                self.local_get(e);
                self.code.extend_from_slice(&[0x62, 0x72, 0x04, super::F64]);
                self.f64_const(f64::NAN);
                self.code.push(0x05);
                self.local_get(b);
                self.f64_const(0.0);
                self.code.extend_from_slice(&[0x61, 0x04, super::F64]);
                self.local_get(e);
                self.f64_const(0.0);
                self.code.extend_from_slice(&[0x64, 0x04, super::F64]);
                self.f64_const(0.0);
                self.code.push(0x05);
                self.f64_const(f64::INFINITY);
                self.code.extend_from_slice(&[0x0b, 0x05]);
                self.local_get(b);
                self.f64_const(0.0);
                self.code.extend_from_slice(&[0x63, 0x04, super::F64]);
                self.f64_const(f64::NAN);
                self.code.push(0x05);
                self.local_get(e);
                self.local_get(b);
                self.emit_call_helper(HelperKind::LnF64);
                self.code.push(0xa2);
                self.emit_call_helper(HelperKind::ExpF64);
                self.code.extend_from_slice(&[0x0b, 0x0b, 0x0b, 0x0b]);
                self.local_set(dst);
            }
            _ => return false,
        }
        true
    }

    /// A built-in, and the one NaN if its float is none. An instruction may
    /// give a NaN any sign, but for `abs`.
    pub(super) fn emit_prim(&mut self, d: Reg, name: &str, args: &[Reg]) -> Result<(), String> {
        self.emit_prim_as_is(d, name, args)?;
        let ty = &self.f.regs[d as usize];
        let sure = name.starts_with("abs_") || name.contains("_to_");
        if matches!(ty, Ty::F64 | Ty::F32) && !sure {
            let (dst, f64_mode) = (self.reg_local[d as usize], *ty == Ty::F64);
            self.local_get(dst);
            self.emit_canon(f64_mode);
            self.local_set(dst);
        }
        Ok(())
    }

    fn emit_prim_as_is(&mut self, d: Reg, name: &str, args: &[Reg]) -> Result<(), String> {
        let dst = self.reg_local[d as usize];
        if let Some(op) = one_arg_opcode(name) {
            self.local_get(self.reg_local[args[0] as usize]);
            self.code.push(op);
            self.local_set(dst);
            return Ok(());
        }
        if let Some(op) = two_arg_opcode(name) {
            self.local_get(self.reg_local[args[0] as usize]);
            self.local_get(self.reg_local[args[1] as usize]);
            // `copysign` takes a NaN as positive, also one that the host gave.
            match op {
                0x98 => self.emit_canon_f32(),
                0xa6 => self.emit_canon_f64(),
                _ => {}
            }
            self.code.push(op);
            self.local_set(dst);
            return Ok(());
        }
        // Direct 1-arg/2-arg helper calls
        if let Some((kind, arity)) = match name {
            "exp_f64" => Some((HelperKind::ExpF64, 1)),
            "ln_f64" => Some((HelperKind::LnF64, 1)),
            "sin_f64" => Some((HelperKind::SinF64, 1)),
            "cos_f64" => Some((HelperKind::CosF64, 1)),
            "atan2_f64" => Some((HelperKind::Atan2F64, 2)),
            "fma_f32" => Some((HelperKind::FmaF32, 3)),
            _ => None,
        } {
            for &a in &args[..arity] {
                self.local_get(self.reg_local[a as usize]);
            }
            self.emit_call_helper(kind);
            self.local_set(dst);
            return Ok(());
        }
        if self.emit_float_clamp_lerp_smooth_hypot(name, d, args, name.ends_with("_f64"))
            || self.emit_conversion(name, dst, args)
            || self.emit_exp_family(name, dst, args)
            || self.emit_log_trig_pow(name, dst, args)
        {
            return Ok(());
        }
        match name {
            "zeros" => self.emit_zeros(d, args)?,
            "fill" => self.emit_fill(d, args)?,
            "fin" => self.emit_fin(d, args)?,
            "sum" | "sum_f32" => self.emit_sum(d, args)?,
            "threefry" | "threefry_f64" => {
                self.local_get(self.reg_local[args[0] as usize]);
                self.local_get(self.reg_local[args[1] as usize]);
                self.emit_call_helper(HelperKind::Threefry);
                self.local_set(dst);
                self.emit_fault_propagate()?;
                if name == "threefry_f64" {
                    self.local_get(dst);
                    self.emit_call_helper(HelperKind::U64x4ToF64x4);
                    self.local_set(dst);
                }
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

/// The instruction that is a built-in of one argument.
fn one_arg_opcode(name: &str) -> Option<u8> {
    Some(match name {
        "nat_to_f64" => 0xba,
        "nat_to_f32" => 0xb5,
        "abs_f32" => 0x8b,
        "ceil_f32" => 0x8d,
        "floor_f32" => 0x8e,
        "trunc_f32" => 0x8f,
        "nearest_f32" => 0x90,
        "abs_f64" => 0x99,
        "ceil_f64" => 0x9b,
        "floor_f64" => 0x9c,
        "trunc_f64" => 0x9d,
        "nearest_f64" => 0x9e,
        _ => return None,
    })
}

/// The instruction that is a built-in of two arguments.
fn two_arg_opcode(name: &str) -> Option<u8> {
    Some(match name {
        "min_f32" => 0x96,
        "max_f32" => 0x97,
        "copysign_f32" => 0x98,
        "min_f64" => 0xa4,
        "max_f64" => 0xa5,
        "copysign_f64" => 0xa6,
        // `i64.add`, `i64.sub` and `i64.mul` are modulo 2^64.
        "wrapping_add" => 0x7c,
        "wrapping_sub" => 0x7d,
        "wrapping_mul" => 0x7e,
        _ => return None,
    })
}
