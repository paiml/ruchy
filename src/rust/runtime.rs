//! On-demand Rust runtime snippets assembled for transpiled output.

use super::{aprender, fft, rand, sparse, tensor};

const RUNTIME_CORE: &str = r##"use std::io::Write;
enum Fault { Overflow, DivideByZero, Index { index: i128, len: usize }, Depth, Registers, Requires(&'static str), Ensures(&'static str), Memory, Internal(&'static str) }
impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Fault::Overflow => write!(f, "the result of integer arithmetic does not fit"),
            Fault::DivideByZero => write!(f, "division by zero"),
            Fault::Index { index, len } => write!(f, "index {index} is outside a vector of length {len}"),
            Fault::Depth => write!(f, "more than {MAX_CALL_DEPTH} calls in progress"),
            Fault::Registers => write!(f, "the calls in progress hold more than {MAX_STACK_REGISTERS} registers"),
            Fault::Requires(name) => write!(f, "a `requires` of `{name}` does not hold"),
            Fault::Ensures(name) => write!(f, "an `ensures` of `{name}` does not hold"),
            Fault::Memory => write!(f, "a vector is too large to allocate"),
            Fault::Internal(msg) => write!(f, "internal: {msg}"),
        }
    }
}
struct Rt { depth: usize, regs: usize, out: std::io::Stdout }
impl Rt {
    fn enter(&mut self, nregs: usize) -> Result<(), Fault> {
        if self.depth >= MAX_CALL_DEPTH { return Err(Fault::Depth); }
        if nregs > MAX_STACK_REGISTERS - self.regs { return Err(Fault::Registers); }
        self.depth += 1; self.regs += nregs; Ok(())
    }
}
"##;

/// Demand-driven I/O helpers (emitted only when I/O built-ins or `rt.print` are used).
const RUNTIME_IO: &str = r##"
impl Rt {
    /// The number of bytes written, or the index of the `IoError`.
    fn print(&mut self, line: &str) -> Result<Result<u64, u32>, Fault> {
        let mut out = self.out.lock();
        let done = out.write_all(line.as_bytes()).and_then(|()| out.write_all(b"\n"));
        match done {
            Ok(()) => Ok(Ok(line.len().saturating_add(1) as u64)),
            Err(e) => refused(&e),
        }
    }
}

/// What a built-in gives for an error of the system: the index of the
/// `IoError`.
fn refused<T>(e: &std::io::Error) -> Result<Result<T, u32>, Fault> {
    use std::io::ErrorKind;
    Ok(Err(match e.kind() {
        ErrorKind::NotFound => 0,
        ErrorKind::PermissionDenied => 1,
        ErrorKind::InvalidData => 2,
        ErrorKind::OutOfMemory => return Err(Fault::Memory),
        _ => 3,
    }))
}

/// `read_file` and `secret_file`: the whole file as text.
fn read_file(path: &str) -> Result<Result<Rc<str>, u32>, Fault> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) => return refused(&e),
    };
    Ok(match String::from_utf8(bytes) {
        Ok(text) => Ok(Rc::from(text)),
        Err(_) => Err(2),
    })
}

/// `write_file`: the number of bytes written.
fn write_file(path: &str, text: &str) -> Result<Result<u64, u32>, Fault> {
    match std::fs::write(path, text) {
        Ok(()) => Ok(Ok(text.len() as u64)),
        Err(e) => refused(&e),
    }
}

/// `secret_env`: the variable of the environment with this name.
fn secret_env(name: &str) -> Result<Result<Rc<str>, u32>, Fault> {
    // The standard library panics on a name it cannot look up.
    if name.is_empty() || name.contains(|c| c == '=' || c == '\0') {
        return Ok(Err(0));
    }
    Ok(match std::env::var_os(name).map(std::ffi::OsString::into_string) {
        None => Err(0),
        Some(Err(_)) => Err(2),
        Some(Ok(value)) => Ok(Rc::from(value)),
    })
}
"##;

const RUNTIME_MATCHES: &str = r##"
/// `secret.matches`: whether the two texts are the same. Every byte of
/// `public` is compared, whatever the earlier ones gave.
fn matches(secret: &str, public: &str) -> bool {
    use std::hint::black_box;
    let (secret, public) = (secret.as_bytes(), public.as_bytes());
    let mut differ = u8::from(secret.len() != public.len());
    for (i, byte) in public.iter().enumerate() {
        let other = if secret.is_empty() { 0 } else { secret[i % secret.len()] };
        differ = black_box(differ | (byte ^ other));
    }
    black_box(differ) == 0
}
"##;

const RUNTIME_WHOLE: &str = r##"
macro_rules! whole {
    ($div:ident, $rem:ident, $t:ty) => {
        fn $div(x: $t, y: $t) -> Result<$t, Fault> {
            if y == 0 { return Err(Fault::DivideByZero); }
            x.checked_div(y).ok_or(Fault::Overflow)
        }
        fn $rem(x: $t, y: $t) -> Result<$t, Fault> {
            if y == 0 { return Err(Fault::DivideByZero); }
            x.checked_rem(y).ok_or(Fault::Overflow)
        }
    };
}
whole!(div_i64, rem_i64, i64);
whole!(div_u64, rem_u64, u64);
"##;

const RUNTIME_AT: &str = r##"
fn at(index: i128, len: usize) -> Result<usize, Fault> {
    match usize::try_from(index) {
        Ok(at) if at < len => Ok(at),
        _ => Err(Fault::Index { index, len }),
    }
}
"##;

const RUNTIME_ZEROS: &str = r##"
fn zeros(n: u64) -> Result<Rc<Vec<f64>>, Fault> {
    let n = usize::try_from(n).map_err(|_| Fault::Memory)?;
    let mut out = Vec::new();
    out.try_reserve_exact(n).map_err(|_| Fault::Memory)?;
    out.resize(n, 0.0);
    Ok(Rc::new(out))
}
"##;

const RUNTIME_FILL: &str = r##"
fn fill<T: Clone>(n: u64, v: T) -> Result<Rc<Vec<T>>, Fault> {
    let n = usize::try_from(n).map_err(|_| Fault::Memory)?;
    if std::mem::size_of::<T>() == 0 {
        Vec::<u8>::new().try_reserve_exact(n).map_err(|_| Fault::Memory)?;
    }
    let mut out = Vec::new();
    out.try_reserve_exact(n).map_err(|_| Fault::Memory)?;
    out.resize(n, v);
    Ok(Rc::new(out))
}
"##;

const RUNTIME_ZIP: &str = r##"
fn zip<T: Copy>(a: &[T], b: &[T], f: impl Fn(T, T) -> Result<T, Fault>) -> Result<Rc<Vec<T>>, Fault> {
    if a.len() != b.len() { return Err(Fault::Internal("arithmetic on vectors of two lengths")); }
    let out: Result<Vec<T>, Fault> = a.iter().zip(b).map(|(x, y)| f(*x, *y)).collect();
    Ok(Rc::new(out?))
}
"##;

const RUNTIME_EACH: &str = r##"
fn each<T: Copy>(a: &[T], f: impl Fn(T) -> Result<T, Fault>) -> Result<Rc<Vec<T>>, Fault> {
    let out: Result<Vec<T>, Fault> = a.iter().map(|x| f(*x)).collect();
    Ok(Rc::new(out?))
}
"##;

const RUNTIME_WRAP: &str = r##"fn wrap(out: &mut String, text: String, wrap: bool) { if wrap { out.push('('); } out.push_str(&text); if wrap { out.push(')'); } }
"##;

const RUNTIME_QUOTED: &str = r##"
fn quoted(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out.push('"');
}
"##;

/// Kept as an alias to `RUNTIME_IO` for existing error-kind coverage tests.
#[cfg(test)]
pub(super) const RUNTIME: &str = RUNTIME_IO;

pub(super) fn assemble_runtime(body: &str) -> String {
    let need_io = body.contains("rt.print(")
        || body.contains("read_file(")
        || body.contains("write_file(")
        || body.contains("secret_env(");
    let need_matches = body.contains("matches(");
    let need_whole = body.contains("div_i64(")
        || body.contains("rem_i64(")
        || body.contains("div_u64(")
        || body.contains("rem_u64(");
    let need_at = body.contains("at(");
    let need_zeros = body.contains("zeros(");
    let need_fill = body.contains("fill(");
    let need_zip = body.contains("zip(");
    let need_each = body.contains("each(");
    let need_wrap = body.contains("wrap(");
    let need_quoted = body.contains("quoted(");
    let need_aprender = body.contains("cholesky_f64(")
        || body.contains("cholesky_solve_f64(")
        || body.contains("cholesky_f32(")
        || body.contains("cholesky_solve_f32(")
        || body.contains("lu_solve_f32(")
        || body.contains("lu_l_f32(")
        || body.contains("lu_u_f32(")
        || body.contains("lu_p_f32(")
        || body.contains("qr_r_f32(")
        || body.contains("qr_q_f32(")
        || body.contains("qr_solve_f32(")
        || body.contains("syrk_f32(")
        || body.contains("syr2k_f32(")
        || body.contains("trmm_f32(")
        || body.contains("symm_f32(")
        || body.contains("trsm_f32(")
        || body.contains("fft_f32(")
        || body.contains("dft_f32(")
        || body.contains("rfft_f32(")
        || body.contains("irfft_f32(")
        || body.contains("fft2_f32(")
        || body.contains("fft3_f32(")
        || body.contains("fft_batched_f32(")
        || body.contains("philox4x32_10(")
        || body.contains("threefry4x64_20(")
        || body.contains("threefry4x64_20_f64(")
        || body.contains("csr_f32(")
        || body.contains("sparse_identity_f32(")
        || body.contains("sparse_dense_f32(")
        || body.contains("spmm_f32(")
        || body.contains("spgemm_f32(")
        || body.contains("masked_f32(")
        || body.contains("observed_counts_f32(")
        || body.contains("filter_columns_f32(")
        || body.contains("column_means_f32(")
        || body.contains("sparse_column_means_f32(")
        || body.contains("knn_graph_f32(")
        || body.contains("tensor_f32(")
        || body.contains("reshape_f32(")
        || body.contains("matmul_f32(")
        || body.contains("batch_matmul_f32(")
        || body.contains("outer_f32(")
        || body.contains("trace_f32(")
        || body.contains("einsum_f32(");
    let need_rc = need_io
        || need_zeros
        || need_fill
        || need_zip
        || need_each
        || need_aprender
        || body.contains("Rc<")
        || body.contains("Rc::");
    let need_try_from =
        need_at || need_zeros || need_fill || need_aprender || body.contains("try_from(");

    let mut rt = String::new();
    if need_try_from {
        rt.push_str("use std::convert::TryFrom;\n");
    }
    if need_rc {
        rt.push_str("use std::rc::Rc;\n");
    }
    rt.push_str(RUNTIME_CORE);
    if need_io {
        rt.push_str(RUNTIME_IO);
    }
    if need_matches {
        rt.push_str(RUNTIME_MATCHES);
    }
    if need_whole {
        rt.push_str(RUNTIME_WHOLE);
    }
    if need_at {
        rt.push_str(RUNTIME_AT);
    }
    if need_zeros {
        rt.push_str(RUNTIME_ZEROS);
    }
    if need_fill {
        rt.push_str(RUNTIME_FILL);
    }
    if need_zip {
        rt.push_str(RUNTIME_ZIP);
    }
    if need_each {
        rt.push_str(RUNTIME_EACH);
    }
    if need_wrap {
        rt.push_str(RUNTIME_WRAP);
    }
    if need_quoted {
        rt.push_str(RUNTIME_QUOTED);
    }
    aprender::append_needed(body, &mut rt);
    fft::append_needed(body, &mut rt);
    rand::append_needed(body, &mut rt);
    if body.contains("det_exp_f64(")
        || body.contains("det_ln_f64(")
        || body.contains("det_sin_f64(")
        || body.contains("det_cos_f64(")
        || body.contains("det_tanh_f64(")
        || body.contains("det_atan2_f64(")
        || body.contains("det_atan_f64(")
        || body.contains("det_asin_f64(")
        || body.contains("det_acos_f64(")
        || body.contains("det_sinh_f64(")
        || body.contains("det_cosh_f64(")
        || body.contains("det_log2_f64(")
        || body.contains("det_log10_f64(")
        || body.contains("det_tan_f64(")
        || body.contains("det_hypot_f64(")
        || body.contains("det_expm1_f64(")
        || body.contains("det_ln1p_f64(")
        || body.contains("det_sigmoid_f64(")
        || body.contains("det_softplus_f64(")
        || body.contains("det_clamp_f64(")
        || body.contains("det_lerp_f64(")
        || body.contains("det_smoothstep_f64(")
        || body.contains("det_min_f32(")
        || body.contains("det_max_f32(")
        || body.contains("det_clamp_f32(")
        || body.contains("det_lerp_f32(")
        || body.contains("det_smoothstep_f32(")
        || body.contains("det_hypot_f32(")
        || body.contains("det_exp2_f64(")
        || body.contains("det_cbrt_f64(")
        || body.contains("det_erf_f64(")
        || body.contains("det_gelu_f64(")
        || body.contains("det_silu_f64(")
        || body.contains("det_sign_f64(")
        || body.contains("det_relu_f64(")
        || body.contains("det_relu_f32(")
        || body.contains("det_pow_f64(")
        || body.contains("det_min_f64(")
        || body.contains("det_max_f64(")
    {
        rt.push_str(crate::det_math::RUNTIME_DET_MATH);
    }
    sparse::append_needed(body, &mut rt);
    tensor::append_needed(body, &mut rt);
    rt
}
