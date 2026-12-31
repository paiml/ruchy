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
//! | either, in a loop that goes along a row | `unsafe { *q.wrapping_add(j as usize) }`, `q` the start of the row | the same, and no other use of a written vector in the loop: see `window.rs` | the same |
//! | `fin a i` | `i`, not `unsafe` | nothing here; an index by the result may be unchecked, see below | the same |
//!
//! For the `unsafe` rows the statement is read back
//! (`vc::inside`) and a theorem that states anything else is not used.
//!
//! A value of type `Fin n` is taken to be below the length of every
//! vector of size `n`, so an index by one is proven from its type. That
//! rests on the checker: only `fin a i` makes one, with its check made
//! or proven, and the checker gives the type `Fin n` to nothing else.
//!
//! - A register is a local of its type. `Int` is `i64`, `Nat` is `u64`,
//!   a string is `Rc<str>`, a vector is `Rc<Vec<T>>`; one of indices is
//!   `Rc<Vec<u8>>`, `u16` or `u32` where they all fit: see `narrow`. Each tuple type,
//!   each record type and each function type is a struct, and each sum
//!   type is an enum behind an `Rc`. A declared type with parameters is
//!   written once for each set of arguments it is used with.
//! - A loop takes each vector it only reads and writes elements of as
//!   one slice before its first turn: see `held`. A nest that adds the
//!   rows of a table into a small one takes eight rows at a time: see
//!   `jam`.
//! - A proven product that is an earlier one and a register, as
//!   `(r + 1) * d` is `r * d` and `d`, is written as that sum: see `sums`.
//! - A `Result` of a solver that the program only looks into is no value
//!   of that type, and the vector in it is used where it is: see `lent`.
//! - A vector of `zeros` or `fill` made at each turn of a loop is the one
//!   of the turn before, filled again, if nothing else has it: see `again`.
//! - A function gives `Result<T, Box<Fault>>`: the fault is behind a
//!   pointer so that a result with a number in it comes back in
//!   registers, and memory for it is asked for only when a program
//!   faults. The checks the interpreter
//!   makes are made: integer overflow, division by zero, indices,
//!   contracts and the depth of calls. Two limits differ, below.
//! - Floats are computed as the interpreter computes them, but for one
//!   thing. The interpreter replaces every NaN result by one NaN; this
//!   file replaces none, and is written so that nothing in it can tell
//!   two NaNs apart: the sign of a float is read only where it is printed
//!   and by `copysign`, which takes a NaN as positive, every comparison
//!   with a NaN gives the same whichever NaN it is, every operation on
//!   a NaN gives a NaN, and a NaN is printed as `NaN`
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

mod again;
pub(crate) mod alias;
pub(crate) use alias::{count as count_named, named};
mod choice;
mod fusion;
mod held;
mod jam;
mod kernels;
mod last;
mod lent;
mod maps;
mod narrow;
#[cfg(not(target_family = "wasm"))]
pub(crate) mod plain;
#[cfg(not(target_family = "wasm"))]
mod plain_expr;
#[cfg(not(target_family = "wasm"))]
mod plain_prims;
mod prims;
mod recursion;
mod runtime;
mod strips;
mod sums;
mod window;

use last::{element, own, read};
use recursion::has_recursion;
pub(crate) use recursion::runs;
use runtime::assemble_runtime;
#[cfg(test)]
use runtime::RUNTIME;

use crate::ast::{BinOp, UnOp};
use crate::ir::{Cond, Const, Func, Module, Op, Reg};
use crate::oblige::{Kind, Obligation, Status};
use crate::regs::RegSet;
use crate::types::{Size, Ty, TypeDefBody};
use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::rc::Rc;

/// Finite table of provably bit-exact Rust lowering schedules (Unified Spec v3.1 Phase 3).
/// Untrusted-Hint invariant: selecting any arm preserves 0-ULP parity and Lean proofs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RustSchedule {
    /// S0: `&[T]` loop slices + checked arithmetic (retains Lean proof comments & unchecked indexing).
    SliceChecked = 0,
    /// S1: `&[T]` loop slices + `wrapping_*` on Lean-proved arithmetic (legacy default).
    SliceWrapping = 1,
    /// S2: `&[T; N]` fixed-size loop array refs + checked arithmetic (avoids x86 LLVM gather hazards).
    FixedArrayChecked = 2,
    /// S3: `&[T; N]` fixed-size loop array refs + `wrapping_*` on Lean-proved arithmetic (ARM64 NEON).
    FixedArrayWrapping = 3,
}

impl RustSchedule {
    pub const ALL: [Self; 4] = [
        Self::SliceChecked,
        Self::SliceWrapping,
        Self::FixedArrayChecked,
        Self::FixedArrayWrapping,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SliceChecked => "s0",
            Self::SliceWrapping => "s1",
            Self::FixedArrayChecked => "s2",
            Self::FixedArrayWrapping => "s3",
        }
    }

    pub fn from_arm(idx: usize) -> Self {
        Self::ALL.get(idx).copied().unwrap_or(Self::SliceWrapping)
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "s0" | "slice-checked" => Some(Self::SliceChecked),
            "s1" | "slice-wrapping" => Some(Self::SliceWrapping),
            "s2" | "array-checked" => Some(Self::FixedArrayChecked),
            "s3" | "array-wrapping" => Some(Self::FixedArrayWrapping),
            _ => None,
        }
    }

    pub const fn use_fixed_array(self) -> bool {
        matches!(self, Self::FixedArrayChecked | Self::FixedArrayWrapping)
    }

    pub const fn use_wrapping_arith(self) -> bool {
        matches!(self, Self::SliceWrapping | Self::FixedArrayWrapping)
    }
}

/// The built-ins that are written as Rust.
pub const PRIMS: [&str; 134] = [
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
    "nat_to_f64",
    "nat_to_f32",
    "wrapping_add",
    "wrapping_sub",
    "wrapping_mul",
    "sum_f32",
    "sqrt_f64",
    "sqrt_f32",
    "is_finite_f64",
    "is_finite_f32",
    "exp_f64",
    "ln_f64",
    "sin_f64",
    "cos_f64",
    "tanh_f64",
    "abs_f64",
    "floor_f64",
    "ceil_f64",
    "trunc_f64",
    "nearest_f64",
    "atan2_f64",
    "atan_f64",
    "asin_f64",
    "acos_f64",
    "sinh_f64",
    "cosh_f64",
    "log2_f64",
    "log10_f64",
    "tan_f64",
    "hypot_f64",
    "expm1_f64",
    "ln1p_f64",
    "sigmoid_f64",
    "softplus_f64",
    "clamp_f64",
    "lerp_f64",
    "smoothstep_f64",
    "abs_f32",
    "ceil_f32",
    "floor_f32",
    "trunc_f32",
    "nearest_f32",
    "min_f32",
    "max_f32",
    "copysign_f32",
    "clamp_f32",
    "lerp_f32",
    "fma_f32",
    "smoothstep_f32",
    "hypot_f32",
    "exp2_f64",
    "cbrt_f64",
    "erf_f64",
    "gelu_f64",
    "silu_f64",
    "sign_f64",
    "relu_f64",
    "relu_f32",
    "pow_f64",
    "min_f64",
    "max_f64",
    "copysign_f64",
    "print",
    "read_file",
    "write_file",
    "append_file",
    "remove_file",
    "exit",
    "exec",
    "exec_ok",
    "pipe",
    "exec_timeout",
    "json_get",
    "secret_file",
    "secret_env",
    "env_var",
    "args",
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
    "syrk",
    "syr2k",
    "trmm",
    "symm",
    "trsm",
    "fft",
    "ifft",
    "rfft",
    "irfft",
    "dft",
    "fft2",
    "fft3",
    "ifft3",
    "fft_batched",
    "philox",
    "threefry",
    "threefry_f64",
    "csr",
    "sparse_identity",
    "sparse_dense",
    "spmm",
    "spgemm",
    "masked",
    "observed_counts",
    "filter_columns",
    "column_means",
    "sparse_column_means",
    "knn_graph",
    "tensor",
    "reshape",
    "matmul",
    "batch_matmul",
    "outer",
    "trace",
    "einsum",
];

/// The start of the message when a built-in is not written as Rust.
pub const NOT_YET: &str = "this built-in is not yet written as Rust:";

/// The line of a file with no `unsafe`.
const FORBID: &str = "#![forbid(unsafe_code)]";

/// The stack of the thread the program runs on, in bytes.
const STACK: u64 = 64 << 20;

/// Minimal runtime core emitted into every transpiled file.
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
    /// The functions that do nothing but compute.
    pure: HashSet<&'m str>,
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
    taken: Rc<RegSet>,
    /// The other reads that take the value: see `last`.
    last: last::Last,
    /// The vectors held as `h5` for the loops being written: see `held`.
    held: Vec<Reg>,
    /// Whether a loop around the operation being written is a closure
    /// that takes the vectors in `held`: see `alias`.
    apart: bool,
    /// How many places in the function being written name each register.
    named: Vec<u32>,
    /// Its whole numbers.
    sums: sums::Sums,
    /// The registers whose value comes from an element of a vector.
    data: RegSet,
    /// The registers that surely have a value at the operation being
    /// written: see [`alias::locals`].
    known: Vec<Reg>,
    /// The registers that hold what a kernel gave: see `lent`.
    lent: lent::Lent,
    /// The registers whose vectors are filled again: see `again`.
    again: RegSet,
    /// The registers that hold a vector of short indices: see `narrow`.
    narrow: HashMap<narrow::Place, &'static str>,
    /// The windows of the loops being written: see `window`.
    windows: window::Windows,
    /// Selected bit-exact Rust lowering schedule (`S0..S3`).
    schedule: RustSchedule,
    plan: fusion::FusionPlan,
    out: String,
}

/// How the operations of a loop use registers. `set`: a write of an
/// element puts the vector back where it came from. `got`: an element
/// or the length is read. `other`: any use but as the vector of one of
/// those.
#[derive(Default)]
struct Uses {
    set: RegSet,
    got: RegSet,
    other: RegSet,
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
    let mut out: Vec<Reg> = free.filter(vector).copied().collect();
    out.sort();
    let set = |r| (r, all.set.contains(&r));
    out.into_iter().map(set).collect()
}

/// The lists of operations directly inside one.
pub(crate) fn inner(op: &Op) -> Vec<&[Op]> {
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
fn pick(ops: &[Op], reads: &[u32], out: &mut RegSet) {
    let mut here = RegSet::default();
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
fn taken(f: &Func) -> RegSet {
    let mut reads = vec![0; f.regs.len()];
    let conds = || f.requires.iter().chain(&f.ensures);
    count(&f.body, &mut reads);
    for c in conds() {
        count(&c.ops, &mut reads);
        if let Some(n) = reads.get_mut(c.holds as usize) {
            *n += 1;
        }
    }
    let mut out = HashSet::default();
    pick(&f.body, &reads, &mut out);
    alias::outside(&f.body, &mut out);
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
fn func_proofs(
    f: usize,
    func: &Func,
    module: &Module,
    places: Vec<&Op>,
    found: &[Obligation],
    map: &mut HashMap<*const Op, String>,
) -> R<()> {
    let differ = || format!("`{}`: the proofs are not of its obligations", func.name);
    if !found.iter().any(|o| o.status == Status::Proven) {
        return Ok(());
    }
    let goals = crate::vc::goals_in_module(func, module);
    if places.len() != goals.len() {
        return Err(differ());
    }
    for (g, ((goal, place), o)) in goals.iter().zip(places).zip(found).enumerate() {
        if o.kind != goal.kind {
            return Err(differ());
        }
        if o.status == Status::Proven && enough(goal) {
            map.insert(place as *const Op, crate::vc::name(f, g));
        }
    }
    Ok(())
}

fn proofs(module: &Module, found: &[Obligation]) -> R<HashMap<*const Op, String>> {
    let mut map = HashMap::default();
    let mut at = 0;
    for (f, func) in module.fns.iter().enumerate() {
        let places = crate::oblige::places(func);
        let own = found[at..]
            .iter()
            .take_while(|o| o.func == func.name)
            .count();
        let differ = || format!("`{}`: the proofs are not of its obligations", func.name);
        let first = own.checked_sub(places.len()).ok_or_else(differ)?;
        let slice = &found[at + first..at + own];
        at += own;
        func_proofs(f, func, module, places, slice, &mut map)?;
    }
    Ok(map)
}

/// As [`emit`], without the checks that `found` says are proven never to
/// fail. `found` is `oblige::all` of the module after `vc::mark`. An
/// index that is proven is read or written in an `unsafe` block that
/// names its theorem; arithmetic that is proven is written as wrapping
/// arithmetic, which is not `unsafe`.
pub fn emit_proven(module: &Module, file: &str, found: &[Obligation]) -> R<String> {
    emit_proven_with_schedule(module, file, found, RustSchedule::SliceWrapping)
}

/// As [`emit_proven`], parameterized by a provably bit-exact [`RustSchedule`] (`S0..S3`).
pub fn emit_proven_with_schedule(
    module: &Module,
    file: &str,
    found: &[Obligation],
    schedule: RustSchedule,
) -> R<String> {
    module.verify_types()?;
    written(module, file, proofs(module, found)?, schedule)
}

/// The module as a Rust source file. `file` is the name the program has
/// in what the file reports.
pub fn emit(module: &Module, file: &str) -> R<String> {
    emit_with_schedule(module, file, RustSchedule::SliceChecked)
}

/// As [`emit`], parameterized by a provably bit-exact [`RustSchedule`] (`S0..S3`).
pub fn emit_with_schedule(module: &Module, file: &str, schedule: RustSchedule) -> R<String> {
    module.verify_types()?;
    written(module, file, HashMap::default(), schedule)
}

fn written(
    module: &Module,
    file: &str,
    proofs: HashMap<*const Op, String>,
    schedule: RustSchedule,
) -> R<String> {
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
        pure: fusion::pure(module),
        made: Vec::new(),
        shows: Vec::new(),
        labels: Vec::new(),
        label: 0,
        proofs,
        unsafes: 0,
        taken: Rc::new(HashSet::default()),
        last: HashSet::default(),
        held: Vec::new(),
        apart: false,
        named: Vec::new(),
        sums: sums::Sums::default(),
        data: HashSet::default(),
        known: Vec::new(),
        lent: lent::Lent::default(),
        again: HashSet::default(),
        narrow: narrow::find(module),
        windows: window::Windows::default(),
        schedule,
        plan: fusion::FusionPlan::default(),
        out: String::new(),
    };
    // Emit body first so `assemble_runtime` includes only the helpers this module uses.
    for (i, f) in module.fns.iter().enumerate() {
        e.func(i, f)?;
    }
    let _ = e.show(&module.fns[main].ret);
    let _ = writeln!(
        e.out,
        "\nfn run() -> i32 {{\n    let mut rt = Rt {{ depth: 0, regs: 0, out: std::io::stdout() }};\n    \
         match f{main}(&mut rt) {{\n        Ok(v) => {{\n            let mut s = String::new();\n            \
         show(&v, false, &mut s);\n            s.push('\\n');\n            \
         let _ = rt.out.lock().write_all(s.as_bytes());\n            0\n        }}\n        \
         Err(fault) => {{\n            \
         let _ = writeln!(std::io::stderr(), \"{{FILE}}: fault: {{fault}}\");\n            3\n        }}\n    }}\n}}\n\n\
"
    );
    let recursive = has_recursion(module);
    if recursive {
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
    let runtime = assemble_runtime(&e.out, &kernels::of(module, &e.out));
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

    /// The type of the elements if the register holds a vector of indices in
    /// fewer than 8 bytes.
    fn narrow(&self, f: &Func, r: Reg) -> Option<&'static str> {
        if self.narrow.is_empty() {
            return None;
        }
        let at = self.fns.get(f.name.as_str())?;
        self.narrow.get(&(*at, r)).copied()
    }

    /// The Rust type of a register.
    fn of_reg(&mut self, f: &Func, r: Reg) -> R<String> {
        if let Some(item) = self.narrow(f, r) {
            return Ok(format!("Rc<Vec<{item}>>"));
        }
        let t = reg_ty(f, r)?;
        if self.lent.vectors.contains(&r) {
            return Ok(self.ty(t)?.replace("Rc<Vec<", "&Vec<").replace(">>", ">"));
        }
        if let (true, Ty::Named(_, args)) = (self.lent.results.contains(&r), bare(t)) {
            let of = args.first().ok_or("a `Result` of nothing")?;
            let vector = self.ty(of)?.replace("Rc<Vec<", "Vec<").replace(">>", ">");
            return Ok(format!("Result<{vector}, (u32, u64)>"));
        }
        self.ty(t)
    }

    fn tys(&mut self, ts: &[Ty]) -> R<Vec<String>> {
        ts.iter().map(|t| self.ty(t)).collect()
    }

    /// The value of `r` for a built-in: a copy, or the reference it holds.
    fn copy(&self, f: &Func, r: Reg) -> R<String> {
        if self.lent.vectors.contains(&r) {
            return Ok(format!("r{r}"));
        }
        read(f, r)
    }

    /// The variant of `Show` that writes a value of type `t`.
    fn show(&mut self, t: &Ty) -> String {
        let t = plain(t, true);
        let at = self.shows.iter().position(|s| *s == t).unwrap_or_else(|| {
            self.shows.push(t);
            self.shows.len() - 1
        });
        format!("S{at}")
    }

    /// The fields of a declared type used with these arguments: of a
    /// record, or of each variant with its name.
    fn fields(&self, name: &str, args: &[Ty]) -> R<Vec<(String, Vec<Ty>)>> {
        let Some(def) = self.module.types.get(name) else {
            return Err(format!("the type `{name}` is not declared"));
        };
        let by_name: HashMap<String, Ty> = def.params.iter().cloned().zip(args.to_vec()).collect();
        let of = |t: &Ty| t.subst(&by_name, &HashMap::default());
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

    /// Writes `fn show` (flat for a single leaf type, or iterative with
    /// `enum Show` so nested values of any depth can be printed).
    fn show_fns(&mut self) -> R<()> {
        let Some(t0) = self.shows.first().cloned() else {
            return Ok(());
        };
        let rust0 = self.ty(&t0)?;
        let body0 = self.show_body(&t0)?;
        if self.shows.len() == 1 && !body0.contains("work.push(") {
            let _ = writeln!(
                self.out,
                "\nfn show(v: &{rust0}, arg: bool, out: &mut String) {{\n    {}\n}}",
                body0.trim()
            );
            return Ok(());
        }
        let mut variants = format!("\nenum Show<'a> {{ Str(&'static str), S0(&'a {rust0}, bool)");
        let mut arms = format!("        Show::S0(v, arg) => {{ {} }}\n", body0.trim());
        let mut i = 1;
        while let Some(t) = self.shows.get(i).cloned() {
            let rust = self.ty(&t)?;
            let _ = write!(variants, ", S{i}(&'a {rust}, bool)");
            let body = self.show_body(&t)?;
            let _ = writeln!(arms, "        Show::S{i}(v, arg) => {{ {} }}", body.trim());
            i += 1;
        }
        variants.push_str(" }\n");
        self.out.push_str(&variants);
        let _ = writeln!(
            self.out,
            "fn show(v: &{rust0}, arg: bool, out: &mut String) {{\n    \
             let mut work = vec![Show::S0(v, arg)];\n    \
             while let Some(item) = work.pop() {{ match item {{\n        \
             Show::Str(s) => out.push_str(s),\n{arms}    }}}}\n}}"
        );
        Ok(())
    }

    /// `open a, b close`, each field after its name if it has one.
    fn show_fields(&mut self, open: char, close: char, fields: &[(Option<String>, Ty)]) -> String {
        let mut text = format!(
            "                out.push({open:?});\n                work.push(Show::Str({:?}));\n",
            close.to_string()
        );
        for (i, (name, t)) in fields.iter().enumerate().rev() {
            let _ = writeln!(
                text,
                "                work.push(Show::{}(&v.{i}, false));",
                self.show(t)
            );
            let mut before = if i > 0 { ", " } else { "" }.to_string();
            if let Some(name) = name {
                let _ = write!(before, "{name} := ");
            }
            if !before.is_empty() {
                let _ = writeln!(text, "                work.push(Show::Str({before:?}));");
            }
        }
        text
    }

    fn show_variants(&mut self, t: &Ty, variants: &[(String, Vec<Ty>)]) -> String {
        let made = self.made(t);
        let mut text = "                match &**v {\n".to_string();
        for (v, (name, ts)) in variants.iter().enumerate() {
            let binds = listed((0..ts.len()).map(|k| format!("a{k}")));
            let _ = writeln!(text, "                    {made}::V{v}({binds}) => {{");
            let wrap = !ts.is_empty();
            if wrap {
                text += "                        if arg {\n                            out.push('(');\n                            work.push(Show::Str(\")\"));\n                        }\n";
            }
            let _ = writeln!(text, "                        out.push_str({name:?});");
            for (k, t) in ts.iter().enumerate().rev() {
                let show = self.show(t);
                let _ = writeln!(
                    text,
                    "                        work.push(Show::{show}(a{k}, true));\n                        work.push(Show::Str(\" \"));"
                );
            }
            text += "                    }\n";
        }
        text + "                }\n"
    }

    fn show_body(&mut self, t: &Ty) -> R<String> {
        Ok(match t {
            Ty::Secret(_) => "                out.push_str(\"<secret>\");\n".to_string(),
            Ty::Fn(..) => "                out.push_str(\"<fn>\");\n".to_string(),
            Ty::Int => "                wrap(out, v.to_string(), arg && *v < 0);\n".to_string(),
            Ty::Nat | Ty::Fin(_) | Ty::Bool => {
                "                out.push_str(&v.to_string());\n".to_string()
            }
            Ty::F64 | Ty::F32 => {
                "                wrap(out, format!(\"{v:?}\"), arg && v.is_sign_negative() && !v.is_nan());\n"
                    .to_string()
            }
            Ty::Str => "                quoted(out, v);\n".to_string(),
            Ty::Vec(e, _) => format!(
                "                out.push('[');\n                work.push(Show::Str(\"]\"));\n                \
                 for (i, x) in v.iter().enumerate().rev() {{\n                    \
                 work.push(Show::{}(x, false));\n                    \
                 if i > 0 {{\n                        work.push(Show::Str(\", \"));\n                    }}\n                }}\n",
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
        self.again = again::again(f, &self.taken);
        self.lent = lent::find(f);
        self.named = alias::named(f);
        self.sums = sums::Sums::of(f);
        self.data = choice::data(f);
        self.known.clone_from(&f.params);
        self.plan = fusion::analyze(f, &self.pure);
        self.last = last::find(f, &self.again, &self.plan);
        let leaf = fusion::is_leaf(f);
        let mut params = String::new();
        for p in &f.params {
            let _ = write!(params, ", mut r{p}: {}", self.of_reg(f, *p)?);
        }
        let ret = self.ty(&f.ret)?;
        let nregs = f.regs.len();
        let enter = if leaf {
            format!("if rt.depth >= MAX_CALL_DEPTH {{ return Err(Box::new(Fault::Depth)); }} if {nregs} > MAX_STACK_REGISTERS - rt.regs {{ return Err(Box::new(Fault::Registers)); }}")
        } else {
            format!("rt.enter({nregs})?;")
        };
        let inline_attr = if fusion::is_leaf(f) && f.name != "main" {
            "#[inline]\n"
        } else {
            ""
        };
        let _ = writeln!(
            self.out,
            "\n// {}\n{inline_attr}fn f{at}(rt: &mut Rt{params}) -> Result<{ret}, Box<Fault>> {{\n    {enter}",
            f.name
        );
        for r in 0..f.regs.len() {
            let reg = r as Reg;
            if !f.params.contains(&reg)
                && !self.plan.dead_fn_refs.contains(&reg)
                && !self.plan.skip_map_dsts.contains(&reg)
            {
                let text = self.declared(f, reg)?;
                self.line(1, &text);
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
        let before = self.known.len();
        let mut at = 0;
        while let Some(op) = ops.get(at) {
            let two = &ops[at..];
            if self.filled(f, two, depth)? {
                self.known.extend(crate::verify::parts(op).0);
                at += 1;
            } else if let Some([d, a, b]) = choice::cut(f, two, &self.named, &self.sums) {
                self.line(depth, &format!("r{d} = r{a}.saturating_sub(r{b});"));
                at += 1;
            } else {
                self.op(f, op, depth)?;
            }
            self.known.extend(crate::verify::parts(&ops[at]).0);
            at += 1;
        }
        self.known.truncate(before);
        Ok(())
    }

    /// Writes the first two of `ops` as one that fills a vector again, if
    /// that is what they come to: see `again`.
    fn filled(&mut self, f: &'m Func, ops: &'m [Op], depth: usize) -> R<bool> {
        let Some((v, name, args)) = again::made(ops, &self.taken) else {
            return Ok(false);
        };
        if !self.again.contains(&v) || self.narrow(f, v).is_some() {
            return Ok(false);
        }
        let args: R<Vec<String>> = args.iter().map(|r| read(f, *r)).collect();
        self.line(
            depth,
            &format!("{name}_again(&mut r{v}, {})?;", args?.join(", ")),
        );
        Ok(true)
    }

    /// The line that declares the register `r`.
    fn declared(&mut self, f: &Func, r: Reg) -> R<String> {
        let t = self.of_reg(f, r)?;
        let start = if self.again.contains(&r) {
            " = Rc::default()"
        } else {
            ""
        };
        Ok(format!("let mut r{r}: {t}{start};"))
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
            Op::If(..) if self.choice(f, op, depth)? => {}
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
            Op::Loop(ops) | Op::For(_, _, _, ops) => self.any_loop(f, op, ops, depth)?,
            Op::Break(n) => {
                let outer = (self.labels.len().checked_sub(1 + *n as usize))
                    .and_then(|i| self.labels.get(i));
                let Some(label) = outer else {
                    return Err(format!("`break {n}` has nothing to leave"));
                };
                self.line(depth, &format!("break 'l{label};"));
            }
            Op::Ret(r) => self.line(depth, &format!("break 'body {};", self.given(f, op, *r)?)),
            Op::SetIndex(d, a, i, v) => {
                let text = self.set_index(f, op, [*d, *a, *i, *v])?;
                self.line(depth, &text);
            }
            Op::SetField(d, a, i, v) => {
                let from = if d == a {
                    String::new()
                } else {
                    format!("r{d} = r{a}.clone(); ")
                };
                let v = self.keep(reg_ty(f, *d)?, reg_ty(f, *v)?, read(f, *v)?)?;
                let text = format!("{{ let v = {v}; {from}r{d}.{i} = v; }}");
                self.line(depth, &text);
            }
            other => {
                if matches!(other, Op::FnRef(d, _) if self.plan.dead_fn_refs.contains(d))
                    || matches!(other, Op::Prim(d, name, _) if name == "map" && self.plan.skip_map_dsts.contains(d))
                {
                    return Ok(());
                }
                let (d, mut value) = self.value(f, other)?;
                if matches!(other, Op::Index(_, a, _) if self.narrow(f, *a).is_some()) {
                    value = format!("u64::from({value})");
                }
                self.line(depth, &format!("r{d} = {value};"));
            }
        }
        Ok(())
    }

    /// A loop, with the vectors it needs held for it.
    fn any_loop(&mut self, f: &'m Func, op: &'m Op, ops: &'m [Op], depth: usize) -> R<()> {
        let all = held(f, ops);
        let regs: Vec<Reg> = all.iter().map(|(r, _)| *r).collect();
        let new = regs.iter().any(|r| !self.held.contains(r));
        let own = (all.len() > 1
            && all.iter().any(|(_, written)| *written)
            && (new || !self.apart)
            && alias::steady(f, ops, &all))
        .then(|| alias::locals(op, &self.named, &self.known, &self.taken, &regs))
        .flatten();
        if own.is_none() && !new {
            return self.looped(f, op, depth);
        }
        self.hold(f, op, depth, &all, own)
    }

    /// A write of `v` at `i` in the vector `a`, which gives `d`.
    fn set_index(&mut self, f: &Func, op: &Op, [d, a, i, v]: [Reg; 4]) -> R<String> {
        let mut value = own(f, &self.taken, v)?;
        if let Some(item) = self.narrow(f, d) {
            value = narrow::cast(&value, item);
        }
        if let Some(element) = self.windows.element(op) {
            return Ok(format!("{{ let v = {value}; {element} = v; }}"));
        }
        let id = self.proofs.get(&std::ptr::from_ref(op));
        self.unsafes += usize::from(id.is_some());
        if let (Some(id), Some([len, element])) = (id, self.windows.row(op)) {
            return Ok(format!(
                "{{ let v = {value}; debug_assert!((r{i} as usize) < {len}, \"PROOF {id}\"); /* PROOF: {id} */ unsafe {{ {element} = v; }} }}"
            ));
        }
        let from = if d == a {
            String::new()
        } else {
            format!("r{d} = r{a}.clone(); ")
        };
        Ok(match (id, self.held.contains(&d)) {
            (Some(id), true) => format!(
                "{{ let v = {value}; debug_assert!((r{i} as usize) < h{d}.len(), \"PROOF {id}\"); /* PROOF: {id} */ unsafe {{ \
                 *h{d}.get_unchecked_mut(r{i} as usize) = v; }} }}"
            ),
            (None, true) => format!(
                "{{ let k = at(i128::from(r{i}), h{d}.len())?; let v = {value}; h{d}[k] = v; }}"
            ),
            (Some(id), false) => format!(
                "{{ let v = {value}; {from}debug_assert!((r{i} as usize) < r{d}.len(), \"PROOF {id}\"); /* PROOF: {id} */ unsafe {{ \
                 *Rc::make_mut(&mut r{d}).get_unchecked_mut(r{i} as usize) = v; }} }}"
            ),
            (None, false) => format!(
                "{{ let k = at(i128::from(r{i}), r{a}.len())?; let v = {value}; {from}Rc::make_mut(&mut r{d})[k] = v; }}"
            ),
        })
    }

    /// The length the slice of a held vector is written with, if any.
    fn fixed(&self, f: &Func, r: Reg) -> Option<u64> {
        match reg_ty(f, r).map(bare) {
            Ok(Ty::Vec(_, Size::Const(n))) if *n > 0 && self.schedule.use_fixed_array() => Some(*n),
            _ => None,
        }
    }

    /// A loop with the vectors `all` held for it, each with whether the
    /// loop writes it; an outer loop may hold some already. See `held` for
    /// when. With `own`, the loop is a closure that declares those
    /// registers: see `alias`.
    fn hold(
        &mut self,
        f: &'m Func,
        op: &'m Op,
        depth: usize,
        all: &[(Reg, bool)],
        own: Option<Vec<Reg>>,
    ) -> R<()> {
        let before = self.held.len();
        self.line(depth, "{");
        let (mut params, mut args) = (Vec::new(), Vec::new());
        for (r, written) in all {
            let (mark, whole) = if *written {
                ("&mut ", format!("Rc::make_mut(&mut r{r}).as_mut_slice()"))
            } else {
                ("&", format!("r{r}.as_slice()"))
            };
            let Ty::Vec(item, _) = bare(reg_ty(f, *r)?) else {
                return Err(format!("r{r} is held but is no vector"));
            };
            let item = match self.narrow(f, *r) {
                Some(item) => item.to_string(),
                None => self.ty(item)?,
            };
            let (ty, whole) = match self.fixed(f, *r) {
                Some(n) => (
                    format!("{mark}[{item}; {n}]"),
                    format!("std::convert::TryInto::try_into({whole}).map_err(|_| Box::new(Fault::Internal(\"fixed-size slice length mismatch\")))?"),
                ),
                None => (format!("{mark}[{item}]"), whole),
            };
            if !self.held.contains(r) {
                self.line(depth + 1, &format!("let h{r}: {ty} = {whole};"));
                self.held.push(*r);
            }
            params.push(format!("h{r}: {ty}"));
            args.push(format!("{mark}*h{r}"));
        }
        if let Some(own) = own {
            let params = listed(params);
            self.line(
                depth + 1,
                &format!("(|{params}| -> Result<(), Box<Fault>> {{"),
            );
            for r in own {
                if !self.plan.dead_fn_refs.contains(&r) && !self.plan.skip_map_dsts.contains(&r) {
                    let text = self.declared(f, r)?;
                    self.line(depth + 2, &text);
                }
            }
            let outer = std::mem::replace(&mut self.apart, true);
            self.looped(f, op, depth + 2)?;
            self.apart = outer;
            self.line(depth + 2, "Ok(())");
            let args = listed(args);
            self.line(depth + 1, &format!("}})({args})?;"));
        } else {
            self.looped(f, op, depth + 1)?;
        }
        self.held.truncate(before);
        self.line(depth, "}");
        Ok(())
    }

    /// A `Loop` or a `For`, first in blocks of its turns if it can be:
    /// see `jam`.
    fn looped(&mut self, f: &'m Func, op: &'m Op, depth: usize) -> R<()> {
        let (Some(nest), Op::For(_, lo, ..)) = (self.nest(f, op), op) else {
            return self.windowed(f, op, depth);
        };
        self.line(depth, "{");
        let left = self.blocks(f, &nest, depth + 1)?;
        self.line(depth + 1, &format!("let r{lo} = {left};"));
        self.windowed(f, op, depth + 1)?;
        self.line(depth, "}");
        Ok(())
    }

    /// A `Loop` or a `For`, written twice if it can run on
    /// windows of its vectors: see `window`.
    fn windowed(&mut self, f: &'m Func, op: &'m Op, depth: usize) -> R<()> {
        let proven = |op: &Op| self.proofs.contains_key(&std::ptr::from_ref(op));
        let around = window::Around {
            f,
            held: &self.held,
            apart: self.apart,
            proven: &proven,
            sums: &self.sums,
            windows: &self.windows,
        };
        let Some(new) = window::find(&around, op) else {
            let Some(rows) = window::rows(&around, op) else {
                return match (window::chunks(&around, op), op) {
                    (Some(new), Op::For(_, lo, hi, _)) => {
                        self.by_rows(f, op, depth, (new, *lo, *hi))
                    }
                    _ => self.by_strips(f, op, depth),
                };
            };
            let before = self.windows.clone();
            self.line(depth, "{");
            for line in self.windows.point(rows) {
                self.line(depth + 1, &line);
            }
            self.turns(f, op, depth + 1, 0)?;
            self.windows = before;
            self.line(depth, "}");
            return Ok(());
        };
        let before = self.windows.clone();
        if let Some(line) = self.windows.given(&new) {
            self.windows.take(new);
            self.line(depth, "{");
            self.line(depth + 1, &line);
            self.turns(f, op, depth + 1, 0)?;
            self.windows = before;
            self.line(depth, "}");
            return Ok(());
        }
        for line in self.windows.open(new) {
            self.line(depth, &line);
        }
        self.turns(f, op, depth + 1, 0)?;
        self.line(depth, "} else {");
        self.windows = before.clone();
        self.windows.plain = true;
        self.turns(f, op, depth + 1, 0)?;
        self.windows = before;
        self.line(depth, "}");
        Ok(())
    }

    /// A `For` that gives the loops in it the windows `new`, written twice:
    /// see `window::chunks`.
    fn by_rows(
        &mut self,
        f: &'m Func,
        op: &'m Op,
        depth: usize,
        (new, lo, hi): (Vec<window::Window>, Reg, Reg),
    ) -> R<()> {
        let before = self.windows.clone();
        let count = new.len();
        let open = self.windows.split(new, lo, hi);
        self.line(depth, &open);
        self.turns(f, op, depth + 1, count)?;
        self.line(depth, "} else {");
        self.windows = before.clone();
        self.windows.plain = true;
        self.turns(f, op, depth + 1, 0)?;
        self.windows = before;
        self.line(depth, "}");
        Ok(())
    }

    /// The loop itself, over that many of the vectors split into windows.
    fn turns(&mut self, f: &'m Func, op: &'m Op, depth: usize, split: usize) -> R<()> {
        match op {
            Op::Loop(ops) => self.left(f, ops, depth, "loop ")?,
            Op::For(var, lo, hi, ops) => {
                let label = self.label;
                self.labels.push(label);
                self.label += 1;
                if self.windows.starts_at_first(*var) {
                    self.line(
                        depth,
                        &format!("'l{label}: for _i{label} in 0..r{hi}.saturating_sub(r{lo}) {{"),
                    );
                    self.line(
                        depth + 1,
                        &format!("r{var} = r{lo}.wrapping_add(_i{label});"),
                    );
                    self.ops(f, ops, depth + 1)?;
                    self.labels.pop();
                } else if !writes_reg(ops, *var) {
                    let [each, all] = match split {
                        0 => [format!("_i{label}"), format!("r{lo}..r{hi}")],
                        n => self.windows.zipped(n, label, [*lo, *hi]),
                    };
                    self.line(depth, &format!("'l{label}: for {each} in {all} {{"));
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

    fn proven_value(&mut self, f: &'m Func, op: &'m Op, id: &str) -> R<(Reg, String)> {
        if let (Op::Index(d, _, i), Some([len, element])) = (op, self.windows.row(op)) {
            self.unsafes += 1;
            return Ok((
                *d,
                format!(
                    "{{ debug_assert!((r{i} as usize) < {len}, \"PROOF {id}\"); /* PROOF: {id} */ unsafe {{ ({element}).clone() }} }}"
                ),
            ));
        }
        // A nest of blocks has its registers once for each row, and
        // does not list them as known.
        let last = self
            .sums
            .after(op)
            .filter(|_| self.schedule.use_wrapping_arith())
            .filter(|regs| regs.iter().all(|r| self.known.contains(r)));
        if let (Op::Bin(d, ..), Some([row, more])) = (op, last) {
            return Ok((
                *d,
                format!("/* PROOF: {id} */ r{row}.wrapping_add(r{more})"),
            ));
        }
        let (d, value, unsafes) = proven(f, op, id, &self.held, self.schedule)?;
        self.unsafes += unsafes;
        Ok((d, value))
    }

    /// The register an operation writes and the expression of its value.
    fn value(&mut self, f: &'m Func, op: &'m Op) -> R<(Reg, String)> {
        let taken = Rc::clone(&self.taken);
        // A built-in is given copies: its text is written by hand and
        // is not looked at here.
        let copies =
            |regs: &[Reg]| -> R<Vec<String>> { regs.iter().map(|r| self.copy(f, *r)).collect() };
        let reads =
            |regs: &[Reg]| -> R<Vec<String>> { regs.iter().map(|r| own(f, &taken, *r)).collect() };
        if let Some((d, value)) = self.windows.value(op) {
            return Ok((d, element(f, d, value)?));
        }
        if let Some(id) = self.proofs.get(&(op as *const Op)).cloned() {
            return self.proven_value(f, op, &id);
        }
        if let Some(value) = self.direct(f, op)? {
            return Ok(value);
        }
        Ok(match op {
            Op::Const(d, c) => (*d, constant(c)),
            Op::Move(d, a) => (*d, self.given(f, op, *a)?),
            Op::Bin(d, op, a, b) => (*d, bin(*op, reg_ty(f, *a)?, *a, *b)?),
            Op::Un(d, op, a) => (*d, un(*op, reg_ty(f, *a)?, *a)?),
            Op::Call(d, name, args) => {
                let at = self.fn_at(name)?;
                let args: R<Vec<String>> = args.iter().map(|r| self.given(f, op, *r)).collect();
                let args: String = args?.iter().map(|a| format!(", {a}")).collect();
                (*d, format!("f{at}(rt{args})?"))
            }
            Op::Prim(d, name, args) => {
                let tys: R<Vec<&Ty>> = args.iter().map(|a| reg_ty(f, *a)).collect();
                let mut args = copies(args)?;
                let lent = self.lent.results.contains(d);
                if let (Some(item), Some(v)) = (self.narrow(f, *d), args.get_mut(1)) {
                    *v = narrow::cast(v, item);
                }
                (*d, self.prim(name, &args, &tys?, reg_ty(f, *d)?, lent)?)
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
                (*d, format!("{made}({})", self.kept(f, *d, items)?))
            }
            Op::Variant(d, v, items) => {
                let made = self.made(reg_ty(f, *d)?);
                let items = self.kept(f, *d, items)?;
                (*d, format!("Rc::new({made}::V{v}({items}))"))
            }
            Op::List(d, items) => (*d, format!("Rc::new(vec![{}])", listed(reads(items)?))),
            Op::Get(d, a, i) => {
                let field = format!("r{a}.{i}");
                (*d, self.copied(reg_ty(f, *a)?, reg_ty(f, *d)?, &field)?)
            }
            Op::IsVariant(d, a, v) if self.lent.results.contains(a) => (*d, Self::lent_is(*a, *v)),
            Op::Payload(d, a, v, _) if self.lent.results.contains(a) => {
                (*d, self.lent_field(reg_ty(f, *a)?, *a, *v)?)
            }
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
                    let place = format!("{a}[at(i128::from(r{i}), {a}.len())?]");
                    (*d, element(f, *d, place)?)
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
        let fields = variants.get(v as usize).map_or(&[][..], |(_, ts)| ts);
        let Some(field) = fields.get(k as usize) else {
            return Err("a field a variant does not have".to_string());
        };
        let x = self.copied(t, field, "x")?;
        let made = self.made(t);
        let binds = (0..fields.len()).map(|i| if i == k as usize { "x" } else { "_" }.to_string());
        Ok(format!(
            "match &*r{a} {{ {made}::V{v}({}) => {x}, _ => return Err(Box::new(Fault::Internal(\"a field of another variant\"))) }}",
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
            "{{ {lets}{made}(Held(Some(Rc::new(move |rt: &mut Rt{takes}| f{at}(rt{args}))))) }}"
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
        let body = self.prim(name, &args, &tys, ret, false)?;
        Ok(format!(
            "{made}(Held(Some(Rc::new(move |rt: &mut Rt{takes}| Ok({body})))))"
        ))
    }
}

fn reg_ty(f: &Func, r: Reg) -> R<&Ty> {
    let t = f.regs.get(r as usize);
    t.ok_or_else(|| format!("the register {r} has no type"))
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
fn proven(
    f: &Func,
    op: &Op,
    id: &str,
    held: &[Reg],
    schedule: RustSchedule,
) -> R<(Reg, String, usize)> {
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
            let value = if schedule.use_wrapping_arith() {
                format!("/* PROOF: {id} */ r{a}.wrapping_{word}(r{b})")
            } else {
                let checked = scalar(
                    *op,
                    bare(reg_ty(f, *a)?),
                    &format!("r{a}"),
                    &format!("r{b}"),
                )?;
                format!("/* PROOF: {id} (checked retained) */ {checked}")
            };
            (*d, value, 0)
        }
        Op::Un(d, UnOp::Neg, a) => {
            whole(*a)?;
            let value = if schedule.use_wrapping_arith() {
                format!("/* PROOF: {id} */ r{a}.wrapping_neg()")
            } else {
                let checked = negated(bare(reg_ty(f, *a)?), &format!("r{a}"))?;
                format!("/* PROOF: {id} (checked retained) */ {checked}")
            };
            (*d, value, 0)
        }
        Op::Index(d, a, i) => {
            let letter = if held.contains(a) { 'h' } else { 'r' };
            let (all, end) = match bare(reg_ty(f, *a)?) {
                Ty::Str => (".as_bytes()", " as u64"),
                _ => ("", ""),
            };
            let value = format!(
                "{{ debug_assert!((r{i} as usize) < {letter}{a}.len(), \"PROOF {id}\"); /* PROOF: {id} */ unsafe {{ core::hint::assert_unchecked((r{i} as usize) < {letter}{a}.len()); {letter}{a}{all}.get_unchecked(r{i} as usize) }}.clone(){end} }}"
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

    /// A register the loop writes and the function reads once after it is
    /// not declared again for the loop, which would lose the write.
    #[test]
    fn a_register_read_after_the_loop_stays_outside_its_closure() {
        let text = text(
            "def main : Int :=\n  let a := zeros 4\n  let mut b := zeros 4\n  let mut ok := 1\n  \
             for i in 0..4 do\n    b[i] := a[i] + 1.0\n    ok := 0\n  ok\n",
        );
        assert!(text.contains("| -> Result<(), Box<Fault>> {"), "{text}");
        let ret = text.split_once("break 'body r").unwrap().1;
        let ok = ret.split(|c: char| !c.is_ascii_digit()).next().unwrap();
        assert_eq!(
            text.matches(&format!("let mut r{ok}:")).count(),
            1,
            "{text}"
        );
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

    /// Two vectors, one written: the loop is a closure that takes them
    /// apart, and declares the registers only it names.
    #[test]
    fn a_loop_with_two_vectors_takes_them_as_parameters() {
        let text = text(
            "def main : f64 :=\n  let a := zeros 4\n  let mut b := zeros 4\n  let mut s := 0.0\n  \
             for i in 0..4 do\n    b[i] := a[i] + 1.0\n    s := s + b[i]\n  s\n",
        );
        assert_eq!(text.matches("-> Result<(), Box<Fault>> {\n").count(), 1);
        assert!(text.contains(": &[f64], h"), "{text}");
        assert!(text.contains(": &mut [f64]| ->"), "{text}");
    }

    /// Two loops in a third, and each vector written by the one and read
    /// by the other: each inner loop takes the vectors as it uses them,
    /// and the outer one is no closure.
    #[test]
    fn loops_that_swap_vectors_are_closures_of_their_own() {
        let text = text(
            "def main : f64 :=\n  let mut a := zeros 4\n  let mut b := zeros 4\n  for k in 0..2 do\n    \
             for i in 0..4 do\n      b[i] := a[i] + 1.0\n    for i in 0..4 do\n      a[i] := b[i]\n  a[0]\n",
        );
        let closures: Vec<&str> = (text.lines().map(str::trim))
            .filter(|l| l.ends_with("-> Result<(), Box<Fault>> {"))
            .collect();
        assert_eq!(closures.len(), 2, "{text}");
        assert_ne!(closures[0], closures[1], "{text}");
        for c in closures {
            assert_eq!(c.matches(": &mut [f64]").count(), 1, "{text}");
        }
        assert_eq!(text.matches("Rc::make_mut(&mut r").count(), 2, "{text}");
    }

    /// A loop in a loop, and the vector written in both: the outer one is
    /// the closure, and the inner one needs none.
    #[test]
    fn the_outermost_steady_loop_is_the_closure() {
        let text = text(
            "def main : f64 :=\n  let a := zeros 4\n  let mut b := zeros 4\n  for k in 0..2 do\n    \
             for i in 0..4 do\n      b[i] := b[i] + a[i]\n  b[0]\n",
        );
        assert_eq!(text.matches("-> Result<(), Box<Fault>> {\n").count(), 1);
        let (before, _) = text.split_once("| -> Result<(), Box<Fault>> {").unwrap();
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

    /// A value read at two places is copied at the first and handed over at
    /// the last, a parameter too. What a contract reads later is copied.
    #[test]
    fn a_value_is_copied_until_its_last_read() {
        let copied = |src: &str| -> Vec<bool> {
            let calls = calls(&format!("{LEN}{src}"));
            calls.iter().map(|c| c.contains(".clone()")).collect()
        };
        let two = "def main : Int :=\n  let a := Cons 1 Nil\n  len a 0 + len a 0\n";
        assert_eq!(copied(two), [false, true, false]);
        let param = "def again (l : L) : Int := len l 0\ndef main : Int := again Nil\n";
        assert_eq!(copied(param), [false, false]);
        let later = param.replace(" := len l 0", "\n  ensures len l 0 == result := len l 0");
        // `len` itself, then the body of `again`, then its contract
        assert_eq!(copied(&later), [false, true, true]);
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
        let mut out = std::collections::HashSet::default();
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
