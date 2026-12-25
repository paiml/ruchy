//! The JIT: machine code for the bytecode, on x86-64 and arm64 Linux.
//! `both` has the templates; `x64` and `a64` write each step of them in
//! machine code.
//!
//! One pass, one template per instruction, no register allocation: the
//! values stay in the interpreter's frame, and machine code and the
//! interpreter can swap at any instruction. Instructions on numbers
//! and `Bool`s and the jumps have a template. An instruction that
//! makes, reads or changes a vector, a tuple, a record, a variant, a
//! text or a function value has none of its own: machine code calls a
//! helper for it, which runs the interpreter's own code for that one
//! instruction (`vm::step`) on the same frame. Machine code hands the
//! run back to the interpreter, at the same instruction and with
//! nothing changed, for
//!
//! - contracts, calls of function values, and calls of built-ins other than
//!   `int_to_f64`, `f64_to_f32`, `f32_to_f64`, `nat`, `fin`, the `sum` of
//!   `f64`s and the wrapping arithmetic, which have templates,
//! - an instruction the helper could not run without a fault,
//! - a register that does not hold the kind of value its type says,
//! - and any result that is not plain: an overflow, a zero divisor, a
//!   division by `-1`, a NaN.
//!
//! The interpreter then runs that instruction, so every fault and every
//! NaN is made in one place and the two engines cannot disagree on them.
//!
//! A call of a function whose registers all hold numbers and `Bool`s
//! runs in machine code: the caller's code puts the arguments in a new
//! frame right after its own and calls the code of the function, and a
//! `ret` there clears the frame and returns the value. When code hands
//! the run back with such calls in progress, each of them writes a
//! record on the way out, and the interpreter takes the calls up from
//! the records, in the frames where they are.
//!
//! A call of any other function is a machine call too. The code copies
//! an argument that counts its references to the new frame and adds one
//! to the count; when the result of the call goes to the register of the
//! argument, the value is moved and not counted. A `ret` takes one from
//! the count of each value the frame held and leaves its own value in
//! the first register, and the caller's code moves it from there to the
//! register of the call. A helper does each of these as a whole when a
//! value is a text or a function, when a count would go to 0, when an
//! argument is given twice, or when the frame has more than
//! `MAX_CLEARED` registers or the call more than so many arguments.
//!
//! A read of an element of a vector, its length, and a write of an
//! element back to the same variable have templates, for elements that
//! are numbers or `Bool`s. The read leaves for the interpreter when the
//! index is outside the vector; the write also when anything else
//! refers to the vector, so a copy is made in one place only.
//! A read of a part of a record or tuple that is a number or a `Bool`
//! has a template too, and leaves when the value has no such part.
//!
//! Float templates use scalar operations, SSE2 on x86-64, one per
//! instruction: the same operations the interpreter's Rust compiles to.

#[cfg(test)]
use crate::ast::BinOp;
use crate::code::Args;
use crate::code::{Code, Ins, Program};
use crate::ir::{Module, Reg};
use crate::types::Ty;
use crate::value::Value;
use crate::vm::UNSET;

#[cfg(target_arch = "aarch64")]
mod a64;
mod both;
mod exe;
#[cfg(target_arch = "x86_64")]
mod x64;

#[cfg(target_arch = "aarch64")]
use a64 as arch;
use arch::{link, start};
use both::Asm;
#[cfg(target_arch = "x86_64")]
use x64 as arch;

pub(crate) use exe::Rec;

/// How machine code stopped.
pub(crate) enum Stop {
    /// At this instruction of the function it started in, for the
    /// interpreter to run.
    At(u32),
    /// The function it started in returned this, and its frame is
    /// cleared.
    Returned(Value),
    /// With calls in progress, in this many records: the call that
    /// stopped first, then its callers out to the function it started
    /// in.
    Calls(usize),
}

const _: () = assert!(std::mem::size_of::<Rec>() == 12);

/// A `ret` has a template in a function with no more registers than
/// this, and a call one with no more arguments: the code is a few
/// instructions for each, and no jump over it gets far.
const MAX_CLEARED: u32 = 64;

/// The bytes of a register in a frame: the tag, then the value.
const SLOT: usize = 24;
const _: () = assert!(std::mem::size_of::<Value>() == SLOT);

/// The highest tag of a value without a reference count.
const LAST_PLAIN: u8 = Value::TAG_BOOL;

/// Whether the helper runs this instruction when it has no template of
/// its own: the instructions that read and write only the registers of
/// their frame.
fn helped(ins: Ins) -> bool {
    matches!(
        ins,
        Ins::Const(..)
            | Ins::Move(..)
            | Ins::Bin(..)
            | Ins::Un(..)
            | Ins::Closure(..)
            | Ins::PrimRef(..)
            | Ins::Agg(..)
            | Ins::Variant(..)
            | Ins::Get(..)
            | Ins::IsVariant(..)
            | Ins::Payload(..)
            | Ins::Len(..)
            | Ins::Index(..)
            | Ins::SetIndex(..)
            | Ins::SetField(..)
    )
}

/// Puts the arguments of a call in the parameters of the callee, whose
/// frame `past` starts with. Nothing is written unless all of it can
/// be. The result goes to `d`.
fn passed(
    prog: &Program,
    code: &Code,
    room: (&mut [Value], &mut [Value]),
    d: Reg,
    callee: u32,
    args: Args,
) -> Option<()> {
    let (frame, past) = room;
    let into = prog.fns.get(callee as usize)?;
    let (from, count) = (args.0 as usize, args.1 as usize);
    let regs = code.args.get(from..from + count)?;
    let past = past.get_mut(..into.nregs as usize)?;
    let fit = |(param, arg): (&Reg, &Reg)| {
        (*param as usize) < past.len() && (*arg as usize) < frame.len()
    };
    if regs.len() != into.params.len() || !into.params.iter().zip(regs).all(fit) {
        return None;
    }
    for (param, arg) in into.params.iter().zip(regs) {
        past[*param as usize].put(crate::vm::argument(frame, regs, *arg, d));
    }
    Some(())
}

/// What machine code asks for at instruction `pc` of `func`, whose
/// frame `room` starts with. For a call: the arguments go to the frame
/// after this one. For a `ret`: the frame is cleared and the value
/// returned is left in its first register. For an instruction of
/// `helped`: the instruction is run as the interpreter runs it.
/// `false`, with no register changed, when that cannot be done: the
/// interpreter then runs the instruction, for the same fault.
fn step(prog: &Program, room: &mut [Value], func: u32, pc: u32) -> bool {
    let Some(code) = prog.fns.get(func as usize) else {
        return false;
    };
    let nregs = code.nregs as usize;
    let (Some(ins), true) = (code.ins.get(pc as usize).copied(), room.len() >= nregs) else {
        return false;
    };
    let (frame, past) = room.split_at_mut(nregs);
    match ins {
        Ins::Call(d, callee, args) => passed(prog, code, (frame, past), d, callee, args).is_some(),
        Ins::Ret(r) => {
            let Some(value) = frame.get_mut(r as usize) else {
                return false;
            };
            let value = std::mem::replace(value, UNSET);
            // Not `fill`, which clones the value it is given each time.
            for register in &mut *frame {
                register.put(UNSET);
            }
            frame[0] = value;
            true
        }
        // The one that comes most often, without the search for it.
        Ins::Agg(d, parts) => {
            crate::vm::agg(code, frame, d, parts);
            true
        }
        _ => helped(ins) && crate::vm::step(code, frame, ins).is_ok(),
    }
}

/// After the call at instruction `pc` of `func` returned in machine
/// code with its value in the first register of the frame after this
/// one: moves the value to the register the call names. `false` when
/// there is no such call or register.
fn landed(prog: &Program, room: &mut [Value], func: u32, pc: u32) -> bool {
    let Some(code) = prog.fns.get(func as usize) else {
        return false;
    };
    let nregs = code.nregs as usize;
    let Some(Ins::Call(d, _, _)) = code.ins.get(pc as usize).copied() else {
        return false;
    };
    if room.len() <= nregs || d as usize >= nregs {
        return false;
    }
    let value = std::mem::replace(&mut room[nregs], UNSET);
    room[d as usize] = value;
    true
}

/// What a register holds, by its type.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Int,
    Nat,
    F64,
    F32,
    Bool,
    Other,
}

/// An argument of a call: its register, the parameter, and its tag when
/// it is a number or a `Bool`.
type Pass = (Reg, usize, Option<u8>);

impl Kind {
    fn of(ty: &Ty) -> Kind {
        match ty {
            Ty::Int => Kind::Int,
            Ty::Nat | Ty::Fin(_) => Kind::Nat,
            Ty::F64 => Kind::F64,
            Ty::F32 => Kind::F32,
            Ty::Bool => Kind::Bool,
            _ => Kind::Other,
        }
    }

    fn tag(self) -> Option<u8> {
        match self {
            Kind::Int => Some(Value::TAG_INT),
            Kind::Nat => Some(Value::TAG_NAT),
            Kind::F64 => Some(Value::TAG_F64),
            Kind::F32 => Some(Value::TAG_F32),
            Kind::Bool => Some(Value::TAG_BOOL),
            Kind::Other => None,
        }
    }

    /// The value with these bits. `None` when the kind is not plain.
    fn value(self, bits: u64) -> Option<Value> {
        Some(match self {
            Kind::Int => Value::Int(bits as i64),
            Kind::Nat => Value::Nat(bits),
            Kind::F64 => Value::F64(f64::from_bits(bits)),
            Kind::F32 => Value::F32(f32::from_bits(bits as u32)),
            Kind::Bool => Value::Bool(bits & 0xFF != 0),
            Kind::Other => return None,
        })
    }
}

/// Where a jump in the machine code goes.
#[derive(Clone, Copy)]
enum To {
    /// The code of an instruction of this function.
    Pc(u32),
    /// Back to the interpreter, at this instruction.
    Exit(u32),
    /// Out of this function, after a call of this instruction to that
    /// function, whose result goes to that register, did not return a
    /// value.
    Unwind(u32, u32, Reg),
}

/// Whether each instruction, and the place after the last, is one a jump
/// goes to.
fn landed_on(code: &Code) -> Vec<bool> {
    let mut on = vec![false; code.ins.len() + 1];
    for ins in &code.ins {
        if let Ins::Jump(t) | Ins::JumpIf(_, _, t) | Ins::ForTest(_, _, t) | Ins::ForNext(_, t) =
            *ins
        {
            if let Some(on) = on.get_mut(t as usize) {
                *on = true;
            }
        }
    }
    on
}

/// Whether what is known of the registers' tags is still so after the
/// template of this instruction, which can leave for the interpreter or
/// not: it wrote the tag of its result and changed no other register.
fn keeps_tags(ins: Ins, leaves: bool) -> bool {
    match ins {
        // Both engines write the same tag.
        Ins::Const(..) => true,
        Ins::Move(..)
        | Ins::Bin(..)
        | Ins::Un(..)
        | Ins::JumpIf(..)
        | Ins::Len(..)
        | Ins::Get(..)
        | Ins::IsVariant(..)
        | Ins::Payload(..)
        | Ins::Prim(..) => !leaves,
        _ => false,
    }
}

/// The machine code of a program.
pub(crate) struct Jit {
    exe: exe::Exe,
    /// For each function: its registers, what it returns, and for each
    /// instruction with a template, where its code starts.
    fns: Vec<(usize, Kind, Vec<Option<u32>>)>,
}

impl Jit {
    /// `None` when the host gives no memory for code, or a function is
    /// too large for the templates.
    pub(crate) fn compile(prog: &Program, module: &Module) -> Option<Jit> {
        if prog.fns.len() != module.fns.len() {
            return None;
        }
        let regs = |f: &crate::ir::Func| f.regs.iter().map(Kind::of).collect();
        let kinds: Vec<Vec<Kind>> = module.fns.iter().map(regs).collect();
        let rets: Vec<Kind> = module.fns.iter().map(|f| Kind::of(&f.ret)).collect();
        let shape = exe::shape();
        let helpers = exe::helpers();
        let mut bytes = start();
        let mut fns = Vec::new();
        let mut entries = Vec::new();
        let mut calls = Vec::new();
        for (func, code) in prog.fns.iter().enumerate() {
            let nregs = code.nregs as usize;
            if nregs.checked_mul(SLOT)? > i32::MAX as usize || nregs != kinds[func].len() {
                return None;
            }
            entries.push(bytes.len());
            let mut asm = Asm {
                prog,
                kinds: &kinds,
                rets: &rets,
                shape,
                func: func as u32,
                code,
                bytes,
                fixups: Vec::new(),
                pc: 0,
                seen: Vec::new(),
                calls,
                helpers,
            };
            let at = asm.assembled()?;
            bytes = asm.bytes;
            calls = asm.calls;
            if bytes.len() > i32::MAX as usize {
                return None;
            }
            let starts = at.iter().map(|(start, made)| made.then_some(*start));
            fns.push((nregs, rets[func], starts.collect()));
        }
        // A call goes to the first instruction of its function.
        for (place, callee) in calls {
            link(&mut bytes, place, *entries.get(callee as usize)?)?;
        }
        let exe = exe::Exe::new(&bytes)?;
        Some(Jit { exe, fns })
    }

    /// Runs machine code from instruction `pc` of `func`. `room` starts
    /// with the frame of `func`, and every register after the frame
    /// holds a value without a reference count: the frames of at most
    /// `calls` calls in progress at once go there. Stops at `pc` itself,
    /// with nothing run, when the instruction has no template. `prog` is
    /// the program this was compiled from.
    pub(crate) fn run(
        &self,
        prog: &Program,
        func: u32,
        pc: u32,
        room: &mut [Value],
        calls: usize,
        recs: &mut [Rec],
    ) -> Stop {
        let Some((nregs, ret, starts)) = self.fns.get(func as usize) else {
            return Stop::At(pc);
        };
        let Some(Some(start)) = starts.get(pc as usize) else {
            return Stop::At(pc);
        };
        if room.len() < *nregs {
            return Stop::At(pc);
        }
        match self.exe.run(prog, *start as usize, room, calls, recs) {
            None => Stop::At(pc),
            Some((at, 0, _)) => Stop::At(at as u32),
            // Only the template of a `ret` leaves 1: with the value in
            // the first register of the frame when it is not a number
            // or a `Bool`.
            Some((bits, 1, _)) => Stop::Returned(match (ret.value(bits), room.first_mut()) {
                (Some(value), _) => value,
                (None, Some(first)) => std::mem::replace(first, UNSET),
                (None, None) => return Stop::At(pc),
            }),
            Some((_, _, records)) => Stop::Calls(records),
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
/// Computes & validates Granlund-Montgomery signed 64-bit magic `(m, shift, add_n)`
/// for positive constant divisor `d >= 2` (Hacker's Delight Fig. 10-1).
/// Returns `None` if `d < 2` or compile-time `i128` edge validation fails.
pub(super) fn signed_div_magic(d: i64) -> Option<(i64, u8, bool)> {
    if d < 2 {
        return None;
    }
    let du = d as u128;
    let two63: u128 = 1u128 << 63;
    let nc = two63 - 1 - (two63 % du);
    let mut p: u32 = 63;
    let (mut q1, mut r1) = (two63 / nc, two63 % nc);
    let (mut q2, mut r2) = (two63 / du, two63 % du);
    loop {
        p += 1;
        (q1, r1) = doubled(q1, r1, nc);
        (q2, r2) = doubled(q2, r2, du);
        let delta = du - r2;
        if q1 > delta || (q1 == delta && r1 != 0) {
            break;
        }
        if p >= 127 {
            return None;
        }
    }
    let q = q2 + 1;
    let add_n = q >= two63;
    let m = (q as u64) as i64;
    let shift = (p - 64) as u8;
    if shift >= 64 {
        return None;
    }
    let edges = [
        i64::MIN,
        i64::MIN + 1,
        -d.saturating_add(1),
        -d,
        -d + 1,
        -1,
        0,
        1,
        d - 1,
        d,
        d.saturating_add(1),
        i64::MAX - 1,
        i64::MAX,
    ];
    let holds = |n: i64| by_magic(n, m, shift, add_n) == n / d;
    edges.into_iter().all(holds).then_some((m, shift, add_n))
}

/// The quotient and remainder by `by` of twice the number `q` and `r` are
/// those of.
#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
fn doubled(q: u128, r: u128, by: u128) -> (u128, u128) {
    let more = u128::from(r << 1 >= by);
    ((q << 1) + more, (r << 1) - more * by)
}

/// What the machine code for these numbers makes of `n`.
#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
fn by_magic(n: i64, m: i64, shift: u8, add_n: bool) -> i64 {
    let mut t = ((n as i128 * m as i128) >> 64) as i64;
    if add_n {
        t = t.wrapping_add(n);
    }
    t >>= shift;
    t.wrapping_add(((t as u64) >> 63) as i64)
}

#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
pub(super) fn const_div_rhs(
    code: &Code,
    pc: u32,
    seen_nonempty: bool,
    a: Reg,
    b: Reg,
) -> Option<i64> {
    if pc == 0 || !seen_nonempty || a == b {
        return None;
    }
    match code.ins.get((pc - 1) as usize) {
        Some(Ins::Const(r, k)) if *r == b => match code.consts.get(*k as usize) {
            Some(Value::Int(v)) if *v >= 2 => Some(*v),
            _ => None,
        },
        _ => None,
    }
}
