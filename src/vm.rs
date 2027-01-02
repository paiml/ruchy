//! The interpreter: runs the bytecode of a module.
//!
//! A program never panics here. What cannot be computed is a fault: the
//! run stops and gives the fault in place of a result.
//!
//! - `Int` and `Nat` arithmetic faults when the result does not fit, a
//!   division or remainder by zero faults, and so does an index outside
//!   its vector.
//! - `wrapping_add`, `wrapping_sub` and `wrapping_mul` give the result of
//!   two `Nat`s modulo 2^64, and never fault.
//! - `f64` arithmetic follows IEEE 754 with round to nearest even, one
//!   operation at a time (nothing is fused). A NaN result is replaced by
//!   the one quiet NaN with bits `0x7ff8000000000000`.
//! - A `requires` is checked on entry and an `ensures` before the return.
//! - A call when `MAX_CALL_DEPTH` calls are in progress faults, and so
//!   does one that would take the registers held by the calls in
//!   progress past `MAX_STACK_REGISTERS`.
//! - A vector updated through the only reference to it is updated in
//!   place.

use crate::agg::AggRc;
use crate::ast::{BinOp, UnOp};
use crate::code::{compile, Args, Code, Ins, Prim, Program};
use crate::ir::{Module, Reg};
use crate::stack;
use crate::types::Ty;
use crate::value::{equal, show, FnVal, Items, Target, Value};
use std::cmp::Ordering;
use std::io::Write;
use std::rc::Rc;
use std::sync::{Mutex, PoisonError};

/// The number of calls that can be in progress at once.
pub const MAX_CALL_DEPTH: usize = 100_000;

/// The most registers the calls in progress may hold together. A call
/// that would pass it faults, so deep calls of a function with many
/// registers fault at the same call on every machine, and the stack of
/// registers itself stays under a fixed size. (What the registers refer
/// to, a large vector for one, is not counted.)
pub const MAX_STACK_REGISTERS: usize = 1 << 24;

/// Why a run stopped without a result.
#[derive(Clone, Debug, PartialEq)]
pub enum Fault {
    /// An `Int` or `Nat` result does not fit its type.
    Overflow,
    DivideByZero,
    Index {
        index: i128,
        len: usize,
    },
    /// `MAX_CALL_DEPTH` calls were in progress at a call.
    Depth,
    /// A call would have taken the registers held by the calls in
    /// progress past `MAX_STACK_REGISTERS`.
    Registers,
    /// A `requires` of the named function did not hold.
    Requires(String),
    /// An `ensures` of the named function did not hold.
    Ensures(String),
    /// A vector too large to allocate was asked for.
    Memory,
    /// The program asked to exit with this status code.
    Exit(u8),
    /// The module has no `main` to run, or it takes parameters.
    Entry(String),
    /// The module is not one the checker and the lowering give.
    Internal(String),
}

impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Fault::Overflow => write!(f, "the result of integer arithmetic does not fit"),
            Fault::DivideByZero => write!(f, "division by zero"),
            Fault::Index { index, len } => {
                write!(f, "index {index} is outside a vector of length {len}")
            }
            Fault::Depth => write!(f, "more than {MAX_CALL_DEPTH} calls in progress"),
            Fault::Registers => write!(
                f,
                "the calls in progress hold more than {MAX_STACK_REGISTERS} registers"
            ),
            Fault::Requires(name) => write!(f, "a `requires` of `{name}` does not hold"),
            Fault::Ensures(name) => write!(f, "an `ensures` of `{name}` does not hold"),
            Fault::Memory => write!(f, "a vector is too large to allocate"),
            Fault::Exit(code) => write!(f, "exited with status {code}"),
            Fault::Entry(msg) => write!(f, "{msg}"),
            Fault::Internal(msg) => write!(f, "internal: {msg}"),
        }
    }
}

impl std::error::Error for Fault {}

fn bad(what: &str) -> Fault {
    Fault::Internal(what.to_string())
}

/// Runs `main` and gives the canonical text of its value. What the
/// program prints goes to the standard output.
pub fn run(module: &Module) -> Result<String, Fault> {
    run_to(module, &mut std::io::stdout())
}

/// Runs `main` and gives the canonical text of its value. What the
/// program prints goes to `out`.
pub fn run_to(module: &Module, out: &mut (dyn Write + Send)) -> Result<String, Fault> {
    run_with(module, out, Engine::Jit)
}

/// What runs the bytecode.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Engine {
    /// The interpreter alone.
    Interpreter,
    /// Machine code where the host has it (x86-64 and arm64 Linux) and the
    /// interpreter for the rest. Elsewhere, the interpreter.
    Jit,
}

/// `run_to` on the engine given. A program gives the same result, the
/// same output and the same fault on each.
pub fn run_with(
    module: &Module,
    out: &mut (dyn Write + Send),
    engine: Engine,
) -> Result<String, Fault> {
    run_with_args(module, &[], out, engine)
}

/// `run_with` with script command-line arguments returned by `args ()`.
pub fn run_with_args(
    module: &Module,
    cli_args: &[String],
    out: &mut (dyn Write + Send),
    engine: Engine,
) -> Result<String, Fault> {
    run_main_with_args(module, cli_args, out, engine).map(|(text, _)| text)
}

/// Runs `main` with script command-line arguments and returns
/// `(canonical_text, is_result_err)`. `is_result_err` is `true` iff `main`
/// has a public `Result T E` return type (not wrapped in `secret`) and
/// returned the `Err` variant (tag 1).
pub(crate) fn run_main_with_args(
    module: &Module,
    cli_args: &[String],
    out: &mut (dyn Write + Send),
    engine: Engine,
) -> Result<(String, bool), Fault> {
    let out = Mutex::new(out);
    // A writer that panicked holding the lock left nothing half done
    // that a later write could harm.
    let write = |bytes: &[u8]| {
        out.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .write_all(bytes)
    };
    let mut ran = stack::deep(|| run_here_tagged(module, cli_args, &write, engine, &["main"]))?;
    ran.pop().unwrap_or_else(|| Err(bad("nothing ran")))
}

/// Runs each of the functions named, one after another and each from a
/// fresh start, and gives for each the canonical text of its value or
/// its fault, in the order of the names. What they print goes to `out`.
/// The outer fault is of the module itself, before anything ran.
pub fn run_each(
    module: &Module,
    out: &mut (dyn Write + Send),
    engine: Engine,
    names: &[&str],
) -> Result<Vec<Result<String, Fault>>, Fault> {
    let out = Mutex::new(out);
    let write = |bytes: &[u8]| {
        out.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .write_all(bytes)
    };
    let ran = stack::deep(|| run_here_tagged(module, &[], &write, engine, names))?;
    Ok(ran.into_iter().map(|r| r.map(|(text, _)| text)).collect())
}

fn is_public_result_err(value: &Value, ret: &Ty) -> bool {
    matches!(ret, Ty::Named(name, args) if name == "Result" && args.len() == 2)
        && matches!(value, Value::Variant(1, _))
}

type TaggedRun = Result<(String, bool), Fault>;

fn run_here_tagged(
    module: &Module,
    cli_args: &[String],
    out: crate::io::Out,
    engine: Engine,
    names: &[&str],
) -> Result<Vec<TaggedRun>, Fault> {
    let ready = Ready::new(module, engine)?;
    let run = |name: &&str| {
        let value = ready.call_with_args(name, Vec::new(), cli_args, out)?;
        let ret = module.fns.iter().find(|f| f.name == **name).map(|f| &f.ret);
        let ret = ret.ok_or_else(|| bad("a function that ran is not there"))?;
        let is_err = is_public_result_err(&value, ret);
        Ok((show(&value, ret, &module.types), is_err))
    };
    Ok(names.iter().map(run).collect())
}

/// A module made ready to run: verified and compiled once. It stays on
/// the thread that made it.
pub(crate) struct Ready<'m> {
    module: &'m Module,
    prog: Program,
    #[cfg(all(
        any(target_arch = "x86_64", target_arch = "aarch64"),
        target_os = "linux"
    ))]
    jit: Option<crate::jit::Jit>,
}

impl<'m> Ready<'m> {
    /// The passes here are recursive: the caller gives them room
    /// (`stack::deep`).
    pub(crate) fn new(module: &'m Module, engine: Engine) -> Result<Ready<'m>, Fault> {
        module.verify().map_err(Fault::Internal)?;
        let prog = compile(module).map_err(Fault::Internal)?;
        #[cfg(all(
            any(target_arch = "x86_64", target_arch = "aarch64"),
            target_os = "linux"
        ))]
        let jit = match engine {
            Engine::Jit => crate::jit::Jit::compile(&prog, module),
            Engine::Interpreter => None,
        };
        #[cfg(not(all(
            any(target_arch = "x86_64", target_arch = "aarch64"),
            target_os = "linux"
        )))]
        let _ = engine;
        Ok(Ready {
            module,
            prog,
            #[cfg(all(
                any(target_arch = "x86_64", target_arch = "aarch64"),
                target_os = "linux"
            ))]
            jit,
        })
    }

    /// Runs the function `name` on `args` from a fresh start. The
    /// caller answers for each argument being a value of the type of
    /// its parameter; only their number is checked here.
    pub(crate) fn call(
        &self,
        name: &str,
        args: Vec<Value>,
        out: crate::io::Out,
    ) -> Result<Value, Fault> {
        self.call_with_args(name, args, &[], out)
    }

    pub(crate) fn call_with_args(
        &self,
        name: &str,
        args: Vec<Value>,
        cli_args: &[String],
        out: crate::io::Out,
    ) -> Result<Value, Fault> {
        let Some(index) = self.module.fns.iter().position(|f| f.name == name) else {
            return Err(Fault::Entry(format!("the program has no `{name}`")));
        };
        if self.module.fns[index].params.len() != args.len() {
            return Err(Fault::Entry(format!("`{name}` takes parameters")));
        }
        #[cfg(all(
            any(target_arch = "x86_64", target_arch = "aarch64"),
            target_os = "linux"
        ))]
        let jit = self.jit.as_ref();
        let mut vm = Vm {
            #[cfg(all(
                any(target_arch = "x86_64", target_arch = "aarch64"),
                target_os = "linux"
            ))]
            jit,
            prog: &self.prog,
            cli_args,
            out,
            #[cfg(all(
                any(target_arch = "x86_64", target_arch = "aarch64"),
                target_os = "linux"
            ))]
            recs: vec![crate::jit::Rec::default(); jit.map_or(0, |_| MACHINE_CALLS + 1)],
            stack: Vec::new(),
            top: 0,
            waits: Vec::new(),
            depth: 0,
            token: None,
        };
        vm.exec(index as u32, args)
    }
}

/// A call in progress.
#[derive(Clone, Copy)]
struct Frame {
    func: u32,
    pc: u32,
    /// Where its registers start on the stack.
    base: usize,
    /// The register of this frame that takes the result of the call it
    /// is waiting for.
    dst: Reg,
}

/// What a value returned by a call is given to.
enum Wait {
    /// A call that made a call.
    Code(Frame),
    /// `map`: the function, the vector, and the results so far.
    Map(Value, Value, Vec<Value>),
    /// `fold`: the function, the vector, and the next position.
    Fold(Value, Value, usize),
}

/// What the interpreter does next, between instructions.
enum Next {
    Call(Target, Vec<Value>),
    /// A call that has its frame.
    Run(Frame),
    /// Give this value to what waits for it.
    Value(Value),
}

/// Where `settle` leaves the run.
enum Go {
    Run(Frame),
    Done(Value),
}

struct Vm<'p> {
    /// The machine code of the program, when it runs on it.
    #[cfg(all(
        any(target_arch = "x86_64", target_arch = "aarch64"),
        target_os = "linux"
    ))]
    jit: Option<&'p crate::jit::Jit>,
    prog: &'p Program,
    /// Command-line arguments given to the script for `args ()`.
    cli_args: &'p [String],
    /// Where `print` writes.
    out: crate::io::Out<'p>,
    /// Where machine code records the calls it had in progress.
    #[cfg(all(
        any(target_arch = "x86_64", target_arch = "aarch64"),
        target_os = "linux"
    ))]
    recs: Vec<crate::jit::Rec>,
    /// The registers of every call in progress, up to `top`. Every
    /// register from `top` on is `UNSET`.
    stack: Vec<Value>,
    top: usize,
    /// What waits for a call to return, innermost last.
    waits: Vec<Wait>,
    depth: usize,
    /// The last token `declassify authorization` took, if any: what
    /// the calls of tools send from then on, in place of the one in
    /// the environment.
    token: Option<Rc<str>>,
}

/// What an unwritten register holds.
pub(crate) const UNSET: Value = Value::Bool(false);

/// The calls machine code may have in progress at once before it hands
/// them to the interpreter. Each takes 16 bytes of the stack of the
/// machine.
#[cfg(all(
    any(target_arch = "x86_64", target_arch = "aarch64"),
    target_os = "linux"
))]
const MACHINE_CALLS: usize = 16_384;

/// The registers kept ready past the top of the stack for the frames of
/// calls in machine code, when the stack is lower than this.
#[cfg(all(
    any(target_arch = "x86_64", target_arch = "aarch64"),
    target_os = "linux"
))]
const MACHINE_ROOM: usize = 4096;

fn canon(x: f64) -> f64 {
    if x.is_nan() {
        f64::NAN
    } else {
        x
    }
}

fn canon32(x: f32) -> f32 {
    if x.is_nan() {
        f32::NAN
    } else {
        x
    }
}

/// Float arithmetic, with one NaN for every NaN.
macro_rules! float {
    ($op:expr, $x:expr, $y:expr, $canon:ident) => {{
        let result = match $op {
            BinOp::Add => $x + $y,
            BinOp::Sub => $x - $y,
            BinOp::Mul => $x * $y,
            BinOp::Div => $x / $y,
            BinOp::Rem => $x % $y,
            _ => return Err(bad("not an arithmetic operation")),
        };
        Ok($canon(result))
    }};
}

macro_rules! whole {
    ($op:expr, $x:expr, $y:expr) => {{
        let (x, y) = ($x, $y);
        let result = match $op {
            BinOp::Add => x.checked_add(y),
            BinOp::Sub => x.checked_sub(y),
            BinOp::Mul => x.checked_mul(y),
            BinOp::Div | BinOp::Rem if y == 0 => return Err(Fault::DivideByZero),
            BinOp::Div => x.checked_div(y),
            BinOp::Rem => x.checked_rem(y),
            _ => return Err(bad("not an arithmetic operation")),
        };
        // `ok_or` would make the fault and drop it in every operation.
        match result {
            Some(n) => Ok(n),
            None => Err(Fault::Overflow),
        }
    }};
}

/// Arithmetic on two numbers of one type. `Int` division rounds towards
/// zero and the remainder has the sign of the dividend; the lowest `Int`
/// divided by `-1`, or its remainder, faults.
fn scalar(op: BinOp, a: &Value, b: &Value) -> Result<Value, Fault> {
    match (a, b) {
        (Value::Int(x), Value::Int(y)) => whole!(op, *x, *y).map(Value::Int),
        (Value::Nat(x), Value::Nat(y)) => whole!(op, *x, *y).map(Value::Nat),
        (Value::F64(x), Value::F64(y)) => float!(op, *x, *y, canon).map(Value::F64),
        (Value::F32(x), Value::F32(y)) => float!(op, *x, *y, canon32).map(Value::F32),
        _ => Err(bad(
            "arithmetic on values that are not two numbers of one type",
        )),
    }
}

/// Arithmetic on two numbers, or element by element on two vectors of
/// numbers of one length.
fn arith(op: BinOp, a: &Value, b: &Value) -> Result<Value, Fault> {
    let (Value::Agg(x), Value::Agg(y)) = (a, b) else {
        return scalar(op, a, b);
    };
    if x.len() != y.len() {
        return Err(bad("arithmetic on vectors of two lengths"));
    }
    let pairs = x.iter().zip(y.as_slice());
    let items: Result<Vec<Value>, Fault> = pairs.map(|(p, q)| scalar(op, p, q)).collect();
    Ok(Value::agg(items?))
}

#[inline]
fn ordered(op: BinOp, a: &Value, b: &Value) -> Result<bool, Fault> {
    let order = match (a, b) {
        (Value::Int(x), Value::Int(y)) => Some(x.cmp(y)),
        (Value::Nat(x), Value::Nat(y)) => Some(x.cmp(y)),
        // `None` when either is a NaN: every comparison is then false.
        (Value::F64(x), Value::F64(y)) => x.partial_cmp(y),
        (Value::F32(x), Value::F32(y)) => x.partial_cmp(y),
        _ => {
            return Err(bad(
                "an order on values that are not two numbers of one type",
            ))
        }
    };
    Ok(match op {
        BinOp::Lt => order == Some(Ordering::Less),
        BinOp::Le => matches!(order, Some(Ordering::Less | Ordering::Equal)),
        BinOp::Gt => order == Some(Ordering::Greater),
        _ => matches!(order, Some(Ordering::Greater | Ordering::Equal)),
    })
}

/// The answer of a comparison.
fn compared(op: BinOp, a: &Value, b: &Value) -> Result<bool, Fault> {
    let same = || equal(a, b).ok_or_else(|| bad("`==` on values without it"));
    match op {
        BinOp::Eq => same(),
        BinOp::Ne => Ok(!same()?),
        BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => ordered(op, a, b),
        _ => Err(bad("`and` and `or` are not operations")),
    }
}

/// Runs an operation on two registers. A number goes from the operation
/// right to its register. Where a `Value` is put together first, rustc may
/// copy it over the stack in parts of other sizes than it was written in,
/// and a processor waits for each: on arm64 that made loops take 1.5 times
/// as long.
fn bin(frame: &mut [Value], d: Reg, op: BinOp, a: Reg, b: Reg) -> Result<(), Fault> {
    use BinOp::{Add, Div, Mul, Rem, Sub};
    let (a, b) = (&frame[a as usize], &frame[b as usize]);
    let value = if matches!(op, Add | Sub | Mul | Div | Rem) {
        match (a, b) {
            (&Value::Int(x), &Value::Int(y)) => {
                let z = whole!(op, x, y)?;
                frame[d as usize].put(Value::Int(z));
                return Ok(());
            }
            (&Value::Nat(x), &Value::Nat(y)) => {
                let z = whole!(op, x, y)?;
                frame[d as usize].put(Value::Nat(z));
                return Ok(());
            }
            (&Value::F64(x), &Value::F64(y)) => {
                let z = float!(op, x, y, canon)?;
                frame[d as usize].put(Value::F64(z));
                return Ok(());
            }
            (&Value::F32(x), &Value::F32(y)) => {
                let z = float!(op, x, y, canon32)?;
                frame[d as usize].put(Value::F32(z));
                return Ok(());
            }
            _ => arith(op, a, b)?,
        }
    } else {
        Value::Bool(compared(op, a, b)?)
    };
    frame[d as usize].put(value);
    Ok(())
}

fn negated(a: &Value) -> Result<Value, Fault> {
    match a {
        Value::Int(x) => x.checked_neg().map(Value::Int).ok_or(Fault::Overflow),
        Value::F64(x) => Ok(Value::F64(canon(-x))),
        Value::F32(x) => Ok(Value::F32(canon32(-x))),
        _ => Err(bad("`-` on a value that is not an Int or a float")),
    }
}

fn un(op: UnOp, a: &Value) -> Result<Value, Fault> {
    match (op, a) {
        (UnOp::Not, Value::Bool(b)) => Ok(Value::Bool(!b)),
        (UnOp::Not, _) => Err(bad("`!` on a value that is not a Bool")),
        (UnOp::Neg, Value::Agg(items)) => {
            let items: Result<Vec<Value>, Fault> = items.iter().map(negated).collect();
            Ok(Value::agg(items?))
        }
        (UnOp::Neg, _) => negated(a),
    }
}

fn items(v: &Value) -> Result<&[Value], Fault> {
    match v {
        Value::Agg(items) => Ok(items.as_slice()),
        _ => Err(bad("a value that is not a tuple, a record or a vector")),
    }
}

/// The position an index value names in a vector of `len` elements.
fn position(index: &Value, len: usize) -> Result<usize, Fault> {
    let index = match index {
        Value::Nat(n) => i128::from(*n),
        Value::Int(n) => i128::from(*n),
        _ => return Err(bad("an index that is not a Nat or an Int")),
    };
    match usize::try_from(index) {
        Ok(at) if at < len => Ok(at),
        _ => Err(Fault::Index { index, len }),
    }
}

/// The values of the registers of `frame` in an argument list.
fn values(code: &Code, frame: &[Value], args: Args) -> Vec<Value> {
    let regs = &code.args[args.0 as usize..(args.0 + args.1) as usize];
    regs.iter().map(|r| frame[*r as usize].clone()).collect()
}

/// The value of `arg`, one of the arguments `regs` of a call whose result
/// goes to `d`. A register the result will be written over gives its
/// value away, so that in `v := f v` nothing but `f` holds the vector and
/// `f` can change it where it is.
pub(crate) fn argument(frame: &mut [Value], regs: &[Reg], arg: Reg, d: Reg) -> Value {
    let value = &mut frame[arg as usize];
    if arg == d && regs.iter().filter(|r| **r == d).count() == 1 {
        std::mem::replace(value, UNSET)
    } else {
        value.clone()
    }
}

/// `values`, for a value to hold.
fn held(code: &Code, frame: &[Value], args: Args) -> AggRc {
    let regs = &code.args[args.0 as usize..(args.0 + args.1) as usize];
    AggRc::of(regs, |r| frame[*r as usize].clone())
}

/// Puts a tuple, a record or a vector of some registers into a register. A
/// loop that carries more than one value makes one each time round: where the
/// last one is held by nothing else, its block is written over.
#[inline]
pub(crate) fn agg(code: &Code, frame: &mut [Value], d: Reg, parts: Args) {
    let regs = &code.args[parts.0 as usize..(parts.0 + parts.1) as usize];
    if let Value::Agg(last) = &frame[d as usize] {
        if last.strong_count() == 1 && last.len() == regs.len() && !regs.contains(&d) {
            let mut kept = std::mem::replace(&mut frame[d as usize], UNSET);
            if let Value::Agg(last) = &mut kept {
                let parts = last.make_mut_slice();
                for (k, r) in regs.iter().enumerate() {
                    parts[k].put(frame[*r as usize].clone());
                }
            }
            frame[d as usize].put(kept);
            return;
        }
    }
    frame[d as usize].put(Value::Agg(held(code, frame, parts)));
}

/// Runs an instruction that reads and writes only the registers of its
/// frame, which `frame` starts with. On a fault no register has
/// changed, so the instruction can be run again for the same fault.
pub(crate) fn step(code: &Code, frame: &mut [Value], ins: Ins) -> Result<(), Fault> {
    if !build(code, frame, ins)? {
        access(frame, ins)?;
    }
    Ok(())
}

/// Puts a copy of a value into a register, a number without a `Value`
/// between (see `bin`).
macro_rules! copy {
    ($frame:expr, $d:expr, $from:expr) => {
        match $from {
            &Value::Int(x) => $frame[$d as usize].put(Value::Int(x)),
            &Value::Nat(x) => $frame[$d as usize].put(Value::Nat(x)),
            &Value::F64(x) => $frame[$d as usize].put(Value::F64(x)),
            &Value::F32(x) => $frame[$d as usize].put(Value::F32(x)),
            other => {
                let value = other.clone();
                $frame[$d as usize].put(value);
            }
        }
    };
}

/// The instructions that make a value from their operands. `false`
/// for any other instruction.
fn build(code: &Code, frame: &mut [Value], ins: Ins) -> Result<bool, Fault> {
    let reg = |r: Reg| &frame[r as usize];
    match ins {
        Ins::Const(d, k) => copy!(frame, d, &code.consts[k as usize]),
        Ins::Move(d, a) => copy!(frame, d, reg(a)),
        Ins::Bin(d, op, a, b) => bin(frame, d, op, a, b)?,
        Ins::Un(d, op, a) => {
            let value = un(op, reg(a))?;
            frame[d as usize].put(value);
        }
        Ins::Closure(d, func, caps) => {
            let caps = Items(values(code, frame, caps));
            let target = Target::Fn(func);
            frame[d as usize].put(Value::Fn(Rc::new(FnVal { target, caps })));
        }
        Ins::PrimRef(d, prim) => {
            let (target, caps) = (Target::Prim(prim), Items::default());
            frame[d as usize].put(Value::Fn(Rc::new(FnVal { target, caps })));
        }
        Ins::Agg(d, parts) => agg(code, frame, d, parts),
        Ins::Variant(d, index, fields) => {
            let fields = held(code, frame, fields);
            frame[d as usize].put(Value::Variant(index, fields));
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// The instructions that read or replace a part of a value.
fn access(frame: &mut [Value], ins: Ins) -> Result<(), Fault> {
    let missing = || bad("a part the value does not have");
    let reg = |r: Reg| &frame[r as usize];
    match ins {
        Ins::Get(d, a, i) => {
            let part = items(reg(a))?.get(i as usize);
            copy!(frame, d, part.ok_or_else(missing)?);
        }
        Ins::IsVariant(d, a, v) => {
            let Value::Variant(index, _) = reg(a) else {
                return Err(bad("a value that is not a variant"));
            };
            let same = *index == v;
            frame[d as usize].put(Value::Bool(same));
        }
        Ins::Payload(d, a, v, i) => {
            let fields = match reg(a) {
                Value::Variant(index, fields) if *index == v => fields.as_slice(),
                _ => return Err(bad("a value that is not the variant read")),
            };
            copy!(frame, d, fields.get(i as usize).ok_or_else(missing)?);
        }
        Ins::Len(d, a) => {
            let len = match reg(a) {
                Value::Str(text) => text.len(),
                other => items(other)?.len(),
            };
            frame[d as usize].put(Value::Nat(len as u64));
        }
        Ins::Index(d, a, i) => match reg(a) {
            Value::Str(text) => {
                let bytes = text.as_bytes();
                let byte = bytes[position(reg(i), bytes.len())?];
                frame[d as usize].put(Value::Nat(u64::from(byte)));
            }
            other => {
                let all = items(other)?;
                copy!(frame, d, &all[position(reg(i), all.len())?]);
            }
        },
        Ins::SetIndex(d, a, i, v) => {
            let at = position(reg(i), items(reg(a))?.len())?;
            let whole = replaced(frame, d, a, at, v)?;
            frame[d as usize].put(whole);
        }
        Ins::SetField(d, a, i, v) => {
            let whole = replaced(frame, d, a, i as usize, v)?;
            frame[d as usize].put(whole);
        }
        _ => return Err(bad("an instruction the interpreter does not have")),
    }
    Ok(())
}

/// The value of register `a` with the part at `at` replaced by the
/// value of `v`. When the result goes back to `a` and nothing else
/// refers to the value, it is changed in place. Every check comes
/// before the value is taken out of its register.
#[inline]
fn replaced(frame: &mut [Value], d: Reg, a: Reg, at: usize, v: Reg) -> Result<Value, Fault> {
    let new = frame[v as usize].clone();
    let Value::Agg(held) = &frame[a as usize] else {
        return Err(bad("a value that is not a tuple, a record or a vector"));
    };
    if at >= held.len() {
        return Err(bad("a part the value does not have"));
    }
    let mut whole = if d == a {
        std::mem::replace(&mut frame[a as usize], UNSET)
    } else {
        frame[a as usize].clone()
    };
    if let Value::Agg(shared) = &mut whole {
        shared.make_mut_slice()[at] = new;
    }
    Ok(whole)
}

impl Vm<'_> {
    fn reg(&self, base: usize, r: Reg) -> &Value {
        &self.stack[base + r as usize]
    }

    #[inline]
    fn set(&mut self, base: usize, r: Reg, v: Value) {
        self.stack[base + r as usize].put(v);
    }

    /// Room on the stack for a call of a function with `nregs`
    /// registers. Gives where its registers start.
    fn claim(&mut self, nregs: u32) -> Result<usize, Fault> {
        let base = self.top;
        if self.depth >= MAX_CALL_DEPTH {
            return Err(Fault::Depth);
        }
        // `base` is at most the limit, so the subtraction is exact.
        if nregs as usize > MAX_STACK_REGISTERS - base {
            return Err(Fault::Registers);
        }
        self.depth += 1;
        self.top = base + nregs as usize;
        if self.stack.len() < self.top {
            self.stack.resize(self.top, UNSET);
        }
        Ok(base)
    }

    /// Starts a call: the registers of the function, with the arguments
    /// in its parameters.
    fn enter(
        &mut self,
        func: u32,
        count: usize,
        args: impl IntoIterator<Item = Value>,
    ) -> Result<Frame, Fault> {
        let code = &self.prog.fns[func as usize];
        if count != code.params.len() {
            return Err(bad("a call with the wrong number of arguments"));
        }
        let base = self.claim(code.nregs)?;
        for (param, arg) in code.params.iter().zip(args) {
            self.stack[base + *param as usize].put(arg);
        }
        Ok(Frame {
            func,
            pc: 0,
            base,
            dst: 0,
        })
    }

    /// `enter` for a call in bytecode: the arguments go from the
    /// registers of the caller's frame `cur` to the parameters, with no
    /// list between.
    fn call(&mut self, caller: &Code, cur: Frame, func: u32, args: Args) -> Result<Frame, Fault> {
        let code = &self.prog.fns[func as usize];
        let regs = &caller.args[args.0 as usize..(args.0 + args.1) as usize];
        if regs.len() != code.params.len() {
            return Err(bad("a call with the wrong number of arguments"));
        }
        let base = self.claim(code.nregs)?;
        for (param, arg) in code.params.iter().zip(regs) {
            let value = argument(&mut self.stack[cur.base..], regs, *arg, cur.dst);
            self.stack[base + *param as usize].put(value);
        }
        Ok(Frame {
            func,
            pc: 0,
            base,
            dst: 0,
        })
    }

    /// What a function value calls, with what it captured before `args`.
    fn callee(f: &Value, args: Vec<Value>) -> Result<(Target, Vec<Value>), Fault> {
        let Value::Fn(f) = f else {
            return Err(bad("a call of a value that is not a function"));
        };
        let mut all = f.caps.0.clone();
        all.extend(args);
        Ok((f.target, all))
    }

    /// The call `map` or `fold` makes of `f` for an element. The
    /// arguments of a function of the program go right to its frame,
    /// with no list between.
    fn applied<const N: usize>(&mut self, f: &Value, args: [Value; N]) -> Result<Next, Fault> {
        if let Value::Fn(held) = f {
            if let Target::Fn(func) = held.target {
                let count = held.caps.len() + N;
                let all = held.caps.iter().cloned().chain(args);
                return Ok(Next::Run(self.enter(func, count, all)?));
            }
        }
        let (target, args) = Self::callee(f, args.into())?;
        Ok(Next::Call(target, args))
    }

    /// Starts calls and hands values to what waits for them, until there
    /// is bytecode to run or nothing waits. A built-in that calls a
    /// function waits here like any caller: no call is a call of the
    /// interpreter itself.
    fn settle(&mut self, mut next: Next) -> Result<Go, Fault> {
        loop {
            next = match next {
                Next::Call(Target::Fn(func), args) => {
                    return Ok(Go::Run(self.enter(func, args.len(), args)?));
                }
                Next::Run(frame) => return Ok(Go::Run(frame)),
                Next::Call(Target::Prim(prim), args) => self.prim(prim, args)?,
                Next::Value(value) => match self.waits.pop() {
                    None => return Ok(Go::Done(value)),
                    Some(Wait::Code(frame)) => {
                        self.set(frame.base, frame.dst, value);
                        return Ok(Go::Run(frame));
                    }
                    Some(Wait::Map(f, xs, mut out)) => {
                        out.push(value);
                        self.map(f, xs, out)?
                    }
                    Some(Wait::Fold(f, xs, at)) => self.fold(f, xs, at, value)?,
                },
            };
        }
    }

    /// `map` with the results so far: the call for the next element, or
    /// the vector of results.
    fn map(&mut self, f: Value, xs: Value, out: Vec<Value>) -> Result<Next, Fault> {
        let Some(x) = items(&xs)?.get(out.len()) else {
            return Ok(Next::Value(Value::agg(out)));
        };
        let next = self.applied(&f, [x.clone()])?;
        self.waits.push(Wait::Map(f, xs, out));
        Ok(next)
    }

    /// `fold` at position `at` with the value so far.
    fn fold(&mut self, f: Value, xs: Value, at: usize, acc: Value) -> Result<Next, Fault> {
        let Some(x) = items(&xs)?.get(at) else {
            return Ok(Next::Value(acc));
        };
        let next = self.applied(&f, [acc, x.clone()])?;
        self.waits.push(Wait::Fold(f, xs, at + 1));
        Ok(next)
    }

    /// Lets machine code run from the instruction of `cur` as far as it
    /// goes. It stops at an instruction the interpreter has to run.
    /// Gives the value when the call of `cur` returned there; its frame
    /// is then cleared, and the call is still counted.
    #[cfg(all(
        any(target_arch = "x86_64", target_arch = "aarch64"),
        target_os = "linux"
    ))]
    fn machine(&mut self, cur: &mut Frame) -> Option<Value> {
        use crate::jit::Stop;
        let jit = self.jit?;
        // `top` is at most the limit, and so is the room: a frame that
        // fits the room is one a call here could claim.
        // It grows with the stack, so a deep recursion is handed to the
        // interpreter a few times and not once in every so many calls.
        let room = (self.top + self.top.max(MACHINE_ROOM)).min(MAX_STACK_REGISTERS);
        if self.stack.len() < room {
            self.stack.resize(room, UNSET);
        }
        let calls = MAX_CALL_DEPTH.saturating_sub(self.depth);
        let registers = &mut self.stack[cur.base..];
        match jit.run(
            self.prog,
            cur.func,
            cur.pc,
            registers,
            calls,
            &mut self.recs,
        ) {
            Stop::At(pc) => cur.pc = pc,
            Stop::Returned(value) => return Some(value),
            Stop::Calls(records) => self.taken_up(cur, records),
        }
        None
    }

    /// Takes up the calls machine code had in progress, from its
    /// records: the call that stopped is first and becomes `cur`, the
    /// last is the call `cur` was, and the frame of each is right after
    /// the frame of its caller.
    #[cfg(all(
        any(target_arch = "x86_64", target_arch = "aarch64"),
        target_os = "linux"
    ))]
    fn taken_up(&mut self, cur: &mut Frame, records: usize) {
        let mut base = cur.base;
        for at in (0..records).rev() {
            let rec = self.recs[at];
            let frame = Frame {
                func: rec.func,
                pc: rec.pc,
                base,
                dst: rec.dst,
            };
            base += self.prog.fns[rec.func as usize].nregs as usize;
            if at == 0 {
                *cur = frame;
                self.top = base;
            } else {
                self.waits.push(Wait::Code(frame));
                self.depth += 1;
            }
        }
    }

    #[cfg(not(all(
        any(target_arch = "x86_64", target_arch = "aarch64"),
        target_os = "linux"
    )))]
    fn machine(&mut self, _cur: &mut Frame) -> Option<Value> {
        None
    }

    /// Lets machine code run from the instruction of `cur`, through
    /// every call that returns there, until `cur` is at an instruction
    /// the interpreter has to run. Gives the value when the run is over
    /// instead.
    fn ahead(&mut self, cur: &mut Frame) -> Result<Option<Value>, Fault> {
        while let Some(value) = self.machine(cur) {
            match self.returned(cur.base, value)? {
                Go::Run(frame) => *cur = frame,
                Go::Done(value) => return Ok(Some(value)),
            }
        }
        Ok(None)
    }

    /// Takes the value of register `r` out of the frame at the top of
    /// the stack, which starts at `base`, and clears the frame.
    fn cleared(&mut self, base: usize, r: Reg) -> Value {
        let value = std::mem::replace(&mut self.stack[base + r as usize], UNSET);
        for used in &mut self.stack[base..self.top] {
            used.put(UNSET);
        }
        value
    }

    /// Ends the call whose frame starts at `base`, which is cleared, and
    /// gives `value` to what waits for it.
    fn returned(&mut self, base: usize, value: Value) -> Result<Go, Fault> {
        self.top = base;
        self.depth -= 1;
        self.settle(Next::Value(value))
    }

    /// Runs a call of `func` to its return.
    fn exec(&mut self, func: u32, args: Vec<Value>) -> Result<Value, Fault> {
        let mut cur = self.enter(func, args.len(), args)?;
        loop {
            if let Some(value) = self.ahead(&mut cur)? {
                return Ok(value);
            }
            let code = &self.prog.fns[cur.func as usize];
            let ins = code.ins[cur.pc as usize];
            cur.pc += 1;
            let base = cur.base;
            match ins {
                Ins::Jump(to) => cur.pc = to,
                Ins::JumpIf(..) | Ins::ForTest(..) | Ins::ForNext(..) => {
                    if let Some(to) = self.branch(base, ins)? {
                        cur.pc = to;
                    }
                }
                Ins::Call(dst, callee, args) => {
                    cur.dst = dst;
                    self.waits.push(Wait::Code(cur));
                    cur = self.call(code, cur, callee, args)?;
                }
                Ins::CallReg(dst, f, args) => {
                    let args = values(code, &self.stack[base..], args);
                    let (target, args) = Self::callee(self.reg(base, f), args)?;
                    cur.dst = dst;
                    self.waits.push(Wait::Code(cur));
                    cur = self.running(Next::Call(target, args))?;
                }
                Ins::Prim(dst, prim, args) => {
                    let args = values(code, &self.stack[base..], args);
                    cur.dst = dst;
                    self.waits.push(Wait::Code(cur));
                    cur = self.running(Next::Call(Target::Prim(prim), args))?;
                }
                Ins::Check(c, ensures) => self.check(code, base, c, ensures)?,
                Ins::Ret(r) => {
                    let value = self.cleared(base, r);
                    cur = match self.returned(base, value)? {
                        Go::Run(frame) => frame,
                        Go::Done(value) => return Ok(value),
                    };
                }
                _ => {
                    step(code, &mut self.stack[base..], ins)?;
                }
            }
        }
    }

    /// Where a conditional jump goes, if it is taken.
    fn branch(&mut self, base: usize, ins: Ins) -> Result<Option<u32>, Fault> {
        match ins {
            Ins::JumpIf(c, want, to) => {
                let Value::Bool(c) = self.reg(base, c) else {
                    return Err(bad("a condition that is not a Bool"));
                };
                Ok((*c == want).then_some(to))
            }
            Ins::ForTest(i, hi, to) => {
                let more = ordered(BinOp::Lt, self.reg(base, i), self.reg(base, hi))?;
                Ok((!more).then_some(to))
            }
            Ins::ForNext(i, to) => {
                // The counter is below the bound, so this fits.
                let next = match self.reg(base, i) {
                    Value::Nat(n) => Value::Nat(n + 1),
                    Value::Int(n) => Value::Int(n + 1),
                    _ => return Err(bad("a counter that is not a Nat or an Int")),
                };
                self.set(base, i, next);
                Ok(Some(to))
            }
            _ => Ok(None),
        }
    }

    /// `settle`, where a call waits: there is bytecode to run after it.
    fn running(&mut self, next: Next) -> Result<Frame, Fault> {
        match self.settle(next)? {
            Go::Run(frame) => Ok(frame),
            Go::Done(_) => Err(bad("a call that nothing waits for")),
        }
    }

    fn check(&self, code: &Code, base: usize, c: Reg, ensures: bool) -> Result<(), Fault> {
        match (self.reg(base, c), ensures) {
            (Value::Bool(true), _) => Ok(()),
            (Value::Bool(false), false) => Err(Fault::Requires(code.name.clone())),
            (Value::Bool(false), true) => Err(Fault::Ensures(code.name.clone())),
            _ => Err(bad("a contract that is not a Bool")),
        }
    }

    /// A built-in: its value, or the first call it makes.
    fn prim(&mut self, prim: Prim, mut args: Vec<Value>) -> Result<Next, Fault> {
        if args.len() != prim.arity() {
            return Err(bad("a built-in with the wrong number of arguments"));
        }
        match prim {
            Prim::Map => {
                let (xs, f) = (args.pop(), args.pop());
                self.map(f.unwrap_or(UNSET), xs.unwrap_or(UNSET), Vec::new())
            }
            Prim::Fold => {
                let (xs, acc, f) = (args.pop(), args.pop(), args.pop());
                let (xs, acc, f) = (
                    xs.unwrap_or(UNSET),
                    acc.unwrap_or(UNSET),
                    f.unwrap_or(UNSET),
                );
                self.fold(f, xs, 0, acc)
            }
            Prim::ReadFile
            | Prim::SecretFile
            | Prim::SecretEnv
            | Prim::EnvVar
            | Prim::Args
            | Prim::ReadStdin
            | Prim::ReadTtySecret
            | Prim::SecretMatches
            | Prim::WriteFile
            | Prim::AppendFile
            | Prim::RemoveFile
            | Prim::PathExists
            | Prim::IsFile
            | Prim::IsDir
            | Prim::ListDir
            | Prim::MkdirP
            | Prim::Cwd
            | Prim::Realpath
            | Prim::MktempDir
            | Prim::RemoveTempDir
            | Prim::FileSize
            | Prim::IsSymlink
            | Prim::IsExecutable
            | Prim::ChmodMode
            | Prim::CopyFile
            | Prim::RenameFile
            | Prim::WalkDir
            | Prim::NowEpochMs
            | Prim::NowUtcIso
            | Prim::NowMonotonicMs
            | Prim::SleepMs
            | Prim::Sha256File
            | Prim::Exit
            | Prim::Print
            | Prim::Eprint
            | Prim::Exec
            | Prim::ExecOk
            | Prim::Pipe
            | Prim::ExecTimeout
            | Prim::ExecWith
            | Prim::ExecWithSecrets => {
                let value = crate::io::call(prim, &args, self.cli_args, self.out)
                    .ok_or_else(|| bad("a built-in that is not `io`, run as one that is"))??;
                Ok(Next::Value(value))
            }
            Prim::Declassify => match args.pop() {
                Some(Value::Str(token)) => {
                    let (fit, said) = crate::mcp::declassified(&token);
                    if fit {
                        self.token = Some(token);
                    }
                    Ok(Next::Value(said))
                }
                _ => Err(bad("`declassify authorization` given what is not a Str")),
            },
            Prim::McpCall => {
                let token = self.token.as_deref();
                Ok(Next::Value(crate::mcp::call_remote(
                    self.prog, &args, token,
                )?))
            }
            _ => Ok(Next::Value(builtin(prim, &args)?)),
        }
    }
}

/// A built-in that calls nothing of the program. `args` has as many
/// values as the built-in takes. Out of line: inlined where the machine
/// runs `map` and `fold`, it makes their turns slower.
#[inline(never)]
fn builtin(prim: Prim, args: &[Value]) -> Result<Value, Fault> {
    Ok(match prim {
        Prim::IntToF64
        | Prim::F64ToF32
        | Prim::F32ToF64
        | Prim::NatToF64
        | Prim::NatToF32
        | Prim::SqrtF64
        | Prim::SqrtF32
        | Prim::IsFiniteF64
        | Prim::IsFiniteF32
        | Prim::ExpF64
        | Prim::LnF64
        | Prim::SinF64
        | Prim::CosF64
        | Prim::TanhF64
        | Prim::AbsF64
        | Prim::FloorF64
        | Prim::CeilF64
        | Prim::TruncF64
        | Prim::NearestF64 => converted(prim, &args[0])?,
        Prim::SumF32 => sum_f32(&args[0])?,
        _ if crate::floats::has(prim) => crate::floats::call(prim, args)
            .ok_or_else(|| bad(&format!("`{prim:?}` of a value of another type")))?,
        Prim::Zeros => filled(&args[0], &Value::F64(0.0), "`zeros` of a value")?,
        Prim::Fill => filled(&args[0], &args[1], "`fill` of a count")?,
        // The number, once it is held to be a place in the vector.
        Prim::Fin => {
            let Value::Agg(items) = &args[0] else {
                return Err(bad("`fin` of a value that is not a vector"));
            };
            position(&args[1], items.len())?;
            args[1].clone()
        }
        Prim::Nat => args[0].clone(),
        Prim::WrappingAdd | Prim::WrappingSub | Prim::WrappingMul => wrapped(prim, args)?,
        Prim::Sum => summed(&args[0])?,
        Prim::JsonGet => json_get(&args[0], &args[1])?,
        Prim::StrSplit
        | Prim::StrLines
        | Prim::StrJoin
        | Prim::StrTrim
        | Prim::StrContains
        | Prim::StrStartsWith
        | Prim::StrEndsWith
        | Prim::StrReplace
        | Prim::StrSlice
        | Prim::ParseInt
        | Prim::IntToStr
        | Prim::NatToStr
        | Prim::PathJoin
        | Prim::PathDirname
        | Prim::PathBasename
        | Prim::PathExt
        | Prim::StrMatchGlob => crate::str_prims::call(prim, args)?,
        Prim::Sha256Str => {
            crate::time_hash_prims::call(prim, args).ok_or_else(|| bad("sha256_str missing"))??
        }
        // The rest are aprender's, but for `map` and `fold`, which the
        // machine runs itself.
        _ => crate::aprender::call(prim, args)
            .ok_or_else(|| bad("a built-in that calls, run as one that does not"))??,
    })
}

/// A vector of as many of the one value as the count says.
fn filled(count: &Value, value: &Value, what: &str) -> Result<Value, Fault> {
    let Value::Nat(n) = count else {
        return Err(bad(&format!("{what} that is not a Nat")));
    };
    let n = usize::try_from(*n).map_err(|_| Fault::Memory)?;
    let mut out = Vec::new();
    out.try_reserve_exact(n).map_err(|_| Fault::Memory)?;
    out.resize(n, value.clone());
    Ok(Value::agg(out))
}

/// The sum, difference or product of two `Nat`s, modulo 2^64.
fn wrapped(prim: Prim, args: &[Value]) -> Result<Value, Fault> {
    let [Value::Nat(a), Value::Nat(b)] = args else {
        return Err(bad(&format!("`{prim:?}` of a value that is not a Nat")));
    };
    Ok(Value::Nat(match prim {
        Prim::WrappingAdd => a.wrapping_add(*b),
        Prim::WrappingSub => a.wrapping_sub(*b),
        _ => a.wrapping_mul(*b),
    }))
}

/// `json_get src path`: extracts a value from JSON text by dot-separated path.
fn json_get(src: &Value, path: &Value) -> Result<Value, Fault> {
    let (Value::Str(src), Value::Str(path)) = (src, path) else {
        return Err(bad("`json_get` of a value that is not a Str"));
    };
    Ok(match crate::json::query(src, path) {
        Ok(text) => crate::aprender::variant(crate::aprender::OK, vec![Value::Str(Rc::from(text))]),
        Err(code) => crate::aprender::err(code, Vec::new()),
    })
}

/// Adds from the left, starting from 0.0.
fn summed(xs: &Value) -> Result<Value, Fault> {
    let mut total = Value::F64(0.0);
    for x in items(xs)? {
        total = scalar(BinOp::Add, &total, x)?;
    }
    Ok(total)
}

fn sum_f32(v: &Value) -> Result<Value, Fault> {
    let Value::Agg(xs) = v else {
        return Err(bad("`sum_f32` of a value that is not a vector"));
    };
    let mut acc = 0.0f32;
    for x in xs.as_slice() {
        let Value::F32(f) = x else {
            return Err(bad("`sum_f32` of a vector that is not f32"));
        };
        acc = crate::det_math::canon_f32(acc + *f);
    }
    Ok(Value::F32(acc))
}

/// A number as a number of another type, and the first functions of one
/// float.
fn converted(prim: Prim, a: &Value) -> Result<Value, Fault> {
    match (prim, a) {
        // Rounds to the nearest f64, ties to even.
        (Prim::IntToF64, Value::Int(n)) => Ok(Value::F64(*n as f64)),
        (Prim::IntToF64, _) => Err(bad("`int_to_f64` of a value that is not an Int")),
        // Rounds to the nearest f32, ties to even; too large gives an
        // infinity.
        (Prim::F64ToF32, Value::F64(x)) => Ok(Value::F32(canon32(*x as f32))),
        (Prim::F64ToF32, _) => Err(bad("`f64_to_f32` of a value that is not an f64")),
        // Exact.
        (Prim::F32ToF64, Value::F32(x)) => Ok(Value::F64(canon(f64::from(*x)))),
        (Prim::F32ToF64, _) => Err(bad("`f32_to_f64` of a value that is not an f32")),
        (Prim::NatToF64, Value::Nat(n)) => Ok(Value::F64(*n as f64)),
        (Prim::NatToF64, _) => Err(bad("`nat_to_f64` of a value that is not a Nat")),
        (Prim::NatToF32, Value::Nat(n)) => Ok(Value::F32(*n as f32)),
        (Prim::NatToF32, _) => Err(bad("`nat_to_f32` of a value that is not a Nat")),
        (Prim::SqrtF64, Value::F64(x)) => Ok(Value::F64(crate::det_math::sqrt_f64(*x))),
        (Prim::SqrtF64, _) => Err(bad("`sqrt_f64` of a value that is not an f64")),
        (Prim::SqrtF32, Value::F32(x)) => Ok(Value::F32(crate::det_math::sqrt_f32(*x))),
        (Prim::SqrtF32, _) => Err(bad("`sqrt_f32` of a value that is not an f32")),
        (Prim::IsFiniteF64, Value::F64(x)) => Ok(Value::Bool(crate::det_math::is_finite_f64(*x))),
        (Prim::IsFiniteF64, _) => Err(bad("`is_finite_f64` of a value that is not an f64")),
        (Prim::IsFiniteF32, Value::F32(x)) => Ok(Value::Bool(crate::det_math::is_finite_f32(*x))),
        (Prim::IsFiniteF32, _) => Err(bad("`is_finite_f32` of a value that is not an f32")),
        (Prim::ExpF64, Value::F64(x)) => Ok(Value::F64(crate::det_math::exp_f64(*x))),
        (Prim::ExpF64, _) => Err(bad("`exp_f64` of a value that is not an f64")),
        (Prim::LnF64, Value::F64(x)) => Ok(Value::F64(crate::det_math::ln_f64(*x))),
        (Prim::LnF64, _) => Err(bad("`ln_f64` of a value that is not an f64")),
        (Prim::SinF64, Value::F64(x)) => Ok(Value::F64(crate::det_math::sin_f64(*x))),
        (Prim::SinF64, _) => Err(bad("`sin_f64` of a value that is not an f64")),
        (Prim::CosF64, Value::F64(x)) => Ok(Value::F64(crate::det_math::cos_f64(*x))),
        (Prim::CosF64, _) => Err(bad("`cos_f64` of a value that is not an f64")),
        (Prim::TanhF64, Value::F64(x)) => Ok(Value::F64(crate::det_math::tanh_f64(*x))),
        (Prim::TanhF64, _) => Err(bad("`tanh_f64` of a value that is not an f64")),
        (Prim::AbsF64, Value::F64(x)) => Ok(Value::F64(canon(x.abs()))),
        (Prim::AbsF64, _) => Err(bad("`abs_f64` of a value that is not an f64")),
        (Prim::FloorF64, Value::F64(x)) => Ok(Value::F64(canon(x.floor()))),
        (Prim::FloorF64, _) => Err(bad("`floor_f64` of a value that is not an f64")),
        (Prim::CeilF64, Value::F64(x)) => Ok(Value::F64(canon(x.ceil()))),
        (Prim::CeilF64, _) => Err(bad("`ceil_f64` of a value that is not an f64")),
        (Prim::TruncF64, Value::F64(x)) => Ok(Value::F64(canon(x.trunc()))),
        (Prim::TruncF64, _) => Err(bad("`trunc_f64` of a value that is not an f64")),
        (Prim::NearestF64, Value::F64(x)) => Ok(Value::F64(canon(x.round_ties_even()))),
        (Prim::NearestF64, _) => Err(bad("`nearest_f64` of a value that is not an f64")),
        _ => Err(bad("a conversion that is not one")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn why(r: Result<Value, Fault>) -> String {
        match r {
            Err(Fault::Internal(why)) => why.to_string(),
            _ => "not an internal fault".to_string(),
        }
    }

    /// The interpreter never asks for these; each is a fault, not a panic.
    #[test]
    fn a_builtin_run_the_wrong_way_is_an_internal_fault() {
        let args = [UNSET, UNSET, UNSET];
        for prim in [Prim::Map, Prim::Fold] {
            assert_eq!(
                why(builtin(prim, &args)),
                "a built-in that calls, run as one that does not"
            );
        }
        assert_eq!(
            why(converted(Prim::Sum, &UNSET)),
            "a conversion that is not one"
        );
    }
}
