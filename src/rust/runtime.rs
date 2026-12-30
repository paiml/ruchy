//! On-demand Rust runtime snippets assembled for transpiled output.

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

/// `append_file`: appends text and gives the number of bytes written.
fn append_file(path: &str, text: &str) -> Result<Result<u64, u32>, Fault> {
    let opened = std::fs::OpenOptions::new().create(true).append(true).open(path);
    match opened.and_then(|mut file| file.write_all(text.as_bytes())) {
        Ok(()) => Ok(Ok(text.len() as u64)),
        Err(e) => refused(&e),
    }
}

/// `remove_file`: removes a file after refusing unsafe paths.
fn remove_file(path: &str) -> Result<Result<(), u32>, Fault> {
    use std::path::{Component, Path};
    if path.is_empty()
        || path == "/"
        || path == "."
        || path.contains('\0')
        || path.ends_with('/')
        || path.ends_with('\\')
        || path.ends_with("/.")
        || path.ends_with("\\.")
    {
        return Ok(Err(1));
    }
    let mut normal = 0usize;
    for component in Path::new(path).components() {
        match component {
            Component::ParentDir => return Ok(Err(1)),
            Component::Normal(_) => normal += 1,
            _ => {}
        }
    }
    if normal == 0 {
        return Ok(Err(1));
    }
    match std::fs::remove_file(path) {
        Ok(()) => Ok(Ok(())),
        Err(e) => refused(&e),
    }
}

/// `exit`: flushes standard output and stops the process with `code` clamped to `0..=255`.
fn exit_process(code: i64) -> Result<Result<(), u32>, Fault> {
    let _ = std::io::Write::flush(&mut std::io::stdout());
    std::process::exit(code.clamp(0, 255) as i32);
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

/// Whether an environment variable name looks like a secret and must be
/// refused by public `env_var` (use `secret_env` instead).
fn is_secret_env_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    [
        "TOKEN",
        "SECRET",
        "KEY",
        "PASSWORD",
        "PASSWD",
        "PASSPHRASE",
        "CREDENTIAL",
        "CREDS",
        "AUTH",
        "BEARER",
        "COOKIE",
        "JWT",
        "WEBHOOK",
        "_PASS",
        "_PWD",
        "DATABASE_URL",
        "PRIVATE",
    ]
    .iter()
    .any(|word| upper.contains(word))
}

/// `env_var`: a public variable of the environment; secret-looking names are
/// refused with `Denied` before reading the environment.
fn public_env(name: &str) -> Result<Result<Rc<str>, u32>, Fault> {
    if is_secret_env_name(name) {
        return Ok(Err(1));
    }
    secret_env(name)
}

/// `args`: the command-line arguments given to the program.
fn cli_args() -> Result<Result<Rc<Vec<Rc<str>>>, u32>, Fault> {
    let mut items = Vec::new();
    for arg in std::env::args_os().skip(1) {
        match arg.into_string() {
            Ok(s) => items.push(Rc::from(s)),
            Err(_) => return Ok(Err(2)),
        }
    }
    Ok(Ok(Rc::new(items)))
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

/// Two values that are both there: no jump on x86-64, where the compiler would
/// make one of an `if`. On arm64 it makes none, and the hint makes it compare
/// twice.
const RUNTIME_CHOOSE: &str = r##"
#[inline(always)]
fn choose<T>(first: bool, a: T, b: T) -> T {
    if cfg!(target_arch = "x86_64") { return std::hint::select_unpredictable(first, a, b); }
    if first { a } else { b }
}
"##;

/// What `window::chunks` splits a vector with: the rows from `lo` to `hi` of
/// `size` elements each, if all are in `v`.
const RUNTIME_ROWS: &str = r##"
fn rows<T>(v: &[T], lo: u64, hi: u64, size: u64) -> Option<std::slice::ChunksExact<'_, T>> {
    let at = |row: u64| usize::try_from(row.checked_mul(size)?).ok();
    let size = usize::try_from(size).ok().filter(|size| *size > 0)?;
    Some(v.get(at(lo)?..at(hi.max(lo))?)?.chunks_exact(size))
}
"##;

/// The strips from number `lo` up to `hi` of `v`, of `K` elements each, if all
/// are in `v`.
const RUNTIME_STRIPS: &str = r##"
fn strips<T, const K: usize>(v: &[T], lo: u64, hi: u64) -> Option<&[[T; K]]> {
    let (lo, hi) = (usize::try_from(lo).ok()?, usize::try_from(hi).ok()?);
    v.as_chunks::<K>().0.get(lo..hi)
}
"##;

const RUNTIME_ZEROS: &str = r##"
fn zeros(n: u64) -> Result<Rc<Vec<f64>>, Fault> {
    let n = usize::try_from(n).map_err(|_| Fault::Memory)?;
    // Large, with room to spare: take pages the system has zeroed. The probe is over 32 MiB so that
    // freeing it does not make glibc serve later vectors from its heap and clear them by hand.
    if n >= 1 << 14 {
        let mut probe: Vec<f64> = Vec::new();
        let room = probe.try_reserve_exact(n.max((1 << 22) + 512)).is_ok();
        std::hint::black_box(&probe);
        drop(probe);
        if room { return Ok(Rc::new(vec![0.0; n])); }
    }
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

/// Beside `zeros` and `fill`: see `again`.
const RUNTIME_ZEROS_AGAIN: &str = r##"
fn zeros_again(v: &mut Rc<Vec<f64>>, n: u64) -> Result<(), Fault> {
    match Rc::get_mut(v) {
        // A large one is made anew: the system has pages of zeros.
        Some(old) if n < 1 << 14 && old.len() as u64 == n => old.fill(0.0),
        _ => *v = zeros(n)?,
    }
    Ok(())
}
"##;

const RUNTIME_FILL_AGAIN: &str = r##"
fn fill_again<T: Clone>(v: &mut Rc<Vec<T>>, n: u64, x: T) -> Result<(), Fault> {
    match Rc::get_mut(v) {
        Some(old) if old.len() as u64 == n => old.fill(x),
        _ => *v = fill(n, x)?,
    }
    Ok(())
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
            c if c.is_ascii_control() => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}
"##;

/// Kept as an alias to `RUNTIME_IO` for existing error-kind coverage tests.
#[cfg(test)]
pub(super) const RUNTIME: &str = RUNTIME_IO;

/// Names that need the I/O part.
const IO: &[&str] = &[
    "rt.print(",
    "read_file(",
    "write_file(",
    "append_file(",
    "remove_file(",
    "exit_process(",
    "secret_env(",
    "public_env(",
    "cli_args(",
];

/// Names that need the whole-number division part.
const WHOLE: &[&str] = &["div_i64(", "rem_i64(", "div_u64(", "rem_u64("];

/// Names that need the deterministic math part.
const DET_MATH: &[&str] = &[
    "det_exp_f64(",
    "det_ln_f64(",
    "det_sin_f64(",
    "det_cos_f64(",
    "det_tanh_f64(",
    "det_atan2_f64(",
    "det_atan_f64(",
    "det_asin_f64(",
    "det_acos_f64(",
    "det_sinh_f64(",
    "det_cosh_f64(",
    "det_log2_f64(",
    "det_log10_f64(",
    "det_tan_f64(",
    "det_hypot_f64(",
    "det_expm1_f64(",
    "det_ln1p_f64(",
    "det_sigmoid_f64(",
    "det_softplus_f64(",
    "det_clamp_f64(",
    "det_lerp_f64(",
    "det_smoothstep_f64(",
    "det_min_f32(",
    "det_max_f32(",
    "det_clamp_f32(",
    "det_lerp_f32(",
    "det_fma_f32(",
    "det_smoothstep_f32(",
    "det_hypot_f32(",
    "det_exp2_f64(",
    "det_cbrt_f64(",
    "det_erf_f64(",
    "det_gelu_f64(",
    "det_silu_f64(",
    "det_sign_f64(",
    "det_relu_f64(",
    "det_relu_f32(",
    "det_pow_f64(",
    "det_min_f64(",
    "det_max_f64(",
];

/// The parts of the runtime in the order they are written, each with the
/// names that need it.
const PARTS: &[(&[&str], &str)] = &[
    (IO, RUNTIME_IO),
    (&["matches("], RUNTIME_MATCHES),
    (&["Held<"], super::held::RUNTIME_HELD),
    (WHOLE, RUNTIME_WHOLE),
    (&["at("], RUNTIME_AT),
    (&["choose("], RUNTIME_CHOOSE),
    (&["rows("], RUNTIME_ROWS),
    (&["strips::<"], RUNTIME_STRIPS),
    (&["zeros(", "zeros_again("], RUNTIME_ZEROS),
    (&["fill(", "fill_again("], RUNTIME_FILL),
    (&["zeros_again("], RUNTIME_ZEROS_AGAIN),
    (&["fill_again("], RUNTIME_FILL_AGAIN),
    (&["zip("], RUNTIME_ZIP),
    (&["each("], RUNTIME_EACH),
    (&["wrap("], RUNTIME_WRAP),
    (&["quoted("], RUNTIME_QUOTED),
];

pub(super) fn assemble_runtime(body: &str, kernels: &str) -> String {
    let has = |names: &[&str]| names.iter().any(|name| body.contains(name));
    let aprender = !kernels.is_empty();
    let mut rt = String::new();
    if aprender || has(&["at(", "rows(", "zeros", "fill", "try_from("]) {
        rt.push_str("use std::convert::TryFrom;\n");
    }
    if aprender || has(IO) || has(&["zeros", "fill", "zip(", "each(", "Rc<", "Rc::"]) {
        rt.push_str("use std::rc::Rc;\n");
    }
    rt.push_str(RUNTIME_CORE);
    for (names, part) in PARTS {
        if has(names) {
            rt.push_str(part);
        }
    }
    if has(DET_MATH) {
        rt.push_str(crate::det_math::RUNTIME_DET_MATH);
    }
    rt.push_str(kernels);
    rt
}

#[cfg(test)]
mod tests {
    use super::{assemble_runtime, DET_MATH, PARTS};
    use crate::rust::kernels;

    /// All parts at once: a program may use any of them together.
    #[test]
    fn no_two_parts_define_the_same_name() {
        let mut body = kernels::TEXTS.concat();
        for names in PARTS.iter().map(|(names, _)| *names).chain([DET_MATH]) {
            body.push_str(&names.join(" "));
        }
        let all = assemble_runtime(&body, &kernels::needed(&body));
        let mut names: Vec<&str> = all
            .lines()
            .filter_map(|line| {
                let (word, rest) = line.split_once(' ')?;
                let defines = ["fn", "type", "const", "static", "struct", "enum", "trait"];
                let end = |c: char| !c.is_ascii_alphanumeric() && c != '_';
                defines.contains(&word).then(|| rest.split(end).next())?
            })
            .collect();
        assert!(names.len() > 100, "{}", names.len());
        names.sort_unstable();
        let twice: Vec<_> = names.windows(2).filter(|w| w[0] == w[1]).collect();
        assert!(twice.is_empty(), "{twice:?}");
    }
}
