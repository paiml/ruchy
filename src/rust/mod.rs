//! The Rust back end: a module written as one Rust source file.
//!
//! The file needs only the standard library. Run, it prints what
//! `ruchy run` prints and ends with the same status: the value of
//! `main`, or the fault. [`emit`] writes every check and no `unsafe`.
//! [`emit_proven`] leaves out the checks that are proven never to fail:
//!
//! | proven | written | what the Rust needs | what the theorem states |
//! |---|---|---|---|
//! | `+ - *`, negation | `wrapping_*`, not `unsafe` | nothing; the value is right when the result fits | the result is in the range of its type |
//! | `/`, `%` | `wrapping_div`, `wrapping_rem` | a divisor that is not 0, or it panics | the divisor is not 0 and the result fits |
//! | `a[i]` | `unsafe { a.get_unchecked(i as usize) }` | `i < a.len()` | `((0 : Int) <= i) /\ (i < len)` |
//! | `a[i] := v` | `unsafe { *..get_unchecked_mut(i as usize) = v }` | the same, of the vector written | the same |
//! | `fin a i` | `i`, not `unsafe` | nothing here; an index by the result may be unchecked, see below | the same |
//!
//! For the two `unsafe` rows the statement is read back
//! (`vc::inside`) and a theorem that states anything else is not used.
//!
//! A value of type `Fin n` is taken to be below the length of every
//! vector of size `n`, so an index by one is proven from its type. That
//! rests on the checker: only `fin a i` makes one, with its check made
//! or proven, and the checker gives the type `Fin n` to nothing else.
//!
//! - A register is a local of its type. `Int` is `i64`, `Nat` is `u64`,
//!   a string is `Rc<str>`, a vector is `Rc<Vec<T>>`. Each tuple type,
//!   each record type and each function type is a struct, and each sum
//!   type is an enum behind an `Rc`. A declared type with parameters is
//!   written once for each set of arguments it is used with.
//! - A loop takes each vector it only reads and writes elements of as
//!   one slice before its first turn: see `held`.
//! - A function gives `Result<T, Box<Fault>>`: the fault is behind a
//!   pointer so that a result with a number in it comes back in
//!   registers, and memory for it is asked for only when a program
//!   faults. The checks the interpreter
//!   makes are made: integer overflow, division by zero, indices,
//!   contracts and the depth of calls. Two limits differ, below.
//! - Floats are computed as the interpreter computes them, but for one
//!   thing. The interpreter replaces every NaN result by one NaN; this
//!   file replaces none, and is written so that nothing in it can tell
//!   two NaNs apart: the sign of a float is read only where it is printed, every
//!   comparison with a NaN gives the same whichever NaN it is, every
//!   operation on a NaN gives a NaN, and a NaN is printed as `NaN`
//!   whatever its sign (a float in a variant is put in brackets when it
//!   is negative, which a NaN is never taken to be). Tests run the
//!   arithmetic of each float type on NaNs, infinities and both zeros,
//!   and print NaNs of both signs in each place a value can be, here
//!   and on the interpreter.
//!
//! First version. Not written yet: the built-ins other than those in
//! [`PRIMS`], and the pv contract and the Lean file that go with the
//! Rust. The limit on the registers
//! of the calls in progress is not kept: a program that reaches it in
//! the interpreter runs on here. The depth of calls is counted on a
//! thread with a stack of one GiB: a function with very many registers
//! can use that up before the count is reached, and the program is then
//! stopped by the system and not by the fault.

mod aprender;
mod fft;
mod fusion;
mod rand;

use crate::ast::{BinOp, UnOp};
use crate::ir::{Cond, Const, Func, Module, Op, Reg};
use crate::oblige::{Kind, Obligation, Status};
use crate::types::{Size, Ty, TypeDefBody};
use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::rc::Rc;

/// The built-ins that are written as Rust.
pub const PRIMS: [&str; 34] = [
    "sum",
    "map",
    "fold",
    "zeros",
    "fill",
    "fin",
    "nat",
    "int_to_f64",
    "f64_to_f32",
    "f32_to_f64",
    "print",
    "read_file",
    "write_file",
    "secret_file",
    "secret_env",
    "secret.matches",
    "cholesky",
    "cholesky_solve",
    "cholesky_f32",
    "cholesky_solve_f32",
    "lu_solve",
    "lu_l",
    "lu_u",
    "lu_p",
    "qr_r",
    "qr_q",
    "qr_solve",
    "fft",
    "ifft",
    "rfft",
    "irfft",
    "dft",
    "philox",
    "threefry",
];

/// The start of the message when a built-in is not written as Rust.
pub const NOT_YET: &str = "this built-in is not yet written as Rust:";

/// The line of a file with no `unsafe`.
const FORBID: &str = "#![forbid(unsafe_code)]";

/// The stack of the thread the program runs on, in bytes.
const STACK: u64 = 64 << 20;

/// Minimal runtime core emitted into every transpiled file.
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
const RUNTIME: &str = RUNTIME_IO;

fn assemble_runtime(body: &str) -> String {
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
        || body.contains("fft_f32(")
        || body.contains("dft_f32(")
        || body.contains("rfft_f32(")
        || body.contains("irfft_f32(")
        || body.contains("philox4x32_10(")
        || body.contains("threefry4x64_20(");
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
    rt
}

type R<T> = Result<T, String>;

fn plain(t: &Ty, secret: bool) -> Ty {
    let all = |ts: &[Ty]| ts.iter().map(|t| plain(t, secret)).collect();
    match t {
        Ty::Vec(e, _) => Ty::Vec(Box::new(plain(e, secret)), Size::Unknown),
        Ty::Tuple(ts) => Ty::Tuple(all(ts)),
        Ty::Named(name, args) => Ty::Named(name.clone(), all(args)),
        Ty::Fn(ps, r) => Ty::Fn(all(ps), Box::new(plain(r, secret))),
        Ty::Secret(t) if secret => Ty::Secret(Box::new(plain(t, secret))),
        Ty::Secret(t) => plain(t, secret),
        other => other.clone(),
    }
}

fn bare(t: &Ty) -> &Ty {
    match t {
        Ty::Secret(t) => t,
        other => other,
    }
}

fn copied(t: &Ty) -> bool {
    matches!(
        bare(t),
        Ty::Int | Ty::Nat | Ty::Fin(_) | Ty::F64 | Ty::F32 | Ty::Bool
    )
}

/// `a, b, c`.
fn listed(items: impl IntoIterator<Item = String>) -> String {
    items.into_iter().collect::<Vec<_>>().join(", ")
}

struct Emit<'m> {
    module: &'m Module,
    /// The position of each function.
    fns: HashMap<&'m str, usize>,
    /// The types written as a struct or an enum: `T0`, `T1` and so on.
    made: Vec<Ty>,
    /// The types with a function that writes their values: `show0`.
    shows: Vec<Ty>,
    /// The labels of what a `break` can leave, innermost last.
    labels: Vec<u32>,
    label: u32,
    /// The operations whose check is proven never to fail, each with the
    /// name of its theorem.
    proofs: HashMap<*const Op, String>,
    /// How many `unsafe` blocks are written.
    unsafes: usize,
    /// The registers of the function being written whose one read takes
    /// the value. See [`taken`].
    taken: Rc<HashSet<Reg>>,
    /// The vectors held as `h5` for the loops being written: see `held`.
    held: Vec<Reg>,
    plan: fusion::FusionPlan,
    out: String,
}

/// How the operations of a loop use registers. `set`: a write of an
/// element puts the vector back where it came from. `got`: an element
/// or the length is read. `other`: any use but as the vector of one of
/// those.
#[derive(Default)]
struct Uses {
    set: HashSet<Reg>,
    got: HashSet<Reg>,
    other: HashSet<Reg>,
}

fn uses(ops: &[Op], all: &mut Uses) {
    for op in ops {
        let Uses { set, got, other } = &mut *all;
        match op {
            Op::SetIndex(d, a, i, v) if d == a => {
                set.insert(*d);
                other.extend([*i, *v]);
            }
            Op::Index(d, a, i) => {
                got.insert(*a);
                other.extend([*d, *i]);
            }
            Op::Len(d, a) => {
                got.insert(*a);
                other.insert(*d);
            }
            Op::For(var, lo, hi, _) => other.extend([*var, *lo, *hi]),
            _ => {
                let (dst, read) = crate::verify::parts(op);
                other.extend(dst);
                other.extend(read);
            }
        }
        for ops in inner(op) {
            uses(ops, all);
        }
    }
}

/// The vectors a loop with the body `ops` can hold as one slice for all
/// its turns, in the order of their registers, each with whether the
/// loop writes elements of it. The loop does nothing with the register
/// of such a vector but read and write elements and read the length:
/// it never copies it, hands it on, or writes it whole. So for one that
/// is written, making it the only one with its memory once, before the
/// loop, gives what making it so at each write gives; and one that is
/// only read is the same vector at every turn. If this were wrong the
/// Rust would not compile: the register is borrowed while the slice is
/// in use.
fn held(f: &Func, ops: &[Op]) -> Vec<(Reg, bool)> {
    let mut all = Uses::default();
    uses(ops, &mut all);
    let vector = |r: &&Reg| matches!(reg_ty(f, **r).map(bare), Ok(Ty::Vec(..)));
    let free = (all.set.union(&all.got)).filter(|r| !all.other.contains(r));
    let mut out: Vec<(Reg, bool)> = (free.filter(vector))
        .map(|r| (*r, all.set.contains(r)))
        .collect();
    out.sort_unstable();
    out
}

/// The lists of operations directly inside one.
fn inner(op: &Op) -> Vec<&[Op]> {
    match op {
        Op::If(_, then, other) => vec![then, other],
        Op::Block(ops) | Op::Loop(ops) | Op::For(_, _, _, ops) => vec![ops],
        _ => Vec::new(),
    }
}

/// Whether any operation in `ops` (including nested blocks) writes `target`.
fn writes_reg(ops: &[Op], target: Reg) -> bool {
    ops.iter().any(|op| {
        crate::verify::parts(op).0.into_iter().any(|r| r == target)
            || inner(op).into_iter().any(|sub| writes_reg(sub, target))
    })
}

/// Adds to `reads` how many places in `ops` read each register.
fn count(ops: &[Op], reads: &mut [u32]) {
    for op in ops {
        for r in crate::verify::parts(op).1 {
            if let Some(n) = reads.get_mut(r as usize) {
                *n += 1;
            }
        }
        for ops in inner(op) {
            count(ops, reads);
        }
    }
}

/// Adds to `out` the registers of `ops` that are read at one place in
/// the function, by an operation that holds no others and comes, in the
/// same list, after one that writes the register.
fn pick(ops: &[Op], reads: &[u32], out: &mut HashSet<Reg>) {
    let mut here = HashSet::new();
    for op in ops {
        let (dst, read) = crate::verify::parts(op);
        let lists = inner(op);
        if lists.is_empty() {
            let once = |r: &Reg| reads.get(*r as usize) == Some(&1) && here.contains(r);
            out.extend(read.into_iter().filter(once));
        }
        for ops in lists {
            pick(ops, reads, out);
        }
        here.extend(dst);
    }
}

/// The registers whose one read can take the value and leave none
/// behind, so that no copy is made. Such a register is read at one
/// place in the function, contracts included, and in the same list an
/// earlier operation writes it. A list runs from its start, so every
/// time the read runs the register was written since the read last ran,
/// and nothing else ever reads it. If this were wrong the Rust would
/// not compile: a value used after it is taken is an error to `rustc`.
fn taken(f: &Func) -> HashSet<Reg> {
    let mut reads = vec![0; f.regs.len()];
    let conds = || f.requires.iter().chain(&f.ensures);
    count(&f.body, &mut reads);
    for c in conds() {
        count(&c.ops, &mut reads);
        if let Some(n) = reads.get_mut(c.holds as usize) {
            *n += 1;
        }
    }
    let mut out = HashSet::new();
    pick(&f.body, &reads, &mut out);
    for c in conds() {
        pick(&c.ops, &reads, &mut out);
    }
    out
}

/// Whether a proof of the theorem of `goal` lets its check be left out.
fn enough(goal: &crate::vc::Goal) -> bool {
    let states = match goal.kind {
        Kind::Index => goal.states.as_deref().is_some_and(crate::vc::inside),
        Kind::Add | Kind::Sub | Kind::Mul | Kind::Neg | Kind::Div | Kind::Rem => true,
        _ => false,
    };
    states && goal.lean.is_some()
}

/// The operations of `module` that need no check, each with the name of
/// its theorem: those `found` marks proven, where the theorem is the one
/// the walk of `vc` states now, and for an index where it states exactly
/// what the unchecked access needs. `found` is `oblige::all` of the
/// module after `vc::mark`.
fn proofs(module: &Module, found: &[Obligation]) -> R<HashMap<*const Op, String>> {
    let mut map = HashMap::new();
    let mut at = 0;
    for (f, func) in module.fns.iter().enumerate() {
        let goals = crate::vc::goals(func);
        let places = crate::oblige::places(func);
        let own = found[at..].iter().take_while(|o| o.func == func.name);
        let own = own.count();
        let differ = || format!("`{}`: the proofs are not of its obligations", func.name);
        let first = own.checked_sub(goals.len()).ok_or_else(differ)?;
        if places.len() != goals.len() {
            return Err(differ());
        }
        for (g, (goal, place)) in goals.iter().zip(places).enumerate() {
            let o = &found[at + first + g];
            if o.kind != goal.kind {
                return Err(differ());
            }
            if o.status == Status::Proven && enough(goal) {
                map.insert(place as *const Op, crate::vc::name(f, g));
            }
        }
        at += own;
    }
    Ok(map)
}

/// As [`emit`], without the checks that `found` says are proven never to
/// fail. `found` is `oblige::all` of the module after `vc::mark`. An
/// index that is proven is read or written in an `unsafe` block that
/// names its theorem; arithmetic that is proven is written as wrapping
/// arithmetic, which is not `unsafe`.
pub fn emit_proven(module: &Module, file: &str, found: &[Obligation]) -> R<String> {
    module.verify_types()?;
    written(module, file, proofs(module, found)?)
}

/// The module as a Rust source file. `file` is the name the program has
/// in what the file reports.
pub fn emit(module: &Module, file: &str) -> R<String> {
    module.verify_types()?;
    written(module, file, HashMap::new())
}

fn written(module: &Module, file: &str, proofs: HashMap<*const Op, String>) -> R<String> {
    let Some(main) = module.fns.iter().position(|f| f.name == "main") else {
        return Err("the program has no `main`".to_string());
    };
    if !module.fns[main].params.is_empty() {
        return Err("`main` takes parameters".to_string());
    }
    let fns = module.fns.iter().enumerate();
    let mut e = Emit {
        module,
        fns: fns.map(|(i, f)| (f.name.as_str(), i)).collect(),
        made: Vec::new(),
        shows: Vec::new(),
        labels: Vec::new(),
        label: 0,
        proofs,
        unsafes: 0,
        taken: Rc::new(HashSet::new()),
        held: Vec::new(),
        plan: fusion::FusionPlan::default(),
        out: String::new(),
    };
    // Emit body first so `assemble_runtime` includes only the helpers this module uses.
    for (i, f) in module.fns.iter().enumerate() {
        e.func(i, f)?;
    }
    let show = e.show(&module.fns[main].ret);
    let _ = writeln!(
        e.out,
        "\nfn run() -> i32 {{\n    let mut rt = Rt {{ depth: 0, regs: 0, out: std::io::stdout() }};\n    \
         match f{main}(&mut rt) {{\n        Ok(v) => {{\n            let mut s = String::new();\n            \
         {show}(&v, false, &mut s);\n            s.push('\\n');\n            \
         let _ = rt.out.lock().write_all(s.as_bytes());\n            0\n        }}\n        \
         Err(fault) => {{\n            \
         let _ = writeln!(std::io::stderr(), \"{{FILE}}: fault: {{fault}}\");\n            3\n        }}\n    }}\n}}\n\n\
"
    );
    if has_recursion(module) {
        let _ = writeln!(
            e.out,
            "fn main() {{\n    let thread = std::thread::Builder::new().stack_size(STACK).spawn(run);\n    \
             let code = match thread.map(|t| t.join()) {{\n        Ok(Ok(code)) => code,\n        _ => {{\n            \
             let _ = writeln!(std::io::stderr(), \"{{FILE}}: the program could not be run\");\n            3\n        }}\n    }};\n    \
             let _ = std::io::stdout().flush();\n    std::process::exit(code);\n}}"
        );
    } else {
        let _ = writeln!(
            e.out,
            "fn main() {{\n    let code = run();\n    let _ = std::io::stdout().flush();\n    std::process::exit(code);\n}}"
        );
    }
    e.show_fns()?;
    e.types()?;
    let depth = crate::vm::MAX_CALL_DEPTH;
    let regs = crate::vm::MAX_STACK_REGISTERS;
    let runtime = assemble_runtime(&e.out);
    let recursive = has_recursion(module);
    let mut full = String::with_capacity(e.out.len() + runtime.len() + 256);
    let _ = writeln!(
        full,
        "// Written by `ruchy transpile`.\n{FORBID}\n#![allow(unused)]\n\
         const FILE: &str = {file:?};\nconst MAX_CALL_DEPTH: usize = {depth};\n\
         const MAX_STACK_REGISTERS: usize = {regs};"
    );
    if recursive {
        let _ = writeln!(full, "const STACK: usize = {STACK} as usize;");
    }
    full.push_str(&runtime);
    full.push_str(&e.out);
    e.out = full;
    if e.unsafes > 0 {
        let allowed = format!(
            "// `unsafe`: {} places, each after the name of the theorem that\n\
             // Lean {} proved for it.\n#![deny(unsafe_op_in_unsafe_fn)]",
            e.unsafes,
            crate::vc::LEAN_VERSION
        );
        e.out = e.out.replacen(FORBID, &allowed, 1);
    }
    Ok(e.out)
}

impl<'m> Emit<'m> {
    /// Whether the declared type is a sum type.
    fn sum(&self, name: &str) -> R<bool> {
        match self.module.types.get(name) {
            Some(def) => Ok(matches!(def.body, TypeDefBody::Variants(_))),
            None => Err(format!("the type `{name}` is not declared")),
        }
    }

    /// The struct or the enum of a tuple, function or declared type.
    fn made(&mut self, t: &Ty) -> String {
        let t = plain(t, false);
        let at = self.made.iter().position(|m| *m == t).unwrap_or_else(|| {
            self.made.push(t);
            self.made.len() - 1
        });
        format!("T{at}")
    }

    /// The Rust type of a value of type `t`.
    fn ty(&mut self, t: &Ty) -> R<String> {
        Ok(match t {
            Ty::Int => "i64".to_string(),
            Ty::Nat | Ty::Fin(_) => "u64".to_string(),
            Ty::F64 => "f64".to_string(),
            Ty::F32 => "f32".to_string(),
            Ty::Bool => "bool".to_string(),
            Ty::Str => "Rc<str>".to_string(),
            Ty::Vec(e, _) => format!("Rc<Vec<{}>>", self.ty(e)?),
            Ty::Secret(t) => self.ty(t)?,
            Ty::Tuple(_) | Ty::Fn(..) => self.made(t),
            Ty::Named(name, _) if self.sum(name)? => format!("Rc<{}>", self.made(t)),
            Ty::Named(..) => self.made(t),
            Ty::Param(_) | Ty::Var(_) => return Err("a type that is not known".to_string()),
        })
    }

    fn tys(&mut self, ts: &[Ty]) -> R<Vec<String>> {
        ts.iter().map(|t| self.ty(t)).collect()
    }

    /// The function that writes a value of type `t`.
    fn show(&mut self, t: &Ty) -> String {
        let t = plain(t, true);
        let at = self.shows.iter().position(|s| *s == t).unwrap_or_else(|| {
            self.shows.push(t);
            self.shows.len() - 1
        });
        format!("show{at}")
    }

    /// The fields of a declared type used with these arguments: of a
    /// record, or of each variant with its name.
    fn fields(&self, name: &str, args: &[Ty]) -> R<Vec<(String, Vec<Ty>)>> {
        let Some(def) = self.module.types.get(name) else {
            return Err(format!("the type `{name}` is not declared"));
        };
        let by_name: HashMap<String, Ty> = def.params.iter().cloned().zip(args.to_vec()).collect();
        let of = |t: &Ty| t.subst(&by_name, &HashMap::new());
        Ok(match &def.body {
            TypeDefBody::Record(fields) => fields
                .iter()
                .map(|(field, t)| (field.clone(), vec![of(t)]))
                .collect(),
            TypeDefBody::Variants(variants) => variants
                .iter()
                .map(|(variant, ts)| (variant.clone(), ts.iter().map(of).collect()))
                .collect(),
        })
    }

    /// Writes the structs and enums, those their fields need too.
    fn types(&mut self) -> R<()> {
        let mut i = 0;
        while let Some(t) = self.made.get(i).cloned() {
            let text = match &t {
                Ty::Fn(ps, r) => {
                    let (ps, r) = (self.tys(ps)?, self.ty(r)?);
                    let ps: String = ps.iter().map(|p| format!(", {p}")).collect();
                    format!(
                        "#[derive(Clone)]\nstruct T{i}(Rc<dyn Fn(&mut Rt{ps}) -> Result<{r}, Box<Fault>>>);\n\n\
                         impl PartialEq for T{i} {{\n    fn eq(&self, _: &Self) -> bool {{\n        false\n    }}\n}}"
                    )
                }
                Ty::Named(name, args) if self.sum(name)? => {
                    let mut text = format!("#[derive(Clone, PartialEq)]\nenum T{i} {{\n");
                    for (v, (_, ts)) in self.fields(name, args)?.iter().enumerate() {
                        let _ = writeln!(text, "    V{v}({}),", listed(self.tys(ts)?));
                    }
                    text + "}"
                }
                Ty::Named(name, args) => {
                    let fields = self.fields(name, args)?;
                    let ts: Vec<Ty> = fields.into_iter().flat_map(|(_, ts)| ts).collect();
                    let ts = self.tys(&ts)?;
                    format!("#[derive(Clone, PartialEq)]\nstruct T{i}({});", listed(ts))
                }
                Ty::Tuple(ts) => {
                    let ts = self.tys(ts)?;
                    format!("#[derive(Clone, PartialEq)]\nstruct T{i}({});", listed(ts))
                }
                _ => return Err("a type that is no struct and no enum".to_string()),
            };
            let _ = writeln!(self.out, "\n{text}");
            i += 1;
        }
        Ok(())
    }

    /// Writes the functions that write values, those they call too.
    fn show_fns(&mut self) -> R<()> {
        let mut i = 0;
        while let Some(t) = self.shows.get(i).cloned() {
            let rust = self.ty(&t)?;
            let body = self.show_body(&t)?;
            let _ = writeln!(
                self.out,
                "\nfn show{i}(v: &{rust}, arg: bool, out: &mut String) {{\n{body}}}"
            );
            i += 1;
        }
        Ok(())
    }

    /// `open a, b close`, each field after its name if it has one.
    fn show_fields(&mut self, open: char, close: char, fields: &[(Option<String>, Ty)]) -> String {
        let mut text = format!("    out.push({open:?});\n");
        for (i, (name, t)) in fields.iter().enumerate() {
            let mut before = if i > 0 { ", " } else { "" }.to_string();
            if let Some(name) = name {
                let _ = write!(before, "{name} := ");
            }
            if !before.is_empty() {
                let _ = writeln!(text, "    out.push_str({before:?});");
            }
            let _ = writeln!(text, "    {}(&v.{i}, false, out);", self.show(t));
        }
        let _ = writeln!(text, "    out.push({close:?});");
        text
    }

    fn show_variants(&mut self, t: &Ty, variants: &[(String, Vec<Ty>)]) -> String {
        let made = self.made(t);
        let mut text = "    match &**v {\n".to_string();
        for (v, (name, ts)) in variants.iter().enumerate() {
            let binds = listed((0..ts.len()).map(|k| format!("a{k}")));
            let _ = writeln!(text, "        {made}::V{v}({binds}) => {{");
            let wrap = !ts.is_empty();
            if wrap {
                text += "            if arg {\n                out.push('(');\n            }\n";
            }
            let _ = writeln!(text, "            out.push_str({name:?});");
            for (k, t) in ts.iter().enumerate() {
                let show = self.show(t);
                let _ = writeln!(
                    text,
                    "            out.push(' ');\n            {show}(a{k}, true, out);"
                );
            }
            if wrap {
                text += "            if arg {\n                out.push(')');\n            }\n";
            }
            text += "        }\n";
        }
        text + "    }\n"
    }

    fn show_body(&mut self, t: &Ty) -> R<String> {
        Ok(match t {
            Ty::Secret(_) => "    out.push_str(\"<secret>\");\n".to_string(),
            Ty::Fn(..) => "    out.push_str(\"<fn>\");\n".to_string(),
            Ty::Int => "    wrap(out, v.to_string(), arg && *v < 0);\n".to_string(),
            Ty::Nat | Ty::Fin(_) | Ty::Bool => "    out.push_str(&v.to_string());\n".to_string(),
            Ty::F64 | Ty::F32 => {
                "    wrap(out, format!(\"{v:?}\"), arg && v.is_sign_negative() && !v.is_nan());\n"
                    .to_string()
            }
            Ty::Str => "    quoted(out, v);\n".to_string(),
            Ty::Vec(e, _) => format!(
                "    out.push('[');\n    for (i, x) in v.iter().enumerate() {{\n        \
                 if i > 0 {{\n            out.push_str(\", \");\n        }}\n        \
                 {}(x, false, out);\n    }}\n    out.push(']');\n",
                self.show(e)
            ),
            Ty::Tuple(ts) => {
                let fields: Vec<_> = ts.iter().map(|t| (None, t.clone())).collect();
                self.show_fields('(', ')', &fields)
            }
            Ty::Named(name, args) if self.sum(name)? => {
                let variants = self.fields(name, args)?;
                self.show_variants(t, &variants)
            }
            Ty::Named(name, args) => {
                let fields = self.fields(name, args)?;
                let fields: Vec<_> = fields
                    .into_iter()
                    .flat_map(|(name, ts)| ts.into_iter().map(move |t| (Some(name.clone()), t)))
                    .collect();
                self.show_fields('{', '}', &fields)
            }
            Ty::Param(_) | Ty::Var(_) => return Err("a type that is not known".to_string()),
        })
    }

    /// Writes one function.
    fn func(&mut self, at: usize, f: &'m Func) -> R<()> {
        self.taken = Rc::new(taken(f));
        self.plan = fusion::analyze(f);
        let leaf = fusion::is_leaf(f);
        let mut params = String::new();
        for p in &f.params {
            let _ = write!(params, ", mut r{p}: {}", self.ty(reg_ty(f, *p)?)?);
        }
        let ret = self.ty(&f.ret)?;
        let nregs = f.regs.len();
        let enter = if leaf {
            format!("if rt.depth >= MAX_CALL_DEPTH {{ return Err(Box::new(Fault::Depth)); }} if {nregs} > MAX_STACK_REGISTERS - rt.regs {{ return Err(Box::new(Fault::Registers)); }}")
        } else {
            format!("rt.enter({nregs})?;")
        };
        let _ = writeln!(
            self.out,
            "\n// {}\nfn f{at}(rt: &mut Rt{params}) -> Result<{ret}, Box<Fault>> {{\n    {enter}",
            f.name
        );
        for (r, t) in f.regs.iter().enumerate() {
            if !f.params.contains(&(r as Reg)) {
                let t = self.ty(t)?;
                let _ = writeln!(self.out, "    let mut r{r}: {t};");
            }
        }
        if f.result.is_none() && !f.ensures.is_empty() {
            return Err("`ensures` without a result register".to_string());
        }
        self.conds(f, &f.requires, "Requires")?;
        let _ = writeln!(self.out, "    let ret: {ret} = 'body: {{");
        self.ops(f, &f.body, 2)?;
        self.out +=
            "        return Err(Box::new(Fault::Internal(\"a function without a `ret`\")));\n    };\n";
        if let (Some(result), false) = (f.result, f.ensures.is_empty()) {
            let _ = writeln!(self.out, "    r{result} = ret.clone();");
            self.conds(f, &f.ensures, "Ensures")?;
        }
        let nregs = f.regs.len();
        if leaf {
            let _ = writeln!(self.out, "    Ok(ret)\n}}");
        } else {
            let _ = writeln!(
                self.out,
                "    rt.depth -= 1;\n    rt.regs -= {nregs};\n    Ok(ret)\n}}"
            );
        }
        Ok(())
    }

    /// The contracts of one kind, each checked after its operations.
    fn conds(&mut self, f: &'m Func, conds: &'m [Cond], kind: &str) -> R<()> {
        for c in conds {
            self.ops(f, &c.ops, 1)?;
            let _ = writeln!(
                self.out,
                "    if !r{} {{\n        return Err(Box::new(Fault::{kind}({:?})));\n    }}",
                c.holds, f.name
            );
        }
        Ok(())
    }

    fn line(&mut self, depth: usize, text: &str) {
        let _ = writeln!(self.out, "{:1$}{text}", "", depth * 4);
    }

    fn ops(&mut self, f: &'m Func, ops: &'m [Op], depth: usize) -> R<()> {
        for op in ops {
            self.op(f, op, depth)?;
        }
        Ok(())
    }

    /// What a `break` can leave, written by `open`, around `ops`.
    fn left(&mut self, f: &'m Func, ops: &'m [Op], depth: usize, open: &str) -> R<()> {
        self.labels.push(self.label);
        self.line(depth, &format!("'l{}: {open}{{", self.label));
        self.label += 1;
        self.ops(f, ops, depth + 1)?;
        self.labels.pop();
        Ok(())
    }

    fn op(&mut self, f: &'m Func, op: &'m Op, depth: usize) -> R<()> {
        let taken = Rc::clone(&self.taken);
        let read = |f: &Func, r: Reg| own(f, &taken, r);
        match op {
            Op::If(c, then, other) => {
                self.line(depth, &format!("if r{c} {{"));
                self.ops(f, then, depth + 1)?;
                self.line(depth, "} else {");
                self.ops(f, other, depth + 1)?;
                self.line(depth, "}");
            }
            Op::Block(ops) => {
                self.left(f, ops, depth, "")?;
                self.line(depth, "}");
            }
            Op::Loop(ops) | Op::For(_, _, _, ops) => {
                let before = self.held.len();
                let new = held(f, ops);
                let new: Vec<(Reg, bool)> = (new.into_iter())
                    .filter(|(r, _)| !self.held.contains(r))
                    .collect();
                if new.is_empty() {
                    return self.looped(f, op, depth);
                }
                self.line(depth, "{");
                for (r, written) in &new {
                    let slice = if *written {
                        format!("let h{r} = Rc::make_mut(&mut r{r}).as_mut_slice();")
                    } else {
                        format!("let h{r} = r{r}.as_slice();")
                    };
                    self.line(depth + 1, &slice);
                }
                self.held.extend(new.iter().map(|(r, _)| *r));
                self.looped(f, op, depth + 1)?;
                self.held.truncate(before);
                self.line(depth, "}");
            }
            Op::Break(n) => {
                let outer = (self.labels.len().checked_sub(1 + *n as usize))
                    .and_then(|i| self.labels.get(i));
                let Some(label) = outer else {
                    return Err(format!("`break {n}` has nothing to leave"));
                };
                self.line(depth, &format!("break 'l{label};"));
            }
            Op::Ret(r) => self.line(depth, &format!("break 'body {};", read(f, *r)?)),
            Op::SetIndex(d, _, i, v) if self.held.contains(d) => {
                let value = read(f, *v)?;
                let text = if let Some(id) = self.proofs.get(&(op as *const Op)) {
                    self.unsafes += 1;
                    format!(
                        "{{ let v = {value}; /* PROOF: {id} */ unsafe {{ \
                         *h{d}.get_unchecked_mut(r{i} as usize) = v; }} }}"
                    )
                } else {
                    format!(
                        "{{ let k = at(i128::from(r{i}), h{d}.len())?; let v = {value}; h{d}[k] = v; }}"
                    )
                };
                self.line(depth, &text);
            }
            Op::SetIndex(d, a, i, v) => {
                let from = if d == a {
                    String::new()
                } else {
                    format!("r{d} = r{a}.clone(); ")
                };
                if let Some(id) = self.proofs.get(&(op as *const Op)) {
                    let text = format!(
                        "{{ let v = {}; {from}/* PROOF: {id} */ unsafe {{ \
                         *Rc::make_mut(&mut r{d}).get_unchecked_mut(r{i} as usize) = v; }} }}",
                        read(f, *v)?
                    );
                    self.unsafes += 1;
                    self.line(depth, &text);
                    return Ok(());
                }
                let text = format!(
                    "{{ let k = at(i128::from(r{i}), r{a}.len())?; let v = {}; {from}Rc::make_mut(&mut r{d})[k] = v; }}",
                    read(f, *v)?
                );
                self.line(depth, &text);
            }
            Op::SetField(d, a, i, v) => {
                let from = if d == a {
                    String::new()
                } else {
                    format!("r{d} = r{a}.clone(); ")
                };
                let text = format!("{{ let v = {}; {from}r{d}.{i} = v; }}", read(f, *v)?);
                self.line(depth, &text);
            }
            other => {
                let (d, value) = self.value(f, other)?;
                self.line(depth, &format!("r{d} = {value};"));
            }
        }
        Ok(())
    }

    /// A `Loop` or a `For`.
    fn looped(&mut self, f: &'m Func, op: &'m Op, depth: usize) -> R<()> {
        match op {
            Op::Loop(ops) => self.left(f, ops, depth, "loop ")?,
            Op::For(var, lo, hi, ops) => {
                let label = self.label;
                self.labels.push(label);
                self.label += 1;
                if !writes_reg(ops, *var) {
                    self.line(
                        depth,
                        &format!("'l{label}: for _i{label} in r{lo}..r{hi} {{"),
                    );
                    self.line(depth + 1, &format!("r{var} = _i{label};"));
                    self.ops(f, ops, depth + 1)?;
                    self.labels.pop();
                } else {
                    self.line(depth, &format!("r{var} = r{lo};"));
                    self.line(depth, &format!("'l{label}: loop {{"));
                    self.line(depth + 1, &format!("if !(r{var} < r{hi}) {{"));
                    self.line(depth + 2, "break;");
                    self.line(depth + 1, "}");
                    self.ops(f, ops, depth + 1)?;
                    self.labels.pop();
                    self.line(depth + 1, &format!("r{var} = r{var}.wrapping_add(1);"));
                }
            }
            _ => return Err("a loop that is no loop".to_string()),
        }
        self.line(depth, "}");
        Ok(())
    }

    /// The name of the vector in a register: the slice when it is held.
    fn vector(&self, a: Reg) -> String {
        let letter = if self.held.contains(&a) { 'h' } else { 'r' };
        format!("{letter}{a}")
    }

    /// The register an operation writes and the expression of its value.
    fn value(&mut self, f: &'m Func, op: &'m Op) -> R<(Reg, String)> {
        let taken = Rc::clone(&self.taken);
        // A built-in is given copies: its text is written by hand and
        // is not looked at here.
        let copies =
            |regs: &[Reg]| -> R<Vec<String>> { regs.iter().map(|r| read(f, *r)).collect() };
        let reads =
            |regs: &[Reg]| -> R<Vec<String>> { regs.iter().map(|r| own(f, &taken, *r)).collect() };
        if let Some(id) = self.proofs.get(&(op as *const Op)) {
            let (d, value, unsafes) = proven(f, op, id, &self.held)?;
            self.unsafes += unsafes;
            return Ok((d, value));
        }
        Ok(match op {
            Op::Const(d, c) => (*d, constant(c)),
            Op::Move(d, a) => (*d, own(f, &taken, *a)?),
            Op::Bin(d, op, a, b) => (*d, bin(*op, reg_ty(f, *a)?, *a, *b)?),
            Op::Un(d, op, a) => (*d, un(*op, reg_ty(f, *a)?, *a)?),
            Op::Call(d, name, args) => {
                let at = self.fn_at(name)?;
                let args: String = reads(args)?.iter().map(|a| format!(", {a}")).collect();
                (*d, format!("f{at}(rt{args})?"))
            }
            Op::Prim(d, name, _) if name == "map" && self.plan.skip_map_dsts.contains(d) => {
                // Fused into downstream `sum(map(..))`; no intermediate Vec allocated.
                (*d, "Rc::new(Vec::new())".to_string())
            }
            Op::Prim(d, name, args)
                if name == "sum"
                    && args.len() == 1
                    && self.plan.fused_maps.contains_key(&args[0]) =>
            {
                let (fn_name, xs_reg) = self.plan.fused_maps[&args[0]].clone();
                let at = *self
                    .fns
                    .get(fn_name.as_str())
                    .ok_or_else(|| format!("no function `{fn_name}`"))?;
                let xs = read(f, xs_reg)?;
                (
                    *d,
                    format!(
                        "{{ let xs = {xs}; let mut t = 0.0f64; for x in xs.iter() {{ t += f{at}(rt, x.clone())?; }} t }}"
                    ),
                )
            }
            Op::Prim(d, name, args)
                if name == "map" && args.len() == 2 && self.plan.fn_refs.contains_key(&args[0]) =>
            {
                let fn_name = self.plan.fn_refs[&args[0]].clone();
                let at = *self
                    .fns
                    .get(fn_name.as_str())
                    .ok_or_else(|| format!("no function `{fn_name}`"))?;
                let xs = read(f, args[1])?;
                (
                    *d,
                    format!(
                        "{{ let xs = {xs}; let mut out = Vec::with_capacity(xs.len()); for x in xs.iter() {{ out.push(f{at}(rt, x.clone())?); }} Rc::new(out) }}"
                    ),
                )
            }
            Op::Prim(d, name, args)
                if name == "fold"
                    && args.len() == 3
                    && self.plan.fn_refs.contains_key(&args[0]) =>
            {
                let fn_name = self.plan.fn_refs[&args[0]].clone();
                let at = *self
                    .fns
                    .get(fn_name.as_str())
                    .ok_or_else(|| format!("no function `{fn_name}`"))?;
                let init = own(f, &self.taken, args[1])?;
                let xs = read(f, args[2])?;
                (
                    *d,
                    format!(
                        "{{ let mut acc = {init}; let xs = {xs}; for x in xs.iter() {{ acc = f{at}(rt, acc, x.clone())?; }} acc }}"
                    ),
                )
            }
            Op::Prim(d, name, args) => {
                let tys: R<Vec<&Ty>> = args.iter().map(|a| reg_ty(f, *a)).collect();
                (*d, self.prim(name, &copies(args)?, &tys?, reg_ty(f, *d)?)?)
            }
            Op::CallReg(d, g, args) => {
                let args: String = reads(args)?.iter().map(|a| format!(", {a}")).collect();
                (*d, format!("(r{g}.0)(rt{args})?"))
            }
            Op::FnRef(d, name) => (*d, self.function(f, *d, name, &[])?),
            Op::Closure(d, name, held) => (*d, self.function(f, *d, name, held)?),
            Op::PrimRef(d, name) => (*d, self.prim_value(reg_ty(f, *d)?, name)?),
            Op::Tuple(d, items) | Op::Record(d, items) => {
                let made = self.ty(reg_ty(f, *d)?)?;
                (*d, format!("{made}({})", listed(reads(items)?)))
            }
            Op::Variant(d, v, items) => {
                let made = self.made(reg_ty(f, *d)?);
                let items = listed(reads(items)?);
                (*d, format!("Rc::new({made}::V{v}({items}))"))
            }
            Op::List(d, items) => (*d, format!("Rc::new(vec![{}])", listed(reads(items)?))),
            Op::Get(d, a, i) => (*d, format!("r{a}.{i}.clone()")),
            Op::IsVariant(d, a, v) => {
                let made = self.made(reg_ty(f, *a)?);
                (*d, format!("matches!(&*r{a}, {made}::V{v}(..))"))
            }
            Op::Payload(d, a, v, k) => (*d, self.payload(reg_ty(f, *a)?, *a, *v, *k)?),
            Op::Len(d, a) => match bare(reg_ty(f, *a)?) {
                Ty::Vec(..) => (*d, format!("{}.len() as u64", self.vector(*a))),
                Ty::Str => (*d, format!("r{a}.len() as u64")),
                _ => return Err("the length of a value that is not a vector or string".to_string()),
            },
            Op::Index(d, a, i) => match bare(reg_ty(f, *a)?) {
                Ty::Str => (
                    *d,
                    format!("u64::from(r{a}.as_bytes()[at(i128::from(r{i}), r{a}.len())?])"),
                ),
                _ => {
                    let a = self.vector(*a);
                    (*d, format!("{a}[at(i128::from(r{i}), {a}.len())?].clone()"))
                }
            },
            _ => return Err("an operation that gives no value".to_string()),
        })
    }

    fn fn_at(&self, name: &str) -> R<usize> {
        let at = self.fns.get(name).copied();
        at.ok_or_else(|| format!("the function `{name}` is not declared"))
    }

    /// One field of the variant the value is.
    fn payload(&mut self, t: &Ty, a: Reg, v: u32, k: u32) -> R<String> {
        let Ty::Named(name, args) = bare(t) else {
            return Err("a field of a value that is no variant".to_string());
        };
        let variants = self.fields(name, args)?;
        let fields = variants.get(v as usize).map(|(_, ts)| ts.len());
        let Some(fields) = fields.filter(|n| (k as usize) < *n) else {
            return Err("a field a variant does not have".to_string());
        };
        let made = self.made(t);
        let binds = (0..fields).map(|i| if i == k as usize { "x" } else { "_" }.to_string());
        Ok(format!(
            "match &*r{a} {{ {made}::V{v}({}) => x.clone(), _ => return Err(Box::new(Fault::Internal(\"a field of another variant\"))) }}",
            listed(binds)
        ))
    }

    /// A declared or lifted function as a value, with what it holds.
    fn function(&mut self, f: &'m Func, d: Reg, name: &str, held: &[Reg]) -> R<String> {
        let t = reg_ty(f, d)?;
        let Ty::Fn(ps, _) = bare(t) else {
            return Err("a function held as a value that is not one".to_string());
        };
        let at = self.fn_at(name)?;
        let made = self.made(t);
        let ps = self.tys(ps)?;
        let mut lets = String::new();
        let mut args = String::new();
        for (k, r) in held.iter().enumerate() {
            let _ = write!(lets, "let c{k} = {}; ", own(f, &self.taken, *r)?);
            let _ = write!(args, ", c{k}.clone()");
        }
        let mut takes = String::new();
        for (k, p) in ps.iter().enumerate() {
            let _ = write!(takes, ", a{k}: {p}");
            let _ = write!(args, ", a{k}");
        }
        Ok(format!(
            "{{ {lets}{made}(Rc::new(move |rt: &mut Rt{takes}| f{at}(rt{args}))) }}"
        ))
    }

    /// A built-in as a value.
    fn prim_value(&mut self, t: &Ty, name: &str) -> R<String> {
        let Ty::Fn(ps, ret) = bare(t) else {
            return Err("a built-in held as a value that is not a function".to_string());
        };
        let made = self.made(t);
        let rust = self.tys(ps)?;
        let takes: String = (rust.iter().enumerate())
            .map(|(k, p)| format!(", a{k}: {p}"))
            .collect();
        let args: Vec<String> = (0..ps.len()).map(|k| format!("a{k}")).collect();
        let tys: Vec<&Ty> = ps.iter().collect();
        let body = self.prim(name, &args, &tys, ret)?;
        Ok(format!(
            "{made}(Rc::new(move |rt: &mut Rt{takes}| Ok({body})))"
        ))
    }

    /// A call of a built-in: `args` are expressions that own their
    /// values, of the types `tys`, and the result has type `ret`.
    fn prim(&mut self, name: &str, args: &[String], tys: &[&Ty], ret: &Ty) -> R<String> {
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
            "rfft" => self.fft_pair_result(&format!("rfft_f32(&{})", arg(0)?), ret)?,
            "irfft" => self.fft_vec_result(
                &format!("irfft_f32(&{}, &{}, {})", arg(0)?, arg(1)?, arg(2)?),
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

fn reg_ty(f: &Func, r: Reg) -> R<&Ty> {
    let t = f.regs.get(r as usize);
    t.ok_or_else(|| format!("the register {r} has no type"))
}

/// The value of a register, to own: the value itself where the read is
/// the one in [`taken`], and a copy elsewhere.
fn own(f: &Func, taken: &HashSet<Reg>, r: Reg) -> R<String> {
    if taken.contains(&r) {
        return Ok(format!("r{r}"));
    }
    read(f, r)
}

/// A copy of the value of a register.
fn read(f: &Func, r: Reg) -> R<String> {
    Ok(if copied(reg_ty(f, r)?) {
        format!("r{r}")
    } else {
        format!("r{r}.clone()")
    })
}

fn constant(c: &Const) -> String {
    match c {
        Const::Int(n) => format!("{n}i64"),
        Const::Nat(n) => format!("{n}u64"),
        Const::F64(x) => format!("f64::from_bits({:#x}u64)", x.to_bits()),
        Const::F32(x) => format!("f32::from_bits({:#x}u32)", x.to_bits()),
        Const::Bool(b) => b.to_string(),
        Const::Str(s) => format!("Rc::from({s:?})"),
    }
}

/// Arithmetic on two numbers of type `t`, named by `x` and `y`.
fn scalar(op: BinOp, t: &Ty, x: &str, y: &str) -> R<String> {
    let (word, sign) = match op {
        BinOp::Add => ("add", "+"),
        BinOp::Sub => ("sub", "-"),
        BinOp::Mul => ("mul", "*"),
        BinOp::Div => ("div", "/"),
        BinOp::Rem => ("rem", "%"),
        _ => return Err("not an arithmetic operation".to_string()),
    };
    let divides = matches!(op, BinOp::Div | BinOp::Rem);
    Ok(match t {
        Ty::Int if divides => format!("{word}_i64({x}, {y})?"),
        Ty::Nat if divides => format!("{word}_u64({x}, {y})?"),
        Ty::Int | Ty::Nat => format!("{x}.checked_{word}({y}).ok_or(Fault::Overflow)?"),
        // No NaN is replaced by the one the interpreter keeps: this
        // file has no way to tell one NaN from another. See the module
        // documentation.
        Ty::F64 | Ty::F32 => format!("({x} {sign} {y})"),
        _ => return Err("arithmetic on values that are not numbers".to_string()),
    })
}

fn number(t: &Ty) -> R<&'static str> {
    Ok(match t {
        Ty::Int => "i64",
        Ty::Nat => "u64",
        Ty::F64 => "f64",
        Ty::F32 => "f32",
        _ => return Err("arithmetic on values that are not numbers".to_string()),
    })
}

fn bin(op: BinOp, t: &Ty, a: Reg, b: Reg) -> R<String> {
    let sign = match op {
        BinOp::Eq => "==",
        BinOp::Ne => "!=",
        BinOp::Lt => "<",
        BinOp::Le => "<=",
        BinOp::Gt => ">",
        BinOp::Ge => ">=",
        BinOp::And | BinOp::Or => return Err("`and` and `or` are not operations".to_string()),
        _ => "",
    };
    let t = bare(t);
    if matches!(op, BinOp::Eq | BinOp::Ne) {
        return Ok(format!("r{a} {sign} r{b}"));
    }
    if !sign.is_empty() {
        number(t)?;
        return Ok(format!("r{a} {sign} r{b}"));
    }
    if let Ty::Vec(e, _) = t {
        let n = number(bare(e))?;
        let each = scalar(op, bare(e), "x", "y")?;
        return Ok(format!(
            "zip(&r{a}[..], &r{b}[..], |x: {n}, y: {n}| Ok({each}))?"
        ));
    }
    scalar(op, t, &format!("r{a}"), &format!("r{b}"))
}

/// The register and the value of an operation whose check is proven
/// never to fail, by the theorem `id`, and how many `unsafe` blocks the
/// value has.
fn proven(f: &Func, op: &Op, id: &str, held: &[Reg]) -> R<(Reg, String, usize)> {
    let whole = |r: Reg| -> R<()> {
        match bare(reg_ty(f, r)?) {
            Ty::Int | Ty::Nat => Ok(()),
            _ => Err("a proof of arithmetic that is not on whole numbers".to_string()),
        }
    };
    Ok(match op {
        Op::Bin(d, op, a, b) => {
            let word = match op {
                BinOp::Add => "add",
                BinOp::Sub => "sub",
                BinOp::Mul => "mul",
                BinOp::Div => "div",
                BinOp::Rem => "rem",
                _ => return Err("a proof of an operation that has no check".to_string()),
            };
            whole(*a)?;
            let value = format!("/* PROOF: {id} */ r{a}.wrapping_{word}(r{b})");
            (*d, value, 0)
        }
        Op::Un(d, UnOp::Neg, a) => {
            whole(*a)?;
            (*d, format!("/* PROOF: {id} */ r{a}.wrapping_neg()"), 0)
        }
        Op::Index(d, a, i) => {
            let letter = if held.contains(a) { 'h' } else { 'r' };
            let value = format!(
                "/* PROOF: {id} */ unsafe {{ core::hint::assert_unchecked((r{i} as usize) < {letter}{a}.len()); {letter}{a}.get_unchecked(r{i} as usize) }}.clone()"
            );
            (*d, value, 1)
        }
        // The number is the place: the theorem is the check left out.
        Op::Prim(d, name, args) if name == "fin" && args.len() == 2 => {
            (*d, format!("/* PROOF: {id} */ r{}", args[1]), 0)
        }
        _ => return Err("a proof of an operation that has no check".to_string()),
    })
}

fn negated(t: &Ty, x: &str) -> R<String> {
    Ok(match t {
        Ty::Int => format!("{x}.checked_neg().ok_or(Fault::Overflow)?"),
        Ty::F64 | Ty::F32 => format!("(-{x})"),
        _ => return Err("`-` on a value that is not an Int or a float".to_string()),
    })
}

fn un(op: UnOp, t: &Ty, a: Reg) -> R<String> {
    match (op, bare(t)) {
        (UnOp::Not, Ty::Bool) => Ok(format!("!r{a}")),
        (UnOp::Not, _) => Err("`!` on a value that is not a Bool".to_string()),
        (UnOp::Neg, Ty::Vec(e, _)) => {
            let n = number(bare(e))?;
            let each = negated(bare(e), "x")?;
            Ok(format!("each(&r{a}[..], |x: {n}| Ok({each}))?"))
        }
        (UnOp::Neg, t) => negated(t, &format!("r{a}")),
    }
}

/// Whether any function in the module can recurse (directly, mutually, or via indirect `CallReg`).
fn has_recursion(module: &Module) -> bool {
    fn uses_variant(ops: &[Op]) -> bool {
        ops.iter()
            .any(|op| matches!(op, Op::Variant(..)) || inner(op).into_iter().any(uses_variant))
    }
    if module.fns.iter().any(|f| uses_variant(&f.body)) {
        for (name, def) in &module.types {
            if matches!(name.as_str(), "Option" | "Result" | "IoError") {
                continue;
            }
            if let crate::types::TypeDefBody::Variants(vs) = &def.body {
                if vs.iter().any(|(_, fields)| !fields.is_empty()) {
                    return true;
                }
            }
        }
    }
    fn collect_calls(ops: &[Op], out: &mut Vec<String>, indirect: &mut bool) {
        for op in ops {
            match op {
                Op::Call(_, name, _) | Op::FnRef(_, name) | Op::Closure(_, name, _) => {
                    out.push(name.clone())
                }
                Op::CallReg(_, _, _) => *indirect = true,
                Op::If(_, t, e) => {
                    collect_calls(t, out, indirect);
                    collect_calls(e, out, indirect);
                }
                Op::Block(b) | Op::Loop(b) | Op::For(_, _, _, b) => collect_calls(b, out, indirect),
                _ => {}
            }
        }
    }
    let mut edges: std::collections::HashMap<&str, Vec<String>> = std::collections::HashMap::new();
    let mut indirect = false;
    for f in &module.fns {
        let mut calls = Vec::new();
        collect_calls(&f.body, &mut calls, &mut indirect);
        if indirect {
            return true;
        }
        edges.insert(f.name.as_str(), calls);
    }
    let mut color: std::collections::HashMap<&str, u8> = std::collections::HashMap::new();
    fn dfs<'a>(
        u: &'a str,
        edges: &'a std::collections::HashMap<&'a str, Vec<String>>,
        color: &mut std::collections::HashMap<&'a str, u8>,
    ) -> bool {
        color.insert(u, 1);
        if let Some(nexts) = edges.get(u) {
            for v in nexts {
                match color.get(v.as_str()).copied().unwrap_or(0) {
                    1 => return true,
                    0 if dfs(v.as_str(), edges, color) => return true,
                    _ => {}
                }
            }
        }
        color.insert(u, 2);
        false
    }
    for f in &module.fns {
        if color.get(f.name.as_str()).copied().unwrap_or(0) == 0
            && dfs(f.name.as_str(), &edges, &mut color)
        {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use crate::io::{DENIED, IO_FAILED, NOT_FOUND, NOT_TEXT};
    use crate::types::TypeDefBody;

    /// The runtime in the emitted file names each `IoError` by its
    /// index. The indices are those of the interpreter, and the prelude
    /// declares the variants in that order.
    #[test]
    fn the_emitted_runtime_names_io_errors_as_the_interpreter_does() {
        assert_eq!([NOT_FOUND, DENIED, NOT_TEXT, IO_FAILED], [0, 1, 2, 3]);
        for (kind, index) in [("NotFound", 0), ("PermissionDenied", 1), ("InvalidData", 2)] {
            let arm = format!("ErrorKind::{kind} => {index},");
            assert!(super::RUNTIME.contains(&arm), "{arm}");
        }
        // Every other kind is the last index, as in the interpreter.
        let rest = format!("_ => {IO_FAILED},");
        assert_eq!(super::RUNTIME.matches(&rest).count(), 1, "{rest}");
        assert_eq!(super::RUNTIME.matches("ErrorKind::").count(), 4);
        let prog = crate::parse::parse("def main : Int := 1\n").unwrap();
        let module = crate::lower::lower(&crate::check::check(&prog).unwrap());
        let TypeDefBody::Variants(variants) = &module.types["IoError"].body else {
            panic!("`IoError` is not a sum type");
        };
        let names: Vec<&str> = variants.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["NotFound", "Denied", "NotText", "IoFailed"]);
    }

    /// The lines of the emitted Rust that call the first function.
    fn calls(src: &str) -> Vec<String> {
        let prog = crate::parse::parse(src).unwrap();
        let module = crate::lower::lower(&crate::check::check(&prog).unwrap());
        let text = super::emit(&module, "t.ruchy").unwrap();
        let calls = text.lines().filter(|l| l.contains("= f0(rt"));
        calls.map(str::to_string).collect()
    }

    const LEN: &str = "type L := | Nil | Cons Int L\n\
        def len (l : L) (n : Int) : Int := match l | Nil => n | Cons x rest => len rest (n + 1)\n";

    /// Every function and every function value gives its fault behind
    /// a pointer, so no result is as wide as a fault.
    #[test]
    fn a_fault_is_behind_a_pointer_in_every_result() {
        let src = "def twice (f : Int -> Int) (x : Int) : Int := f (f x)\n\
                   def inc (x : Int) : Int := x + 1\ndef main : Int := twice inc 1\n";
        let prog = crate::parse::parse(src).unwrap();
        let module = crate::lower::lower(&crate::check::check(&prog).unwrap());
        let text = super::emit(&module, "t.ruchy").unwrap();
        let digit = |l: &str| l.as_bytes().get(4).is_some_and(u8::is_ascii_digit);
        let made = |l: &&str| (l.starts_with("fn f") && digit(l)) || l.starts_with("struct T");
        let made: Vec<&str> = text.lines().filter(made).collect();
        assert_eq!(made.len(), 4, "{made:?}");
        for line in made {
            assert!(line.contains("-> Result<"), "{line}");
            assert!(line.contains(", Box<Fault>>"), "{line}");
        }
    }

    fn text(src: &str) -> String {
        let prog = crate::parse::parse(src).unwrap();
        let module = crate::lower::lower(&crate::check::check(&prog).unwrap());
        super::emit(&module, "t.ruchy").unwrap()
    }

    /// A loop that writes elements of a vector, and does nothing else
    /// with it but read elements, makes it its own once, before the
    /// loop, and not at each write.
    #[test]
    fn a_vector_written_in_a_loop_is_held_for_the_loop() {
        let text = text(
            "def main : f64 :=\n  let mut a := zeros 4\n  for i in 0..4 do\n    \
             a[i] := a[i] + 1.0\n  a[0]\n",
        );
        assert_eq!(text.matches("Rc::make_mut(").count(), 1, "{text}");
        let (before, after) = text.split_once("Rc::make_mut(").unwrap();
        assert!(!before.contains("'l0:"), "{text}");
        assert!(after.contains("'l0:"), "{text}");
    }

    /// Two loops, one in the other: the vector is held once, for the
    /// outer one.
    #[test]
    fn a_vector_is_held_for_the_outermost_loop_that_can() {
        let text = text(
            "def main : f64 :=\n  let mut a := zeros 4\n  for r in 0..3 do\n    \
             for i in 0..4 do\n      a[i] := 1.0\n  a[0]\n",
        );
        assert_eq!(text.matches("Rc::make_mut(").count(), 1, "{text}");
        let (before, _) = text.split_once("Rc::make_mut(").unwrap();
        assert!(!before.contains("'l0:"), "{text}");
    }

    /// A loop that also uses the vector whole holds nothing: here the
    /// outer loop copies it, so only the inner loop holds it.
    #[test]
    fn a_vector_used_whole_in_a_loop_is_not_held_for_it() {
        let text = text(
            "def main : f64 :=\n  let mut a := zeros 4\n  let mut s := 0.0\n  \
             for r in 0..3 do\n    for i in 0..4 do\n      a[i] := 1.0\n    \
             let b := a\n    s := s + b[0]\n  s\n",
        );
        assert_eq!(text.matches("Rc::make_mut(").count(), 1, "{text}");
        let (before, _) = text.split_once("Rc::make_mut(").unwrap();
        assert_eq!(before.matches("'l0:").count(), 1, "{text}");
    }

    /// A vector a loop only reads elements of is borrowed once, before
    /// the loop, and each read is of the slice.
    #[test]
    fn a_vector_read_in_a_loop_is_borrowed_for_the_loop() {
        let text = text(
            "def main : f64 :=\n  let a := zeros 4\n  let mut s := 0.0\n  for i in 0..4 do\n    \
             s := s + a[i]\n  s\n",
        );
        assert_eq!(text.matches(".as_slice();").count(), 1, "{text}");
        assert_eq!(text.matches("Rc::make_mut(").count(), 0, "{text}");
        let (before, after) = text.split_once(".as_slice();").unwrap();
        assert!(!before.contains("'l0:"), "{text}");
        assert!(after.contains("= h"), "{text}");
    }

    /// A value made and then read at one place is handed over, not
    /// copied.
    #[test]
    fn a_value_read_at_one_place_is_taken() {
        let calls = calls(&format!("{LEN}def main : Int := len (Cons 1 Nil) 0\n"));
        assert_eq!(calls.len(), 2, "{calls:?}");
        for call in &calls {
            assert!(!call.contains(".clone()"), "{call}");
        }
    }

    /// A value read at two places, or handed in from outside the list
    /// that reads it, is copied at each.
    #[test]
    fn a_value_read_at_two_places_is_copied() {
        let two = "def main : Int :=\n  let a := Cons 1 Nil\n  len a 0 + len a 0\n";
        let calls = calls(&format!("{LEN}{two}"));
        assert_eq!(calls.len(), 3, "{calls:?}");
        assert!(!calls[0].contains(".clone()"), "{}", calls[0]);
        assert!(calls[1].contains(".clone()"), "{}", calls[1]);
        assert!(calls[2].contains(".clone()"), "{}", calls[2]);
        let param = "def again (l : L) : Int := len l 0\ndef main : Int := again Nil\n";
        let calls = super::tests::calls(&format!("{LEN}{param}"));
        assert!(calls[1].contains(".clone()"), "{}", calls[1]);
    }

    /// A register written in a list and read once inside a loop in it
    /// is read each time round, so it is not taken.
    #[test]
    fn a_value_read_in_a_loop_it_was_made_outside_is_not_taken() {
        use crate::ir::Op;
        // Register 0 is read at one place, inside the loop; register 1
        // at one place, after its write in the same list.
        let reads = [1, 1, 1];
        let made = Op::List(0, Vec::new());
        let inside = Op::Loop(vec![Op::Move(1, 0), Op::Move(2, 1), Op::Break(0)]);
        let mut out = std::collections::HashSet::new();
        super::pick(&[made, inside], &reads, &mut out);
        assert_eq!(out.into_iter().collect::<Vec<_>>(), [1]);
        let mut reads = [0; 3];
        super::count(
            &[Op::Loop(vec![Op::Move(1, 0), Op::Ret(1)]), Op::Move(2, 0)],
            &mut reads,
        );
        assert_eq!(reads, [2, 1, 0]);
    }
}
