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

enum SimpleKind {
    IoUnit,
    Io1Ref,
    Io1Val,
    Io2Ref,
    Pure1Ref,
    Pure1Val,
    Pure2Ref,
}

const SIMPLE_PRIMS: &[(&str, &str, SimpleKind)] = &[
    ("args", "cli_args", SimpleKind::IoUnit),
    ("read_stdin", "read_stdin", SimpleKind::IoUnit),
    ("cwd", "fs_cwd", SimpleKind::IoUnit),
    ("now_epoch_ms", "ruchy_th_now_epoch_ms", SimpleKind::IoUnit),
    ("now_utc_iso", "ruchy_th_now_utc_iso", SimpleKind::IoUnit),
    (
        "now_monotonic_ms",
        "ruchy_th_now_monotonic_ms",
        SimpleKind::IoUnit,
    ),
    ("print", "rt.print", SimpleKind::Io1Ref),
    ("eprint", "eprint", SimpleKind::Io1Ref),
    ("read_file", "read_file", SimpleKind::Io1Ref),
    ("secret_file", "read_file", SimpleKind::Io1Ref),
    ("secret_env", "secret_env", SimpleKind::Io1Ref),
    ("env_var", "public_env", SimpleKind::Io1Ref),
    ("read_tty_secret", "read_tty_secret", SimpleKind::Io1Ref),
    ("remove_file", "remove_file", SimpleKind::Io1Ref),
    ("path_exists", "fs_path_exists", SimpleKind::Io1Ref),
    ("is_file", "fs_is_file", SimpleKind::Io1Ref),
    ("is_dir", "fs_is_dir", SimpleKind::Io1Ref),
    ("list_dir", "fs_list_dir", SimpleKind::Io1Ref),
    ("mkdir_p", "fs_mkdir_p", SimpleKind::Io1Ref),
    ("realpath", "fs_realpath", SimpleKind::Io1Ref),
    ("mktemp_dir", "fs_mktemp_dir", SimpleKind::Io1Ref),
    ("remove_temp_dir", "fs_remove_temp_dir", SimpleKind::Io1Ref),
    ("file_size", "fs_file_size", SimpleKind::Io1Ref),
    ("is_symlink", "fs_is_symlink", SimpleKind::Io1Ref),
    ("is_executable", "fs_is_executable", SimpleKind::Io1Ref),
    ("walk_dir", "fs_walk_dir", SimpleKind::Io1Ref),
    ("parse_int", "ruchy_str_parse_int", SimpleKind::Io1Ref),
    ("sha256_file", "ruchy_th_sha256_file", SimpleKind::Io1Ref),
    ("sleep_ms", "ruchy_th_sleep_ms", SimpleKind::Io1Val),
    ("exit", "exit_process", SimpleKind::Io1Val),
    ("write_file", "write_file", SimpleKind::Io2Ref),
    ("append_file", "append_file", SimpleKind::Io2Ref),
    ("copy_file", "fs_copy_file", SimpleKind::Io2Ref),
    ("rename_file", "fs_rename_file", SimpleKind::Io2Ref),
    ("exec", "proc_exec", SimpleKind::Io2Ref),
    ("exec_ok", "proc_exec_ok", SimpleKind::Io2Ref),
    ("json_get", "json_get", SimpleKind::Io2Ref),
    ("str_lines", "ruchy_str_lines", SimpleKind::Pure1Ref),
    ("str_trim", "ruchy_str_trim", SimpleKind::Pure1Ref),
    ("sha256_str", "ruchy_th_sha256_str", SimpleKind::Pure1Ref),
    (
        "path_dirname",
        "ruchy_str_path_dirname",
        SimpleKind::Pure1Ref,
    ),
    (
        "path_basename",
        "ruchy_str_path_basename",
        SimpleKind::Pure1Ref,
    ),
    ("path_ext", "ruchy_str_path_ext", SimpleKind::Pure1Ref),
    ("int_to_str", "ruchy_str_int_to_str", SimpleKind::Pure1Val),
    ("nat_to_str", "ruchy_str_nat_to_str", SimpleKind::Pure1Val),
    ("str_split", "ruchy_str_split", SimpleKind::Pure2Ref),
    ("str_join", "ruchy_str_join", SimpleKind::Pure2Ref),
    ("str_contains", "ruchy_str_contains", SimpleKind::Pure2Ref),
    (
        "str_starts_with",
        "ruchy_str_starts_with",
        SimpleKind::Pure2Ref,
    ),
    ("str_ends_with", "ruchy_str_ends_with", SimpleKind::Pure2Ref),
    ("path_join", "ruchy_str_path_join", SimpleKind::Pure2Ref),
    (
        "str_match_glob",
        "ruchy_str_match_glob",
        SimpleKind::Pure2Ref,
    ),
    ("secret.matches", "matches", SimpleKind::Pure2Ref),
];

const UNARY_EXPR: &[(&str, &str, &str)] = &[
    (
        "sum",
        "{ let xs = ",
        "; let mut t = 0.0f64; for x in xs.iter() { t += *x; } t }",
    ),
    (
        "sum_f32",
        "{ let xs = ",
        "; let mut t = 0.0f32; for x in xs.iter() { t += *x; } if t.is_nan() { f32::from_bits(0x7fc0_0000) } else { t } }",
    ),
    ("zeros", "zeros(", ")?"),
    ("int_to_f64", "(", " as f64)"),
    ("nat_to_f64", "(", " as f64)"),
    ("f64_to_f32", "(", " as f32)"),
    ("nat_to_f32", "(", " as f32)"),
    ("f32_to_f64", "f64::from(", ")"),
    (
        "sqrt_f64",
        "{ let r = (",
        ").sqrt(); if r.is_nan() { f64::from_bits(0x7ff8_0000_0000_0000) } else { r } }",
    ),
    (
        "sqrt_f32",
        "{ let r = (",
        ").sqrt(); if r.is_nan() { f32::from_bits(0x7fc0_0000) } else { r } }",
    ),
    (
        "is_finite_f64",
        "((",
        ").to_bits() & 0x7ff0_0000_0000_0000) != 0x7ff0_0000_0000_0000",
    ),
    (
        "is_finite_f32",
        "((",
        ").to_bits() & 0x7f80_0000) != 0x7f80_0000",
    ),
    ("abs_f64", "(", ").abs()"),
    ("abs_f32", "(", ").abs()"),
    ("floor_f64", "(", ").floor()"),
    ("floor_f32", "(", ").floor()"),
    ("ceil_f64", "(", ").ceil()"),
    ("ceil_f32", "(", ").ceil()"),
    ("trunc_f64", "(", ").trunc()"),
    ("trunc_f32", "(", ").trunc()"),
    ("nearest_f64", "(", ").round_ties_even()"),
    ("nearest_f32", "(", ").round_ties_even()"),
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
        if let Some((_, func, kind)) = SIMPLE_PRIMS.iter().find(|(n, ..)| *n == name) {
            return match kind {
                SimpleKind::IoUnit => self.io(&format!("{{ let _ = {}; {func}() }}", arg(0)?), ret),
                SimpleKind::Io1Ref => self.io(&format!("{func}(&{})", arg(0)?), ret),
                SimpleKind::Io1Val => self.io(&format!("{func}({})", arg(0)?), ret),
                SimpleKind::Io2Ref => self.io(
                    &format!(
                        "{{ let a = {}; let b = {}; {func}(&a, &b) }}",
                        arg(0)?,
                        arg(1)?
                    ),
                    ret,
                ),
                SimpleKind::Pure1Ref => Ok(format!("{func}(&{})", arg(0)?)),
                SimpleKind::Pure1Val => Ok(format!("{func}({})", arg(0)?)),
                SimpleKind::Pure2Ref => Ok(format!(
                    "{{ let a = {}; let b = {}; {func}(&a, &b) }}",
                    arg(0)?,
                    arg(1)?
                )),
            };
        }
        if let Some((_, pre, suf)) = UNARY_EXPR.iter().find(|(n, ..)| *n == name) {
            return Ok([*pre, arg(0)?.as_str(), *suf].concat());
        }
        Ok(match name {
            "map" => format!(
                "{{ let g = {}; let xs = {}; let mut out = Vec::new(); for x in xs.iter() {{ out.push((g.0)(rt, x.clone())?); }} Rc::new(out) }}",
                arg(0)?, arg(1)?
            ),
            "fold" => format!(
                "{{ let g = {}; let mut acc = {}; let xs = {}; for x in xs.iter() {{ acc = (g.0)(rt, acc, x.clone())?; }} acc }}",
                arg(0)?, arg(1)?, arg(2)?
            ),
            "fill" => format!("fill({}, {})?", arg(0)?, arg(1)?),
            "fin" => format!("{{ let xs = {}; let i = {}; at(i128::from(i), xs.len())?; i }}", arg(0)?, arg(1)?),
            "nat" => arg(0)?.clone(),
            "wrapping_add" | "wrapping_sub" | "wrapping_mul" => format!("{}.{name}({})", arg(0)?, arg(1)?),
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
            "chmod_mode" => self.io(&format!("{{ let p = {}; let m = {}; fs_chmod_mode(&p, m) }}", arg(0)?, arg(1)?), ret)?,
            "pipe" => self.io(&format!("{{ let p1 = {}; let a1 = {}; let p2 = {}; let a2 = {}; proc_pipe(&p1, &a1, &p2, &a2) }}", arg(0)?, arg(1)?, arg(2)?, arg(3)?), ret)?,
            "exec_timeout" => self.io(&format!("{{ let ms = {}; let prog = {}; let args = {}; proc_exec_timeout(ms, &prog, &args) }}", arg(0)?, arg(1)?, arg(2)?), ret)?,
            "exec_with" | "exec_with_secrets" => self.emit_exec_with(name, args, tys.len(), ret)?,
            "str_replace" => format!("{{ let s = {}; let from = {}; let to = {}; ruchy_str_replace(&s, &from, &to) }}", arg(0)?, arg(1)?, arg(2)?),
            "str_slice" => format!("{{ let s = {}; let start = {}; let end = {}; ruchy_str_slice(&s, start, end) }}", arg(0)?, arg(1)?, arg(2)?),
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

    fn emit_exec_with(&mut self, name: &str, args: &[String], arity: usize, ret: &Ty) -> R<String> {
        let with_secrets = name == "exec_with_secrets";
        let expected = if with_secrets { 6 } else { 5 };
        if args.len() != arity || args.len() < expected {
            return Err(format!("`{name}` is given too few values"));
        }
        let mut body = String::from("{ let prog = ");
        body.push_str(&args[0]);
        body.push_str("; let args = ");
        body.push_str(&args[1]);
        body.push_str("; let cwd = ");
        body.push_str(&args[2]);
        body.push_str("; let env_raw = ");
        body.push_str(&args[3]);
        body.push_str("; let env_pairs: Vec<(Rc<str>, Rc<str>)> = env_raw.iter().map(|p| (p.0.clone(), p.1.clone())).collect(); ");
        if with_secrets {
            body.push_str("let sec_raw = ");
            body.push_str(&args[4]);
            body.push_str("; let sec_pairs: Vec<(Rc<str>, Rc<str>)> = sec_raw.iter().map(|p| (p.0.clone(), p.1.clone())).collect(); let stdin_data = ");
            body.push_str(&args[5]);
            body.push_str("; proc_exec_with_secrets(&prog, &args, &cwd, &env_pairs, &sec_pairs, &stdin_data) }");
        } else {
            body.push_str("let stdin_data = ");
            body.push_str(&args[4]);
            body.push_str("; proc_exec_with(&prog, &args, &cwd, &env_pairs, &stdin_data) }");
        }
        self.io(&body, ret)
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
