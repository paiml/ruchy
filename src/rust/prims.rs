//! Built-in (`Op::Prim`) Rust code generation for `Emit`.

use super::{bare, Emit, NOT_YET, R};
use crate::types::Ty;

impl<'m> Emit<'m> {
    /// A call of a built-in: `args` are expressions that own their
    /// values, of the types `tys`, and the result has type `ret`.
    pub(super) fn prim(&mut self, name: &str, args: &[String], tys: &[&Ty], ret: &Ty) -> R<String> {
        let arg = |k: usize| -> R<&String> {
            let found = args.get(k).filter(|_| args.len() == tys.len());
            found.ok_or_else(|| format!("`{name}` is given too few values"))
        };
        Ok(match name {
            "sum" => format!(
                "{{ let xs = {}; let mut t = 0.0f64; for x in xs.iter() {{ t += *x; }} t }}",
                arg(0)?
            ),
            "map" => format!(
                "{{ let g = {}; let xs = {}; let mut out = Vec::new(); \
                 for x in xs.iter() {{ out.push((g.0)(rt, x.clone())?); }} Rc::new(out) }}",
                arg(0)?,
                arg(1)?
            ),
            "fold" => format!(
                "{{ let g = {}; let mut acc = {}; let xs = {}; \
                 for x in xs.iter() {{ acc = (g.0)(rt, acc, x.clone())?; }} acc }}",
                arg(0)?,
                arg(1)?,
                arg(2)?
            ),
            "zeros" => format!("zeros({})?", arg(0)?),
            "fill" => format!("fill({}, {})?", arg(0)?, arg(1)?),
            "fin" => format!(
                "{{ let xs = {}; let i = {}; at(i128::from(i), xs.len())?; i }}",
                arg(0)?,
                arg(1)?
            ),
            "nat" => arg(0)?.clone(),
            "int_to_f64" => format!("({} as f64)", arg(0)?),
            "f64_to_f32" => format!("({} as f32)", arg(0)?),
            "f32_to_f64" => format!("f64::from({})", arg(0)?),
            "nat_to_f64" => format!("({} as f64)", arg(0)?),
            "nat_to_f32" => format!("({} as f32)", arg(0)?),
            "sum_f32" => format!(
                "{{ let xs = {}; let mut t = 0.0f32; for x in xs.iter() {{ t += *x; }} if t.is_nan() {{ f32::from_bits(0x7fc0_0000) }} else {{ t }} }}",
                arg(0)?
            ),
            "sqrt_f64" => format!("{{ let r = ({}).sqrt(); if r.is_nan() {{ f64::from_bits(0x7ff8_0000_0000_0000) }} else {{ r }} }}", arg(0)?),
            "sqrt_f32" => format!("{{ let r = ({}).sqrt(); if r.is_nan() {{ f32::from_bits(0x7fc0_0000) }} else {{ r }} }}", arg(0)?),
            "is_finite_f64" => format!("(({}).to_bits() & 0x7ff0_0000_0000_0000) != 0x7ff0_0000_0000_0000", arg(0)?),
            "is_finite_f32" => format!("(({}).to_bits() & 0x7f80_0000) != 0x7f80_0000", arg(0)?),
            "exp_f64" => format!("det_exp_f64({})", arg(0)?),
            "ln_f64" => format!("det_ln_f64({})", arg(0)?),
            "sin_f64" => format!("det_sin_f64({})", arg(0)?),
            "cos_f64" => format!("det_cos_f64({})", arg(0)?),
            "tanh_f64" => format!("det_tanh_f64({})", arg(0)?),
            "abs_f64" => format!("({}).abs()", arg(0)?),
            "floor_f64" => format!("({}).floor()", arg(0)?),
            "ceil_f64" => format!("({}).ceil()", arg(0)?),
            "trunc_f64" => format!("({}).trunc()", arg(0)?),
            "nearest_f64" => format!("({}).round_ties_even()", arg(0)?),
            "atan2_f64" => format!("det_atan2_f64({}, {})", arg(0)?, arg(1)?),
            "atan_f64" => format!("det_atan_f64({})", arg(0)?),
            "asin_f64" => format!("det_asin_f64({})", arg(0)?),
            "acos_f64" => format!("det_acos_f64({})", arg(0)?),
            "sinh_f64" => format!("det_sinh_f64({})", arg(0)?),
            "cosh_f64" => format!("det_cosh_f64({})", arg(0)?),
            "log2_f64" => format!("det_log2_f64({})", arg(0)?),
            "log10_f64" => format!("det_log10_f64({})", arg(0)?),
            "tan_f64" => format!("det_tan_f64({})", arg(0)?),
            "hypot_f64" => format!("det_hypot_f64({}, {})", arg(0)?, arg(1)?),
            "expm1_f64" => format!("det_expm1_f64({})", arg(0)?),
            "ln1p_f64" => format!("det_ln1p_f64({})", arg(0)?),
            "sigmoid_f64" => format!("det_sigmoid_f64({})", arg(0)?),
            "softplus_f64" => format!("det_softplus_f64({})", arg(0)?),
            "clamp_f64" => format!("det_clamp_f64({}, {}, {})", arg(0)?, arg(1)?, arg(2)?),
            "lerp_f64" => format!("det_lerp_f64({}, {}, {})", arg(0)?, arg(1)?, arg(2)?),
            "smoothstep_f64" => format!("det_smoothstep_f64({}, {}, {})", arg(0)?, arg(1)?, arg(2)?),
            "abs_f32" => format!("({}).abs()", arg(0)?),
            "ceil_f32" => format!("({}).ceil()", arg(0)?),
            "floor_f32" => format!("({}).floor()", arg(0)?),
            "trunc_f32" => format!("({}).trunc()", arg(0)?),
            "nearest_f32" => format!("({}).round_ties_even()", arg(0)?),
            "min_f32" => format!("det_min_f32({}, {})", arg(0)?, arg(1)?),
            "max_f32" => format!("det_max_f32({}, {})", arg(0)?, arg(1)?),
            "copysign_f32" => format!("({}).copysign({})", arg(0)?, arg(1)?),
            "clamp_f32" => format!("det_clamp_f32({}, {}, {})", arg(0)?, arg(1)?, arg(2)?),
            "lerp_f32" => format!("det_lerp_f32({}, {}, {})", arg(0)?, arg(1)?, arg(2)?),
            "smoothstep_f32" => format!("det_smoothstep_f32({}, {}, {})", arg(0)?, arg(1)?, arg(2)?),
            "hypot_f32" => format!("det_hypot_f32({}, {})", arg(0)?, arg(1)?),
            "exp2_f64" => format!("det_exp2_f64({})", arg(0)?),
            "cbrt_f64" => format!("det_cbrt_f64({})", arg(0)?),
            "erf_f64" => format!("det_erf_f64({})", arg(0)?),
            "gelu_f64" => format!("det_gelu_f64({})", arg(0)?),
            "silu_f64" => format!("det_silu_f64({})", arg(0)?),
            "sign_f64" => format!("det_sign_f64({})", arg(0)?),
            "relu_f64" => format!("det_relu_f64({})", arg(0)?),
            "relu_f32" => format!("det_relu_f32({})", arg(0)?),
            "pow_f64" => format!("det_pow_f64({}, {})", arg(0)?, arg(1)?),
            "min_f64" => format!("det_min_f64({}, {})", arg(0)?, arg(1)?),
            "max_f64" => format!("det_max_f64({}, {})", arg(0)?, arg(1)?),
            "copysign_f64" => format!("({}).copysign({})", arg(0)?, arg(1)?),
            "print" => self.io(&format!("rt.print(&{})", arg(0)?), ret)?,
            "read_file" | "secret_file" => self.io(&format!("read_file(&{})", arg(0)?), ret)?,
            "secret_env" => self.io(&format!("secret_env(&{})", arg(0)?), ret)?,
            "write_file" => {
                let call = format!(
                    "{{ let path = {}; let text = {}; write_file(&path, &text) }}",
                    arg(0)?,
                    arg(1)?
                );
                self.io(&call, ret)?
            }
            "secret.matches" => format!(
                "{{ let secret = {}; let public = {}; matches(&secret, &public) }}",
                arg(0)?,
                arg(1)?
            ),
            "cholesky" => {
                self.solve_result(&format!("cholesky_f64(&{}, {})", arg(0)?, arg(1)?), ret)?
            }
            "cholesky_solve" => self.solve_result(
                &format!(
                    "cholesky_solve_f64(&{}, &{}, {})",
                    arg(0)?,
                    arg(2)?,
                    arg(1)?
                ),
                ret,
            )?,
            "cholesky_f32" => {
                self.solve_result(&format!("cholesky_f32(&{}, {})", arg(0)?, arg(1)?), ret)?
            }
            "cholesky_solve_f32" => self.solve_result(
                &format!(
                    "cholesky_solve_f32(&{}, &{}, {})",
                    arg(0)?,
                    arg(2)?,
                    arg(1)?
                ),
                ret,
            )?,
            "lu_solve" => self.solve_result(
                &format!("lu_solve_f32(&{}, &{}, {})", arg(0)?, arg(2)?, arg(1)?),
                ret,
            )?,
            "lu_l" => self.solve_result(&format!("lu_l_f32(&{}, {})", arg(0)?, arg(1)?), ret)?,
            "lu_u" => self.solve_result(&format!("lu_u_f32(&{}, {})", arg(0)?, arg(1)?), ret)?,
            "lu_p" => self.solve_result(&format!("lu_p_f32(&{}, {})", arg(0)?, arg(1)?), ret)?,
            "qr_r" => self.solve_result(
                &format!("qr_r_f32(&{}, {}, {})", arg(0)?, arg(1)?, arg(2)?),
                ret,
            )?,
            "qr_q" => self.solve_result(
                &format!("qr_q_f32(&{}, {}, {})", arg(0)?, arg(1)?, arg(2)?),
                ret,
            )?,
            "qr_solve" => self.solve_result(
                &format!(
                    "qr_solve_f32(&{}, {}, {}, &{})",
                    arg(0)?,
                    arg(1)?,
                    arg(2)?,
                    arg(3)?
                ),
                ret,
            )?,
            "syrk" => self.solve_result(
                &format!(
                    "syrk_f32(&{}, {}, {}, {}, {}, &{})",
                    arg(0)?,
                    arg(1)?,
                    arg(2)?,
                    arg(3)?,
                    arg(4)?,
                    arg(5)?
                ),
                ret,
            )?,
            "syr2k" => self.solve_result(
                &format!(
                    "syr2k_f32(&{}, &{}, {}, {}, {}, {}, &{})",
                    arg(0)?,
                    arg(1)?,
                    arg(2)?,
                    arg(3)?,
                    arg(4)?,
                    arg(5)?,
                    arg(6)?
                ),
                ret,
            )?,
            "trmm" => self.solve_result(
                &format!(
                    "trmm_f32(&{}, {}, {}, {}, &{})",
                    arg(0)?,
                    arg(1)?,
                    arg(2)?,
                    arg(3)?,
                    arg(4)?
                ),
                ret,
            )?,
            "symm" => self.solve_result(
                &format!(
                    "symm_f32(&{}, &{}, {}, {}, {}, {}, &{})",
                    arg(0)?,
                    arg(1)?,
                    arg(2)?,
                    arg(3)?,
                    arg(4)?,
                    arg(5)?,
                    arg(6)?
                ),
                ret,
            )?,
            "trsm" => {
                let tri_ty = self.made(tys[3]);
                let diag_ty = self.made(tys[4]);
                self.solve_result(
                    &format!(
                        "trsm_f32(&{}, {}, {}, matches!(&*{}, {tri_ty}::V1()), matches!(&*{}, {diag_ty}::V0()), &{})",
                        arg(0)?,
                        arg(1)?,
                        arg(2)?,
                        arg(3)?,
                        arg(4)?,
                        arg(5)?
                    ),
                    ret,
                )?
            }
            "fft" => {
                self.fft_pair_result(&format!("fft_f32(&{}, &{}, false)", arg(0)?, arg(1)?), ret)?
            }
            "ifft" => {
                self.fft_pair_result(&format!("fft_f32(&{}, &{}, true)", arg(0)?, arg(1)?), ret)?
            }
            "dft" => self.fft_pair_result(
                &format!("dft_f32(&{}, &{}, {})", arg(0)?, arg(1)?, arg(2)?),
                ret,
            )?,
            "fft2" => self.fft_pair_result(
                &format!(
                    "fft2_f32(&{}, &{}, {}, {})",
                    arg(0)?,
                    arg(1)?,
                    arg(2)?,
                    arg(3)?
                ),
                ret,
            )?,
            "fft3" => self.fft_pair_result(
                &format!(
                    "fft3_f32(&{}, &{}, {}, {}, {}, false)",
                    arg(0)?,
                    arg(1)?,
                    arg(2)?,
                    arg(3)?,
                    arg(4)?
                ),
                ret,
            )?,
            "ifft3" => self.fft_pair_result(
                &format!(
                    "fft3_f32(&{}, &{}, {}, {}, {}, true)",
                    arg(0)?,
                    arg(1)?,
                    arg(2)?,
                    arg(3)?,
                    arg(4)?
                ),
                ret,
            )?,
            "fft_batched" => self.fft_pair_result(
                &format!(
                    "fft_batched_f32(&{}, &{}, {}, {}, {})",
                    arg(0)?,
                    arg(1)?,
                    arg(2)?,
                    arg(3)?,
                    arg(4)?
                ),
                ret,
            )?,
            "rfft" => self.fft_pair_result(&format!("rfft_f32(&{})", arg(0)?), ret)?,
            "irfft" => self.fft_vec_result(
                &format!("irfft_f32(&{}, &{}, {})", arg(0)?, arg(1)?, arg(2)?),
                ret,
            )?,
            "csr" => self.sparse_result(
                &format!(
                    "csr_f32({}, {}, &{}, &{}, &{})",
                    arg(0)?,
                    arg(1)?,
                    arg(2)?,
                    arg(3)?,
                    arg(4)?
                ),
                ret,
            )?,
            "sparse_identity" => {
                self.sparse_result(&format!("sparse_identity_f32({})", arg(0)?), ret)?
            }
            "sparse_dense" => self.sparse_result(
                &format!(
                    "sparse_dense_f32({}, {}, &{}, &{}, &{})",
                    arg(0)?,
                    arg(1)?,
                    arg(2)?,
                    arg(3)?,
                    arg(4)?
                ),
                ret,
            )?,
            "spmm" => self.sparse_result(
                &format!(
                    "spmm_f32({}, {}, &{}, &{}, &{}, &{}, {})",
                    arg(0)?,
                    arg(1)?,
                    arg(2)?,
                    arg(3)?,
                    arg(4)?,
                    arg(5)?,
                    arg(6)?
                ),
                ret,
            )?,
            "spgemm" => self.sparse_result(
                &format!(
                    "spgemm_f32({}, {}, &{}, &{}, &{}, {}, {}, &{}, &{}, &{})",
                    arg(0)?,
                    arg(1)?,
                    arg(2)?,
                    arg(3)?,
                    arg(4)?,
                    arg(5)?,
                    arg(6)?,
                    arg(7)?,
                    arg(8)?,
                    arg(9)?
                ),
                ret,
            )?,
            "tensor" => {
                self.tensor_result(&format!("tensor_f32(&{}, &{})", arg(0)?, arg(1)?), ret)?
            }
            "reshape" => self.tensor_result(
                &format!("reshape_f32(&{}, &{}, &{})", arg(0)?, arg(1)?, arg(2)?),
                ret,
            )?,
            "matmul" => self.tensor_result(
                &format!(
                    "matmul_f32(&{}, &{}, &{}, &{})",
                    arg(0)?,
                    arg(1)?,
                    arg(2)?,
                    arg(3)?
                ),
                ret,
            )?,
            "batch_matmul" => self.tensor_result(
                &format!(
                    "batch_matmul_f32(&{}, &{}, &{}, &{})",
                    arg(0)?,
                    arg(1)?,
                    arg(2)?,
                    arg(3)?
                ),
                ret,
            )?,
            "outer" => self.tensor_result(
                &format!(
                    "outer_f32(&{}, &{}, &{}, &{})",
                    arg(0)?,
                    arg(1)?,
                    arg(2)?,
                    arg(3)?
                ),
                ret,
            )?,
            "trace" => {
                self.tensor_result(&format!("trace_f32(&{}, &{})", arg(0)?, arg(1)?), ret)?
            }
            "einsum" => self.tensor_result(
                &format!(
                    "einsum_f32(&{}, &{}, &{}, &{}, &{})",
                    arg(0)?,
                    arg(1)?,
                    arg(2)?,
                    arg(3)?,
                    arg(4)?
                ),
                ret,
            )?,
            "masked" => self.sparse_result(
                &format!(
                    "masked_f32({}, {}, &{}, &{}, &{}, &{}, &{})",
                    arg(0)?,
                    arg(1)?,
                    arg(2)?,
                    arg(3)?,
                    arg(4)?,
                    arg(5)?,
                    arg(6)?
                ),
                ret,
            )?,
            "observed_counts" => self.sparse_result(
                &format!(
                    "observed_counts_f32({}, {}, &{}, &{}, &{}, &{}, &{})",
                    arg(0)?,
                    arg(1)?,
                    arg(2)?,
                    arg(3)?,
                    arg(4)?,
                    arg(5)?,
                    arg(6)?
                ),
                ret,
            )?,
            "filter_columns" => self.sparse_result(
                &format!(
                    "filter_columns_f32({}, {}, &{}, &{}, &{}, &{}, &{}, {})",
                    arg(0)?,
                    arg(1)?,
                    arg(2)?,
                    arg(3)?,
                    arg(4)?,
                    arg(5)?,
                    arg(6)?,
                    arg(7)?
                ),
                ret,
            )?,
            "column_means" => self.sparse_result(
                &format!(
                    "column_means_f32({}, {}, &{}, &{}, &{}, &{}, &{})",
                    arg(0)?,
                    arg(1)?,
                    arg(2)?,
                    arg(3)?,
                    arg(4)?,
                    arg(5)?,
                    arg(6)?
                ),
                ret,
            )?,
            "sparse_column_means" => self.sparse_result(
                &format!(
                    "sparse_column_means_f32({}, {}, &{}, &{}, &{})",
                    arg(0)?,
                    arg(1)?,
                    arg(2)?,
                    arg(3)?,
                    arg(4)?
                ),
                ret,
            )?,
            "knn_graph" => self.knn_result(
                &format!(
                    "knn_graph_f32(&{}, {}, {}, {})",
                    arg(0)?,
                    arg(1)?,
                    arg(2)?,
                    arg(3)?
                ),
                ret,
            )?,
            "philox" => {
                let opt = self.made(ret);
                format!(
                    "{{ match philox4x32_10(&{}, &{})? {{ None => Rc::new({opt}::V0()), Some(v) => Rc::new({opt}::V1(v)) }} }}",
                    arg(0)?,
                    arg(1)?
                )
            }
            "threefry" => format!("threefry4x64_20(&{}, &{})?", arg(0)?, arg(1)?),
            "threefry_f64" => format!("threefry4x64_20_f64(&{}, &{})?", arg(0)?, arg(1)?),
            _ => return Err(format!("{NOT_YET} `{name}`")),
        })
    }

    /// A linear-algebra built-in: its `Result a SolveError` from `(code, index)`.
    fn solve_result(&mut self, call: &str, ret: &Ty) -> R<String> {
        let failed = match bare(ret) {
            Ty::Named(_, args) => args.get(1),
            _ => None,
        };
        let Some(failed) = failed else {
            return Err("a solve built-in gives a value that is no `Result`".to_string());
        };
        let (result, error) = (self.made(ret), self.made(failed));
        Ok(format!(
            "{{ match {call}? {{              Ok(v) => Rc::new({result}::V0(v)),              Err((0, _)) => Rc::new({result}::V1(Rc::new({error}::V0()))),              Err((1, k)) => Rc::new({result}::V1(Rc::new({error}::V1(k)))),              Err((2, _)) => Rc::new({result}::V1(Rc::new({error}::V2()))),              Err((3, k)) => Rc::new({result}::V1(Rc::new({error}::V3(k)))),              Err((_, _)) => Rc::new({result}::V1(Rc::new({error}::V4()))) }} }}"
        ))
    }

    /// An FFT built-in returning `Result (Vec f32 ?, Vec f32 ?) FftError`.
    fn fft_pair_result(&mut self, call: &str, ret: &Ty) -> R<String> {
        let (ok_ty, failed) = match bare(ret) {
            Ty::Named(_, args) if args.len() == 2 => (&args[0], &args[1]),
            _ => return Err("an FFT built-in gives a value that is no `Result`".to_string()),
        };
        let (result, pair, error) = (self.made(ret), self.made(ok_ty), self.made(failed));
        Ok(format!(
            "{{ match {call}? {{              Ok((a, b)) => Rc::new({result}::V0({pair}(a, b))),              Err((0, _)) => Rc::new({result}::V1(Rc::new({error}::V0()))),              Err((1, n)) => Rc::new({result}::V1(Rc::new({error}::V1(n)))),              Err((_, _)) => Rc::new({result}::V1(Rc::new({error}::V2()))) }} }}"
        ))
    }

    /// An FFT built-in returning `Result (Vec f32 ?) FftError`.
    fn tensor_result(&mut self, call: &str, ret: &Ty) -> R<String> {
        let Ty::Named(_, args) = bare(ret) else {
            return Err("tensor built-in must return Result".to_string());
        };
        let res = self.made(ret);
        let err = self.made(&args[1]);
        let ok_arm = if matches!(bare(&args[0]), Ty::Tuple(_)) {
            let tup = self.made(&args[0]);
            format!("Ok((a, b)) => Rc::new({res}::V0({tup}(a, b)))")
        } else {
            format!("Ok(v) => Rc::new({res}::V0(v))")
        };
        Ok(format!(
            "{{ match {call}? {{ {ok_arm}, Err(tag) => {{ let e = match tag {{ 0 => {err}::V0(), 1 => {err}::V1(), 2 => {err}::V2(), _ => {err}::V3() }}; Rc::new({res}::V1(Rc::new(e))) }} }} }}"
        ))
    }

    fn knn_result(&mut self, call: &str, ret: &Ty) -> R<String> {
        let Ty::Named(_, args) = bare(ret) else {
            return Err("knn built-in must return Result".to_string());
        };
        let res = self.made(ret);
        let tup = self.made(&args[0]);
        let err = self.made(&args[1]);
        Ok(format!(
            "{{ match {call}? {{ Ok((a, b, c)) => Rc::new({res}::V0({tup}(a, b, c))), Err((tag, arg)) => {{ let e = match tag {{ 0 => {err}::V0(), 1 => {err}::V1(), 2 => {err}::V2(), 3 => {err}::V3(), 4 => {err}::V4(arg), 5 => {err}::V5(arg), _ => {err}::V6() }}; Rc::new({res}::V1(Rc::new(e))) }} }} }}"
        ))
    }

    fn sparse_result(&mut self, call: &str, ret: &Ty) -> R<String> {
        let Ty::Named(_, args) = bare(ret) else {
            return Err("sparse built-in must return Result".to_string());
        };
        let res = self.made(ret);
        let err = self.made(&args[1]);
        let ok_arm = match bare(&args[0]) {
            Ty::Tuple(ts) if ts.len() == 6 => {
                let tup = self.made(&args[0]);
                format!("Ok((a, b, c, d, e, f)) => Rc::new({res}::V0({tup}(a, b, c, d, e, f)))")
            }
            Ty::Tuple(_) => {
                let tup = self.made(&args[0]);
                format!("Ok((a, b, c)) => Rc::new({res}::V0({tup}(a, b, c)))")
            }
            _ => format!("Ok(v) => Rc::new({res}::V0(v))"),
        };
        Ok(format!(
            "{{ match {call}? {{ {ok_arm}, Err((tag, arg)) => {{ let e = match tag {{ 0 => {err}::V0(), 1 => {err}::V1(), 2 => {err}::V2(), 3 => {err}::V3(), 4 => {err}::V4(), 5 => {err}::V5(), _ => {err}::V6(arg) }}; Rc::new({res}::V1(Rc::new(e))) }} }} }}"
        ))
    }

    fn fft_vec_result(&mut self, call: &str, ret: &Ty) -> R<String> {
        let failed = match bare(ret) {
            Ty::Named(_, args) => args.get(1),
            _ => None,
        };
        let Some(failed) = failed else {
            return Err("an FFT built-in gives a value that is no `Result`".to_string());
        };
        let (result, error) = (self.made(ret), self.made(failed));
        Ok(format!(
            "{{ match {call}? {{              Ok(v) => Rc::new({result}::V0(v)),              Err((0, _)) => Rc::new({result}::V1(Rc::new({error}::V0()))),              Err((1, n)) => Rc::new({result}::V1(Rc::new({error}::V1(n)))),              Err((_, _)) => Rc::new({result}::V1(Rc::new({error}::V2()))) }} }}"
        ))
    }

    /// An `io` built-in: its `Result a IoError` from what the runtime
    /// gives for `call`.
    fn io(&mut self, call: &str, ret: &Ty) -> R<String> {
        let failed = match bare(ret) {
            Ty::Named(_, args) => args.get(1),
            _ => None,
        };
        let Some(failed) = failed else {
            return Err("an `io` built-in gives a value that is no `Result`".to_string());
        };
        let (result, error) = (self.made(ret), self.made(failed));
        Ok(format!(
            "{{ match {call}? {{ \
             Ok(n) => Rc::new({result}::V0(n)), \
             Err(0) => Rc::new({result}::V1(Rc::new({error}::V0()))), \
             Err(1) => Rc::new({result}::V1(Rc::new({error}::V1()))), \
             Err(2) => Rc::new({result}::V1(Rc::new({error}::V2()))), \
             Err(_) => Rc::new({result}::V1(Rc::new({error}::V3()))) }} }}"
        ))
    }
}
