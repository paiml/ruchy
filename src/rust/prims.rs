//! Built-in (`Op::Prim`) Rust code generation for `Emit`.

use super::{bare, Emit, NOT_YET, R};
use crate::ir::Reg;
use crate::types::Ty;

fn fmt_call(func: &str, spec: &str, args: &[String], arity: usize) -> R<String> {
    if args.len() != arity {
        return Err(format!("`{func}` is given too few values"));
    }
    let mut parts = Vec::new();
    for tok in spec.split(',') {
        if tok.is_empty() {
            continue;
        }
        if tok == "false" || tok == "true" {
            parts.push(tok.to_string());
        } else if let Some(rest) = tok.strip_prefix('&') {
            let idx: usize = rest.parse().unwrap();
            let a = args
                .get(idx)
                .ok_or_else(|| format!("`{func}` is given too few values"))?;
            // A copy made to be looked at is not needed.
            parts.push(format!("&{}", a.strip_suffix(".clone()").unwrap_or(a)));
        } else {
            let idx: usize = tok.parse().unwrap();
            let a = args
                .get(idx)
                .ok_or_else(|| format!("`{func}` is given too few values"))?;
            parts.push(a.clone());
        }
    }
    Ok(format!("{func}({})", parts.join(", ")))
}

/// Which arguments of the built-in `name` are vectors its kernel only reads,
/// if it is one whose `Ok` is a vector: see `lent`.
pub(super) fn lends(name: &str) -> Option<Vec<usize>> {
    let (_, _, spec, kind) = CALL_TABLE.iter().find(|(n, ..)| *n == name)?;
    let read = spec.split(',').filter_map(|word| word.strip_prefix('&'));
    let read = read.filter_map(|k| k.parse().ok()).collect();
    matches!(kind, ResKind::Solve).then_some(read)
}

/// Which `SolveError` the pair `e` of a kernel stands for, by its variants.
fn solve_error(error: &str) -> String {
    format!("match e {{ (0, _) => {error}::V0(), (1, k) => {error}::V1(k), (2, _) => {error}::V2(), (3, k) => {error}::V3(k), _ => {error}::V4() }}")
}

enum ResKind {
    Solve,
    FftPair,
    FftVec,
    Sparse,
    Tensor,
    Knn,
}

const CALL_TABLE: &[(&str, &str, &str, ResKind)] = &[
    ("cholesky", "cholesky_f64", "&0,1", ResKind::Solve),
    (
        "cholesky_solve",
        "cholesky_solve_f64",
        "&0,&2,1",
        ResKind::Solve,
    ),
    ("cholesky_f32", "cholesky_f32", "&0,1", ResKind::Solve),
    (
        "cholesky_solve_f32",
        "cholesky_solve_f32",
        "&0,&2,1",
        ResKind::Solve,
    ),
    ("lu_solve", "lu_solve_f32", "&0,&2,1", ResKind::Solve),
    ("lu_l", "lu_l_f32", "&0,1", ResKind::Solve),
    ("lu_u", "lu_u_f32", "&0,1", ResKind::Solve),
    ("lu_p", "lu_p_f32", "&0,1", ResKind::Solve),
    ("qr_r", "qr_r_f32", "&0,1,2", ResKind::Solve),
    ("qr_q", "qr_q_f32", "&0,1,2", ResKind::Solve),
    ("qr_solve", "qr_solve_f32", "&0,1,2,&3", ResKind::Solve),
    ("syrk", "syrk_f32", "&0,1,2,3,4,&5", ResKind::Solve),
    ("syr2k", "syr2k_f32", "&0,&1,2,3,4,5,&6", ResKind::Solve),
    ("trmm", "trmm_f32", "&0,1,2,3,&4", ResKind::Solve),
    ("symm", "symm_f32", "&0,&1,2,3,4,5,&6", ResKind::Solve),
    ("fft", "fft_f32", "&0,&1,false", ResKind::FftPair),
    ("ifft", "fft_f32", "&0,&1,true", ResKind::FftPair),
    ("dft", "dft_f32", "&0,&1,2", ResKind::FftPair),
    ("fft2", "fft2_f32", "&0,&1,2,3", ResKind::FftPair),
    ("fft3", "fft3_f32", "&0,&1,2,3,4,false", ResKind::FftPair),
    ("ifft3", "fft3_f32", "&0,&1,2,3,4,true", ResKind::FftPair),
    (
        "fft_batched",
        "fft_batched_f32",
        "&0,&1,2,3,4",
        ResKind::FftPair,
    ),
    ("rfft", "rfft_f32", "&0", ResKind::FftPair),
    ("irfft", "irfft_f32", "&0,&1,2", ResKind::FftVec),
    ("csr", "csr_f32", "0,1,&2,&3,&4", ResKind::Sparse),
    (
        "sparse_identity",
        "sparse_identity_f32",
        "0",
        ResKind::Sparse,
    ),
    (
        "sparse_dense",
        "sparse_dense_f32",
        "0,1,&2,&3,&4",
        ResKind::Sparse,
    ),
    ("spmm", "spmm_f32", "0,1,&2,&3,&4,&5,6", ResKind::Sparse),
    (
        "spgemm",
        "spgemm_f32",
        "0,1,&2,&3,&4,5,6,&7,&8,&9",
        ResKind::Sparse,
    ),
    (
        "masked",
        "masked_f32",
        "0,1,&2,&3,&4,&5,&6",
        ResKind::Sparse,
    ),
    (
        "observed_counts",
        "observed_counts_f32",
        "0,1,&2,&3,&4,&5,&6",
        ResKind::Sparse,
    ),
    (
        "filter_columns",
        "filter_columns_f32",
        "0,1,&2,&3,&4,&5,&6,7",
        ResKind::Sparse,
    ),
    (
        "column_means",
        "column_means_f32",
        "0,1,&2,&3,&4,&5,&6",
        ResKind::Sparse,
    ),
    (
        "sparse_column_means",
        "sparse_column_means_f32",
        "0,1,&2,&3,&4",
        ResKind::Sparse,
    ),
    ("tensor", "tensor_f32", "&0,&1", ResKind::Tensor),
    ("reshape", "reshape_f32", "&0,&1,&2", ResKind::Tensor),
    ("matmul", "matmul_f32", "&0,&1,&2,&3", ResKind::Tensor),
    (
        "batch_matmul",
        "batch_matmul_f32",
        "&0,&1,&2,&3",
        ResKind::Tensor,
    ),
    ("outer", "outer_f32", "&0,&1,&2,&3", ResKind::Tensor),
    ("trace", "trace_f32", "&0,&1", ResKind::Tensor),
    ("einsum", "einsum_f32", "&0,&1,&2,&3,&4", ResKind::Tensor),
    ("knn_graph", "knn_graph_f32", "&0,1,2,3", ResKind::Knn),
];

impl<'m> Emit<'m> {
    /// A call of a built-in: `args` are expressions that own their
    /// values, of the types `tys`, and the result has type `ret`.
    pub(super) fn prim(
        &mut self,
        name: &str,
        args: &[String],
        tys: &[&Ty],
        ret: &Ty,
        lent: bool,
    ) -> R<String> {
        let arg = |k: usize| -> R<&String> {
            args.get(k)
                .filter(|_| args.len() == tys.len())
                .ok_or_else(|| format!("`{name}` is given too few values"))
        };
        if let Some((_, func, spec, kind)) = CALL_TABLE.iter().find(|(n, ..)| *n == name) {
            let call = fmt_call(func, spec, args, tys.len())?;
            return match kind {
                ResKind::Solve if lent => Ok(format!("{call}?")),
                ResKind::Solve => self.solve_result(&call, ret),
                ResKind::FftPair => self.fft_result(&call, ret, true),
                ResKind::FftVec => self.fft_result(&call, ret, false),
                ResKind::Sparse => self.sparse_result(&call, ret),
                ResKind::Tensor => self.tensor_result(&call, ret),
                ResKind::Knn => self.knn_result(&call, ret),
            };
        }
        Ok(match name {
            "sum" => format!(
                "{{ let xs = {}; let mut t = 0.0f64; for x in xs.iter() {{ t += *x; }} t }}",
                arg(0)?
            ),
            "map" => format!(
                "{{ let g = {}; let xs = {}; let mut out = Vec::new(); for x in xs.iter() {{ out.push((g.0)(rt, x.clone())?); }} Rc::new(out) }}",
                arg(0)?, arg(1)?
            ),
            "fold" => format!(
                "{{ let g = {}; let mut acc = {}; let xs = {}; for x in xs.iter() {{ acc = (g.0)(rt, acc, x.clone())?; }} acc }}",
                arg(0)?, arg(1)?, arg(2)?
            ),
            "zeros" => format!("zeros({})?", arg(0)?),
            "fill" => format!("fill({}, {})?", arg(0)?, arg(1)?),
            "fin" => format!("{{ let xs = {}; let i = {}; at(i128::from(i), xs.len())?; i }}", arg(0)?, arg(1)?),
            "nat" => arg(0)?.clone(),
            "int_to_f64" | "nat_to_f64" => format!("({} as f64)", arg(0)?),
            "f64_to_f32" | "nat_to_f32" => format!("({} as f32)", arg(0)?),
            "f32_to_f64" => format!("f64::from({})", arg(0)?),
            "wrapping_add" | "wrapping_sub" | "wrapping_mul" => format!("{}.{name}({})", arg(0)?, arg(1)?),
            "sum_f32" => format!(
                "{{ let xs = {}; let mut t = 0.0f32; for x in xs.iter() {{ t += *x; }} if t.is_nan() {{ f32::from_bits(0x7fc0_0000) }} else {{ t }} }}",
                arg(0)?
            ),
            "sqrt_f64" => format!("{{ let r = ({}).sqrt(); if r.is_nan() {{ f64::from_bits(0x7ff8_0000_0000_0000) }} else {{ r }} }}", arg(0)?),
            "sqrt_f32" => format!("{{ let r = ({}).sqrt(); if r.is_nan() {{ f32::from_bits(0x7fc0_0000) }} else {{ r }} }}", arg(0)?),
            "is_finite_f64" => format!("(({}).to_bits() & 0x7ff0_0000_0000_0000) != 0x7ff0_0000_0000_0000", arg(0)?),
            "is_finite_f32" => format!("(({}).to_bits() & 0x7f80_0000) != 0x7f80_0000", arg(0)?),
            "abs_f64" | "abs_f32" => format!("({}).abs()", arg(0)?),
            "floor_f64" | "floor_f32" => format!("({}).floor()", arg(0)?),
            "ceil_f64" | "ceil_f32" => format!("({}).ceil()", arg(0)?),
            "trunc_f64" | "trunc_f32" => format!("({}).trunc()", arg(0)?),
            "nearest_f64" | "nearest_f32" => format!("({}).round_ties_even()", arg(0)?),
            // A NaN counts as positive: `rustc` and the machine choose the
            // sign of one that is computed.
            "copysign_f64" | "copysign_f32" => {
                let float = &name[9..];
                format!(
                    "{{ let x: {float} = {}; let sign: {float} = {}; x.copysign(if sign.is_nan() {{ 1.0 }} else {{ sign }}) }}",
                    arg(0)?,
                    arg(1)?
                )
            }
            "exp_f64" | "ln_f64" | "sin_f64" | "cos_f64" | "tanh_f64" | "atan_f64"
            | "asin_f64" | "acos_f64" | "sinh_f64" | "cosh_f64" | "log2_f64" | "log10_f64"
            | "tan_f64" | "expm1_f64" | "ln1p_f64" | "sigmoid_f64" | "softplus_f64"
            | "exp2_f64" | "cbrt_f64" | "erf_f64" | "gelu_f64" | "silu_f64" | "sign_f64"
            | "relu_f64" | "relu_f32" => format!("det_{name}({})", arg(0)?),
            "atan2_f64" | "hypot_f64" | "hypot_f32" | "pow_f64" | "min_f64" | "max_f64"
            | "min_f32" | "max_f32" => format!("det_{name}({}, {})", arg(0)?, arg(1)?),
            "clamp_f64" | "lerp_f64" | "smoothstep_f64" | "clamp_f32" | "lerp_f32"
            | "smoothstep_f32" | "fma_f32" => format!("det_{name}({}, {}, {})", arg(0)?, arg(1)?, arg(2)?),
            "print" => self.io(&format!("rt.print(&{})", arg(0)?), ret)?,
            "eprint" => self.io(&format!("eprint(&{})", arg(0)?), ret)?,
            "read_file" | "secret_file" => self.io(&format!("read_file(&{})", arg(0)?), ret)?,
            "secret_env" => self.io(&format!("secret_env(&{})", arg(0)?), ret)?,
            "env_var" => self.io(&format!("public_env(&{})", arg(0)?), ret)?,
            "args" => self.io(&format!("{{ let _ = {}; cli_args() }}", arg(0)?), ret)?,
            "read_stdin" => self.io(&format!("{{ let _ = {}; read_stdin() }}", arg(0)?), ret)?,
            "read_tty_secret" => self.io(&format!("read_tty_secret(&{})", arg(0)?), ret)?,
            "write_file" => self.io(&format!("{{ let path = {}; let text = {}; write_file(&path, &text) }}", arg(0)?, arg(1)?), ret)?,
            "append_file" => self.io(&format!("{{ let path = {}; let text = {}; append_file(&path, &text) }}", arg(0)?, arg(1)?), ret)?,
            "remove_file" => self.io(&format!("remove_file(&{})", arg(0)?), ret)?,
            "path_exists" => self.io(&format!("fs_path_exists(&{})", arg(0)?), ret)?,
            "is_file" => self.io(&format!("fs_is_file(&{})", arg(0)?), ret)?,
            "is_dir" => self.io(&format!("fs_is_dir(&{})", arg(0)?), ret)?,
            "list_dir" => self.io(&format!("fs_list_dir(&{})", arg(0)?), ret)?,
            "mkdir_p" => self.io(&format!("fs_mkdir_p(&{})", arg(0)?), ret)?,
            "cwd" => self.io(&format!("{{ let _ = {}; fs_cwd() }}", arg(0)?), ret)?,
            "realpath" => self.io(&format!("fs_realpath(&{})", arg(0)?), ret)?,
            "mktemp_dir" => self.io(&format!("fs_mktemp_dir(&{})", arg(0)?), ret)?,
            "remove_temp_dir" => self.io(&format!("fs_remove_temp_dir(&{})", arg(0)?), ret)?,
            "file_size" => self.io(&format!("fs_file_size(&{})", arg(0)?), ret)?,
            "is_symlink" => self.io(&format!("fs_is_symlink(&{})", arg(0)?), ret)?,
            "is_executable" => self.io(&format!("fs_is_executable(&{})", arg(0)?), ret)?,
            "chmod_mode" => self.io(&format!("{{ let p = {}; let m = {}; fs_chmod_mode(&p, m) }}", arg(0)?, arg(1)?), ret)?,
            "copy_file" => self.io(&format!("{{ let s = {}; let d = {}; fs_copy_file(&s, &d) }}", arg(0)?, arg(1)?), ret)?,
            "rename_file" => self.io(&format!("{{ let s = {}; let d = {}; fs_rename_file(&s, &d) }}", arg(0)?, arg(1)?), ret)?,
            "walk_dir" => self.io(&format!("fs_walk_dir(&{})", arg(0)?), ret)?,
            "exit" => self.io(&format!("exit_process({})", arg(0)?), ret)?,
            "exec" => self.io(&format!("{{ let prog = {}; let args = {}; proc_exec(&prog, &args) }}", arg(0)?, arg(1)?), ret)?,
            "exec_ok" => self.io(&format!("{{ let prog = {}; let args = {}; proc_exec_ok(&prog, &args) }}", arg(0)?, arg(1)?), ret)?,
            "pipe" => self.io(&format!("{{ let p1 = {}; let a1 = {}; let p2 = {}; let a2 = {}; proc_pipe(&p1, &a1, &p2, &a2) }}", arg(0)?, arg(1)?, arg(2)?, arg(3)?), ret)?,
            "exec_timeout" => self.io(&format!("{{ let ms = {}; let prog = {}; let args = {}; proc_exec_timeout(ms, &prog, &args) }}", arg(0)?, arg(1)?, arg(2)?), ret)?,
            "exec_with" => self.io(
                &format!(
                    "{{ let prog = {}; let args = {}; let cwd = {}; let env_raw = {}; let env_pairs: Vec<(Rc<str>, Rc<str>)> = env_raw.iter().map(|p| (p.0.clone(), p.1.clone())).collect(); let stdin_data = {}; proc_exec_with(&prog, &args, &cwd, &env_pairs, &stdin_data) }}",
                    arg(0)?, arg(1)?, arg(2)?, arg(3)?, arg(4)?
                ),
                ret,
            )?,
            "json_get" => self.io(&format!("{{ let src = {}; let path = {}; json_get(&src, &path) }}", arg(0)?, arg(1)?), ret)?,
            "str_split" => format!("{{ let s = {}; let sep = {}; ruchy_str_split(&s, &sep) }}", arg(0)?, arg(1)?),
            "str_lines" => format!("ruchy_str_lines(&{})", arg(0)?),
            "str_join" => format!("{{ let sep = {}; let xs = {}; ruchy_str_join(&sep, &xs) }}", arg(0)?, arg(1)?),
            "str_trim" => format!("ruchy_str_trim(&{})", arg(0)?),
            "str_contains" => format!("{{ let s = {}; let needle = {}; ruchy_str_contains(&s, &needle) }}", arg(0)?, arg(1)?),
            "str_starts_with" => format!("{{ let s = {}; let prefix = {}; ruchy_str_starts_with(&s, &prefix) }}", arg(0)?, arg(1)?),
            "str_ends_with" => format!("{{ let s = {}; let suffix = {}; ruchy_str_ends_with(&s, &suffix) }}", arg(0)?, arg(1)?),
            "str_replace" => format!("{{ let s = {}; let from = {}; let to = {}; ruchy_str_replace(&s, &from, &to) }}", arg(0)?, arg(1)?, arg(2)?),
            "str_slice" => format!("{{ let s = {}; let start = {}; let end = {}; ruchy_str_slice(&s, start, end) }}", arg(0)?, arg(1)?, arg(2)?),
            "parse_int" => self.io(&format!("ruchy_str_parse_int(&{})", arg(0)?), ret)?,
            "secret.matches" => format!("{{ let secret = {}; let public = {}; matches(&secret, &public) }}", arg(0)?, arg(1)?),
            "trsm" => {
                let (tri_ty, diag_ty) = (self.made(tys[3]), self.made(tys[4]));
                self.solve_result(
                    &format!(
                        "trsm_f32(&{}, {}, {}, matches!(&*{}, {tri_ty}::V1()), matches!(&*{}, {diag_ty}::V0()), &{})",
                        arg(0)?, arg(1)?, arg(2)?, arg(3)?, arg(4)?, arg(5)?
                    ),
                    ret,
                )?
            }
            "philox" => {
                let opt = self.made(ret);
                format!(
                    "{{ match philox4x32_10(&{}, &{})? {{ None => Rc::new({opt}::V0()), Some(v) => Rc::new({opt}::V1(v)) }} }}",
                    arg(0)?, arg(1)?
                )
            }
            "threefry" => format!("threefry4x64_20(&{}, &{})?", arg(0)?, arg(1)?),
            "threefry_f64" => format!("threefry4x64_20_f64(&{}, &{})?", arg(0)?, arg(1)?),
            _ => return Err(format!("{NOT_YET} `{name}`")),
        })
    }

    fn result_args<'a>(ret: &'a Ty, msg: &str) -> R<(&'a Ty, &'a Ty)> {
        match bare(ret) {
            Ty::Named(_, args) if args.len() == 2 => Ok((&args[0], &args[1])),
            _ => Err(msg.to_string()),
        }
    }

    fn solve_result(&mut self, call: &str, ret: &Ty) -> R<String> {
        let (_, failed) =
            Self::result_args(ret, "a solve built-in gives a value that is no `Result`")?;
        let (result, error) = (self.made(ret), solve_error(&self.made(failed)));
        Ok(format!(
            "{{ match {call}? {{ Ok(v) => Rc::new({result}::V0(Rc::new(v))), Err(e) => Rc::new({result}::V1(Rc::new({error}))) }} }}"
        ))
    }

    /// Whether the result in `r{a}` is of the variant `v`: see `lent`.
    pub(super) fn lent_is(a: Reg, v: u32) -> String {
        format!("r{a}.{}()", if v == 0 { "is_ok" } else { "is_err" })
    }

    /// The field of the variant `v` of the result in `r{a}`, of type `t`.
    pub(super) fn lent_field(&mut self, t: &Ty, a: Reg, v: u32) -> R<String> {
        let (_, failed) = Self::result_args(t, "a value that is no `Result` is lent")?;
        let other = "return Err(Box::new(Fault::Internal(\"a field of another variant\")))";
        Ok(if v == 0 {
            format!("match &r{a} {{ Ok(x) => x, Err(_) => {other} }}")
        } else {
            let error = solve_error(&self.made(failed));
            format!("match r{a} {{ Err(e) => Rc::new({error}), Ok(_) => {other} }}")
        })
    }

    fn fft_result(&mut self, call: &str, ret: &Ty, pair: bool) -> R<String> {
        let (ok_ty, failed) =
            Self::result_args(ret, "an FFT built-in gives a value that is no `Result`")?;
        let (result, error) = (self.made(ret), self.made(failed));
        let ok_arm = if pair {
            let p = self.made(ok_ty);
            format!("Ok((a, b)) => Rc::new({result}::V0({p}(a, b)))")
        } else {
            format!("Ok(v) => Rc::new({result}::V0(v))")
        };
        Ok(format!(
            "{{ match {call}? {{ {ok_arm}, Err((0, _)) => Rc::new({result}::V1(Rc::new({error}::V0()))), Err((1, n)) => Rc::new({result}::V1(Rc::new({error}::V1(n)))), Err((_, _)) => Rc::new({result}::V1(Rc::new({error}::V2()))) }} }}"
        ))
    }

    fn tensor_result(&mut self, call: &str, ret: &Ty) -> R<String> {
        let (ok_ty, failed) = Self::result_args(ret, "tensor built-in must return Result")?;
        let (res, err) = (self.made(ret), self.made(failed));
        let ok_arm = if matches!(bare(ok_ty), Ty::Tuple(_)) {
            let tup = self.made(ok_ty);
            format!("Ok((a, b)) => Rc::new({res}::V0({tup}(a, b)))")
        } else {
            format!("Ok(v) => Rc::new({res}::V0(v))")
        };
        Ok(format!(
            "{{ match {call}? {{ {ok_arm}, Err(tag) => {{ let e = match tag {{ 0 => {err}::V0(), 1 => {err}::V1(), 2 => {err}::V2(), _ => {err}::V3() }}; Rc::new({res}::V1(Rc::new(e))) }} }} }}"
        ))
    }

    fn knn_result(&mut self, call: &str, ret: &Ty) -> R<String> {
        let (ok_ty, failed) = Self::result_args(ret, "knn built-in must return Result")?;
        let (res, tup, err) = (self.made(ret), self.made(ok_ty), self.made(failed));
        Ok(format!(
            "{{ match {call}? {{ Ok((a, b, c)) => Rc::new({res}::V0({tup}(a, b, c))), Err((tag, arg)) => {{ let e = match tag {{ 0 => {err}::V0(), 1 => {err}::V1(), 2 => {err}::V2(), 3 => {err}::V3(), 4 => {err}::V4(arg), 5 => {err}::V5(arg), _ => {err}::V6() }}; Rc::new({res}::V1(Rc::new(e))) }} }} }}"
        ))
    }

    fn sparse_result(&mut self, call: &str, ret: &Ty) -> R<String> {
        let (ok_ty, failed) = Self::result_args(ret, "sparse built-in must return Result")?;
        let (res, err) = (self.made(ret), self.made(failed));
        let ok_arm = match bare(ok_ty) {
            Ty::Tuple(ts) if ts.len() == 6 => {
                let tup = self.made(ok_ty);
                format!("Ok((a, b, c, d, e, f)) => Rc::new({res}::V0({tup}(a, b, c, d, e, f)))")
            }
            Ty::Tuple(_) => {
                let tup = self.made(ok_ty);
                format!("Ok((a, b, c)) => Rc::new({res}::V0({tup}(a, b, c)))")
            }
            _ => format!("Ok(v) => Rc::new({res}::V0(v))"),
        };
        Ok(format!(
            "{{ match {call}? {{ {ok_arm}, Err((tag, arg)) => {{ let e = match tag {{ 0 => {err}::V0(), 1 => {err}::V1(), 2 => {err}::V2(), 3 => {err}::V3(), 4 => {err}::V4(), 5 => {err}::V5(), _ => {err}::V6(arg) }}; Rc::new({res}::V1(Rc::new(e))) }} }} }}"
        ))
    }

    fn io(&mut self, call: &str, ret: &Ty) -> R<String> {
        let (ok_ty, failed) =
            Self::result_args(ret, "an `io` built-in gives a value that is no `Result`")?;
        let (result, error) = (self.made(ret), self.made(failed));
        let ok_arm = match bare(ok_ty) {
            Ty::Tuple(ts) if ts.is_empty() => {
                let unit = self.made(ok_ty);
                format!("Ok(()) => Rc::new({result}::V0({unit}()))")
            }
            Ty::Tuple(ts) if ts.len() == 3 => {
                let tup = self.made(ok_ty);
                format!("Ok((a, b, c)) => Rc::new({result}::V0({tup}(a, b, c)))")
            }
            _ => format!("Ok(n) => Rc::new({result}::V0(n))"),
        };
        Ok(format!(
            "{{ match {call}? {{ {ok_arm}, Err(0) => Rc::new({result}::V1(Rc::new({error}::V0()))), Err(1) => Rc::new({result}::V1(Rc::new({error}::V1()))), Err(2) => Rc::new({result}::V1(Rc::new({error}::V2()))), Err(_) => Rc::new({result}::V1(Rc::new({error}::V3()))) }} }}"
        ))
    }
}
