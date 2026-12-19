//! The JIT: machine code for the bytecode, on x86-64 and arm64 Linux.
//! The templates in this file are those for x86-64; `a64` has the same
//! templates for arm64.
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
//! - contracts, calls of built-ins and of function values,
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
//! the records, in the frames where they are. A call of any other
//! function is a machine call too, with helpers for what the templates
//! cannot do: one clones the arguments into the new frame, the `ret`
//! of the callee calls one that drops what the frame held and leaves
//! the value in its first register, and the caller's code calls one
//! that moves a value with a reference count to the register of the
//! call.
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

#[cfg(any(target_arch = "x86_64", test))]
use crate::ast::BinOp;
#[cfg(target_arch = "x86_64")]
use crate::ast::UnOp;
use crate::code::Args;
use crate::code::{Code, Ins, Program};
use crate::ir::{Module, Reg};
use crate::types::Ty;
use crate::value::Value;
use crate::vm::UNSET;

#[cfg(target_arch = "aarch64")]
mod a64;
mod exe;

#[cfg(target_arch = "aarch64")]
use a64::{link, start, Asm};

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

/// The entry, `mov r8, rdx; jmp rsi`, then the code that writes a
/// record from `esi`, `eax` and `ecx`: `mov r9, [r8 + 16]`,
/// `mov [r9], esi`, `mov [r9 + 4], eax`, `mov [r9 + 8], ecx`,
/// `add qword [r8 + 16], 12`, `ret`.
#[cfg(target_arch = "x86_64")]
const START: [u8; 26] = [
    0x49, 0x89, 0xD0, 0xFF, 0xE6, 0x4D, 0x8B, 0x48, 0x10, 0x41, 0x89, 0x31, 0x41, 0x89, 0x41, 0x04,
    0x41, 0x89, 0x49, 0x08, 0x49, 0x83, 0x40, 0x10, 0x0C, 0xC3,
];
/// Where the code that writes a record starts.
#[cfg(target_arch = "x86_64")]
const RECORD: usize = 5;

/// The code every program starts with.
#[cfg(target_arch = "x86_64")]
fn start() -> Vec<u8> {
    START.to_vec()
}

/// Sets the distance of the call at `place` to the code at `target`.
#[cfg(target_arch = "x86_64")]
fn link(bytes: &mut [u8], place: usize, target: usize) -> Option<()> {
    let distance = (target as i64 - (place as i64 + 4)) as i32;
    bytes
        .get_mut(place..place + 4)?
        .copy_from_slice(&distance.to_le_bytes());
    Some(())
}
const _: () = assert!(std::mem::size_of::<Rec>() == 12);

/// A `ret` has a template in a function with no more registers than
/// this: its code is a few instructions for each.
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
/// be.
fn passed(
    prog: &Program,
    code: &Code,
    frame: &[Value],
    past: &mut [Value],
    callee: u32,
    args: Args,
) -> Option<()> {
    let into = prog.fns.get(callee as usize)?;
    let (from, count) = (args.0 as usize, args.1 as usize);
    let regs = code.args.get(from..from + count)?;
    let fits = |r: &Reg, len: usize| (*r as usize) < len;
    let room = past.len().min(into.nregs as usize);
    if regs.len() != into.params.len()
        || past.len() < into.nregs as usize
        || !regs.iter().all(|r| fits(r, frame.len()))
        || !into.params.iter().all(|p| fits(p, room))
    {
        return None;
    }
    for (param, arg) in into.params.iter().zip(regs) {
        past[*param as usize] = frame[*arg as usize].clone();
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
        Ins::Call(_, callee, args) => passed(prog, code, frame, past, callee, args).is_some(),
        Ins::Ret(r) => {
            let Some(value) = frame.get_mut(r as usize) else {
                return false;
            };
            let value = std::mem::replace(value, UNSET);
            frame.fill(UNSET);
            frame[0] = value;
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

// Conditions, as the low four bits of `jcc` and `setcc`.
#[cfg(target_arch = "x86_64")]
const O: u8 = 0x0;
#[cfg(target_arch = "x86_64")]
const B: u8 = 0x2;
#[cfg(target_arch = "x86_64")]
const AE: u8 = 0x3;
#[cfg(target_arch = "x86_64")]
const E: u8 = 0x4;
#[cfg(target_arch = "x86_64")]
const NE: u8 = 0x5;
#[cfg(target_arch = "x86_64")]
const BE: u8 = 0x6;
#[cfg(target_arch = "x86_64")]
const A: u8 = 0x7;
#[cfg(target_arch = "x86_64")]
const P: u8 = 0xA;
#[cfg(target_arch = "x86_64")]
const L: u8 = 0xC;
#[cfg(target_arch = "x86_64")]
const GE: u8 = 0xD;
#[cfg(target_arch = "x86_64")]
const LE: u8 = 0xE;
#[cfg(target_arch = "x86_64")]
const G: u8 = 0xF;

/// The machine code of one function as it is assembled. Every memory
/// operand of a register is `[rdi + disp32]`: `rdi` is the frame.
#[cfg(target_arch = "x86_64")]
struct Asm<'c> {
    prog: &'c Program,
    /// What the registers of each function hold.
    kinds: &'c [Vec<Kind>],
    /// What each function returns.
    rets: &'c [Kind],
    /// Where the parts of a vector are, when they are where the
    /// templates can use them.
    shape: Option<exe::Shape>,
    /// The function being assembled.
    func: u32,
    code: &'c Code,
    bytes: Vec<u8>,
    /// The four bytes at each place are a jump distance yet to be set.
    fixups: Vec<(usize, To)>,
    /// The instruction being assembled.
    pc: u32,
    /// The registers this instruction has seen the tag of.
    seen: Vec<(Reg, Option<u8>)>,
    /// The four bytes at each place are the distance of a call to the
    /// code of that function, yet to be set.
    calls: Vec<(usize, u32)>,
    /// Where the helpers are.
    helpers: exe::Helpers,
}

#[cfg(target_arch = "x86_64")]
impl Asm<'_> {
    fn kind(&self, r: Reg) -> Kind {
        let mine = self.kinds.get(self.func as usize);
        let kind = mine.and_then(|kinds| kinds.get(r as usize));
        kind.copied().unwrap_or(Kind::Other)
    }

    /// `code`, then the place of register `r` plus `plus`.
    fn mem(&mut self, code: &[u8], r: Reg, plus: usize) {
        self.slot(code, r as usize, plus);
    }

    /// `code`, then the place `plus` bytes into the register `slot`
    /// registers from the start of the frame. It can be a register of
    /// the frame after this one.
    fn slot(&mut self, code: &[u8], slot: usize, plus: usize) {
        // A frame is below 2^31 bytes: `compile` checks it, and `call`
        // checks two frames.
        let disp = (slot * SLOT + plus) as u32;
        self.bytes.extend_from_slice(code);
        self.bytes.extend_from_slice(&disp.to_le_bytes());
    }

    /// The tag of `r`.
    fn tag(&mut self, code: &[u8], r: Reg) {
        self.mem(code, r, 0);
    }

    /// The value of `r`.
    fn val(&mut self, code: &[u8], r: Reg) {
        self.mem(code, r, 8);
    }

    fn jump(&mut self, code: &[u8], to: To) {
        self.bytes.extend_from_slice(code);
        self.fixups.push((self.bytes.len(), to));
        self.bytes.extend_from_slice(&[0; 4]);
    }

    /// Leaves for the interpreter when the condition holds.
    fn exit_if(&mut self, cond: u8) {
        self.jump(&[0x0F, 0x80 | cond], To::Exit(self.pc));
    }

    /// Leaves unless `r` holds a value with this tag.
    fn guard(&mut self, r: Reg, tag: u8) {
        if self.seen.contains(&(r, Some(tag))) {
            return;
        }
        // cmp qword [r], tag
        self.tag(&[0x48, 0x83, 0xBF], r);
        self.bytes.push(tag);
        self.exit_if(NE);
        self.seen.push((r, Some(tag)));
    }

    /// Leaves unless `r` holds a value without a reference count, which
    /// can be written over without a drop.
    fn guard_plain(&mut self, r: Reg) {
        if self.seen.iter().any(|(seen, _)| *seen == r) {
            return;
        }
        self.tag(&[0x48, 0x83, 0xBF], r);
        self.bytes.push(LAST_PLAIN);
        self.exit_if(A);
        self.seen.push((r, None));
    }

    /// Stores `rax` as the value of `d` with this tag. `d` was guarded.
    fn store(&mut self, d: Reg, tag: u8) {
        // mov [d + 8], rax
        self.val(&[0x48, 0x89, 0x87], d);
        self.set_tag(d, tag);
    }

    fn set_tag(&mut self, d: Reg, tag: u8) {
        if self.seen.contains(&(d, Some(tag))) {
            return;
        }
        // mov qword [d], tag
        self.tag(&[0x48, 0xC7, 0x87], d);
        self.bytes.extend_from_slice(&u32::from(tag).to_le_bytes());
    }

    /// Stores the condition as the `Bool` in `d`.
    fn store_cond(&mut self, d: Reg, cond: u8) {
        // setcc al; movzx eax, al
        self.bytes
            .extend_from_slice(&[0x0F, 0x90 | cond, 0xC0, 0x0F, 0xB6, 0xC0]);
        self.store(d, Value::TAG_BOOL);
    }

    /// `Int` or `Nat` arithmetic. `false` when there is no template.
    fn whole(&mut self, op: BinOp, a: Reg, b: Reg, signed: bool) -> bool {
        let rax_a: &[u8] = &[0x48, 0x8B, 0x87];
        let rcx_b: &[u8] = &[0x48, 0x8B, 0x8F];
        let carry = if signed { O } else { B };
        match op {
            BinOp::Add | BinOp::Sub => {
                self.val(rax_a, a);
                let code = if op == BinOp::Add { 0x03 } else { 0x2B };
                self.val(&[0x48, code, 0x87], b);
                self.exit_if(carry);
            }
            BinOp::Mul if signed => {
                self.val(rax_a, a);
                // imul rax, [b]
                self.val(&[0x48, 0x0F, 0xAF, 0x87], b);
                self.exit_if(O);
            }
            BinOp::Mul => {
                self.val(rax_a, a);
                self.val(rcx_b, b);
                // mul rcx
                self.bytes.extend_from_slice(&[0x48, 0xF7, 0xE1]);
                self.exit_if(O);
            }
            BinOp::Div | BinOp::Rem => {
                self.val(rcx_b, b);
                // test rcx, rcx
                self.bytes.extend_from_slice(&[0x48, 0x85, 0xC9]);
                self.exit_if(E);
                if signed {
                    // cmp rcx, -1
                    self.bytes.extend_from_slice(&[0x48, 0x83, 0xF9, 0xFF]);
                    self.exit_if(E);
                }
                self.val(rax_a, a);
                // cqo; idiv rcx, or xor edx, edx; div rcx
                let divide: &[u8] = if signed {
                    &[0x48, 0x99, 0x48, 0xF7, 0xF9]
                } else {
                    &[0x31, 0xD2, 0x48, 0xF7, 0xF1]
                };
                self.bytes.extend_from_slice(divide);
                if op == BinOp::Rem {
                    // mov rax, rdx
                    self.bytes.extend_from_slice(&[0x48, 0x89, 0xD0]);
                }
            }
            _ => return false,
        }
        true
    }

    /// The prefix of a scalar SSE operation on this kind of float.
    fn float_prefix(kind: Kind) -> u8 {
        if kind == Kind::F64 {
            0xF2
        } else {
            0xF3
        }
    }

    /// `xmm0 = [r]`.
    fn load_float(&mut self, kind: Kind, r: Reg) {
        self.val(&[Self::float_prefix(kind), 0x0F, 0x10, 0x87], r);
    }

    /// Compares `xmm0` with `[r]`, or with itself.
    fn compare_float(&mut self, kind: Kind, r: Option<Reg>) {
        if kind == Kind::F64 {
            self.bytes.push(0x66);
        }
        match r {
            Some(r) => self.val(&[0x0F, 0x2E, 0x87], r),
            None => self.bytes.extend_from_slice(&[0x0F, 0x2E, 0xC0]),
        }
    }

    /// Float arithmetic. `false` when there is no template.
    fn float(&mut self, kind: Kind, d: Reg, op: BinOp, a: Reg, b: Reg) -> bool {
        let code = match op {
            BinOp::Add => 0x58,
            BinOp::Mul => 0x59,
            BinOp::Sub => 0x5C,
            BinOp::Div => 0x5E,
            _ => return false,
        };
        self.load_float(kind, a);
        self.val(&[Self::float_prefix(kind), 0x0F, code, 0x87], b);
        // A NaN is not equal to itself: the interpreter makes it.
        self.compare_float(kind, None);
        self.exit_if(P);
        // movsd or movss [d + 8], xmm0
        self.val(&[Self::float_prefix(kind), 0x0F, 0x11, 0x87], d);
        true
    }

    /// An order or an equality of two numbers of `kind`, as the
    /// condition to store.
    fn compare(&mut self, kind: Kind, op: BinOp, a: Reg, b: Reg) -> u8 {
        let whole = |signed: u8, unsigned: u8| if kind == Kind::Int { signed } else { unsigned };
        if matches!(kind, Kind::Int | Kind::Nat) {
            // mov rax, [a]; cmp rax, [b]
            self.val(&[0x48, 0x8B, 0x87], a);
            self.val(&[0x48, 0x3B, 0x87], b);
            return match op {
                BinOp::Eq => E,
                BinOp::Ne => NE,
                BinOp::Lt => whole(L, B),
                BinOp::Le => whole(LE, BE),
                BinOp::Gt => whole(G, A),
                _ => whole(GE, AE),
            };
        }
        // After a float compare, "above" is false when either is a NaN.
        let (first, second) = match op {
            BinOp::Lt | BinOp::Le => (b, a),
            _ => (a, b),
        };
        self.load_float(kind, first);
        self.compare_float(kind, Some(second));
        match op {
            BinOp::Eq | BinOp::Ne => {
                // With a NaN the interpreter answers.
                self.exit_if(P);
                if op == BinOp::Eq {
                    E
                } else {
                    NE
                }
            }
            BinOp::Lt | BinOp::Gt => A,
            _ => AE,
        }
    }

    fn bin(&mut self, d: Reg, op: BinOp, a: Reg, b: Reg) -> bool {
        let kind = self.kind(a);
        let (Some(tag), true) = (kind.tag(), kind != Kind::Bool && self.kind(b) == kind) else {
            return false;
        };
        let compares = matches!(
            op,
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge
        );
        self.guard(a, tag);
        self.guard(b, tag);
        self.guard_plain(d);
        if compares {
            let cond = self.compare(kind, op, a, b);
            self.store_cond(d, cond);
            return true;
        }
        match kind {
            Kind::Int | Kind::Nat => {
                let made = self.whole(op, a, b, kind == Kind::Int);
                if made {
                    self.store(d, tag);
                }
                made
            }
            _ => {
                let made = self.float(kind, d, op, a, b);
                if made {
                    self.set_tag(d, tag);
                }
                made
            }
        }
    }

    fn un(&mut self, d: Reg, op: UnOp, a: Reg) -> bool {
        match (op, self.kind(a)) {
            (UnOp::Neg, Kind::Int) => {
                self.guard(a, Value::TAG_INT);
                self.guard_plain(d);
                // mov rax, [a]; neg rax
                self.val(&[0x48, 0x8B, 0x87], a);
                self.bytes.extend_from_slice(&[0x48, 0xF7, 0xD8]);
                self.exit_if(O);
                self.store(d, Value::TAG_INT);
                true
            }
            (UnOp::Not, Kind::Bool) => {
                self.guard(a, Value::TAG_BOOL);
                self.guard_plain(d);
                // movzx eax, byte [a]; xor eax, 1
                self.val(&[0x0F, 0xB6, 0x87], a);
                self.bytes.extend_from_slice(&[0x83, 0xF0, 0x01]);
                self.store(d, Value::TAG_BOOL);
                true
            }
            _ => false,
        }
    }

    fn constant(&mut self, d: Reg, k: u32) -> bool {
        let (bits, tag) = match self.code.consts.get(k as usize) {
            Some(Value::Int(x)) => (*x as u64, Value::TAG_INT),
            Some(Value::Nat(x)) => (*x, Value::TAG_NAT),
            Some(Value::F64(x)) => (x.to_bits(), Value::TAG_F64),
            Some(Value::F32(x)) => (u64::from(x.to_bits()), Value::TAG_F32),
            Some(Value::Bool(x)) => (u64::from(*x), Value::TAG_BOOL),
            _ => return false,
        };
        self.guard_plain(d);
        // mov rax, bits
        self.bytes.extend_from_slice(&[0x48, 0xB8]);
        self.bytes.extend_from_slice(&bits.to_le_bytes());
        self.store(d, tag);
        true
    }

    fn moved(&mut self, d: Reg, a: Reg) -> bool {
        let Some(tag) = self.kind(a).tag() else {
            return false;
        };
        self.guard(a, tag);
        self.guard_plain(d);
        self.val(&[0x48, 0x8B, 0x87], a);
        self.store(d, tag);
        true
    }

    /// The tag of a `for` counter and whether it is signed.
    fn counter(&self, i: Reg) -> Option<(u8, bool)> {
        match self.kind(i) {
            Kind::Int => Some((Value::TAG_INT, true)),
            Kind::Nat => Some((Value::TAG_NAT, false)),
            _ => None,
        }
    }

    fn branch(&mut self, ins: Ins) -> bool {
        match ins {
            Ins::Jump(to) => self.jump(&[0xE9], To::Pc(to)),
            Ins::JumpIf(c, want, to) if self.kind(c) == Kind::Bool => {
                self.guard(c, Value::TAG_BOOL);
                // cmp byte [c + 8], want
                self.val(&[0x80, 0xBF], c);
                self.bytes.push(u8::from(want));
                self.jump(&[0x0F, 0x80 | E], To::Pc(to));
            }
            Ins::ForTest(i, hi, to) if self.kind(i) == self.kind(hi) => {
                let Some((tag, signed)) = self.counter(i) else {
                    return false;
                };
                self.guard(i, tag);
                self.guard(hi, tag);
                self.val(&[0x48, 0x8B, 0x87], i);
                self.val(&[0x48, 0x3B, 0x87], hi);
                let done = if signed { GE } else { AE };
                self.jump(&[0x0F, 0x80 | done], To::Pc(to));
            }
            Ins::ForNext(i, to) => {
                let Some((tag, _)) = self.counter(i) else {
                    return false;
                };
                self.guard(i, tag);
                // inc qword [i + 8]: the counter is below the bound.
                self.val(&[0x48, 0xFF, 0x87], i);
                self.jump(&[0xE9], To::Pc(to));
            }
            _ => return false,
        }
        true
    }

    /// The template of the instruction. `false`, with nothing
    /// assembled, when it has none.
    fn template(&mut self, ins: Ins) -> bool {
        match ins {
            Ins::Const(d, k) => self.constant(d, k),
            Ins::Move(d, a) => self.moved(d, a),
            Ins::Bin(d, op, a, b) => self.bin(d, op, a, b),
            Ins::Un(d, op, a) => self.un(d, op, a),
            Ins::Call(d, callee, args) => self.call(d, callee, args),
            Ins::Ret(r) => self.ret(r),
            Ins::Index(d, a, i) => self.index(d, a, i),
            Ins::SetIndex(d, a, i, v) => self.set_index(d, a, i, v),
            Ins::Len(d, a) => self.len(d, a),
            Ins::Get(d, a, k) => self.get(d, a, k),
            _ => self.branch(ins),
        }
    }

    /// A call of the helper at `at` for this instruction, with the
    /// frame, the function, the instruction and the `Ctx`. `rdi` and
    /// `r8` are kept on the stack, which is set to a multiple of 16
    /// bytes for the call. Ends with `test eax, eax`.
    fn helper(&mut self, at: u64) {
        // push rdi; push r8; mov esi, func; mov edx, pc; mov rcx, r8
        self.bytes.extend_from_slice(&[0x57, 0x41, 0x50, 0xBE]);
        self.bytes.extend_from_slice(&self.func.to_le_bytes());
        self.bytes.push(0xBA);
        self.bytes.extend_from_slice(&self.pc.to_le_bytes());
        self.bytes.extend_from_slice(&[0x4C, 0x89, 0xC1]);
        // mov rax, rsp; and rsp, -16; push rax; push rax
        self.bytes
            .extend_from_slice(&[0x48, 0x89, 0xE0, 0x48, 0x83, 0xE4, 0xF0, 0x50, 0x50]);
        // mov rax, at; call rax
        self.bytes.extend_from_slice(&[0x48, 0xB8]);
        self.bytes.extend_from_slice(&at.to_le_bytes());
        self.bytes.extend_from_slice(&[0xFF, 0xD0]);
        // mov rsp, [rsp]; pop r8; pop rdi; test eax, eax
        self.bytes
            .extend_from_slice(&[0x48, 0x8B, 0x24, 0x24, 0x41, 0x58, 0x5F, 0x85, 0xC0]);
        // The helper may have written any register.
        self.seen.clear();
    }

    /// An instruction the helper runs: leaves for the interpreter when
    /// the helper could not.
    fn helped(&mut self) -> bool {
        self.helper(self.helpers.step);
        self.exit_if(NE);
        true
    }

    /// A call of a function of the program: its frame goes right after
    /// this one. When every register of the callee and what it returns
    /// is a number or a `Bool`, the arguments are put there by this
    /// code; otherwise by the helper, which also takes a result that is
    /// not a number or a `Bool` to `d`.
    fn call(&mut self, d: Reg, callee: u32, args: Args) -> bool {
        let prog = self.prog;
        let (Some(code), Some(kinds), Some(ret)) = (
            prog.fns.get(callee as usize),
            self.kinds.get(callee as usize),
            self.rets.get(callee as usize).copied(),
        ) else {
            return false;
        };
        let (from, count) = (args.0 as usize, args.1 as usize);
        let Some(regs) = self.code.args.get(from..from + count) else {
            return false;
        };
        if self.kind(d) != ret || regs.len() != code.params.len() {
            return false;
        }
        let mut plain = ret != Kind::Other && kinds.iter().all(|kind| *kind != Kind::Other);
        let mut passed = Vec::new();
        for (arg, param) in regs.iter().zip(&code.params) {
            let kind = self.kind(*arg);
            match (kind.tag(), kinds.get(*param as usize) == Some(&kind)) {
                (Some(tag), true) => passed.push((*arg, *param as usize, tag)),
                _ => plain = false,
            }
        }
        let mine = self.code.nregs as usize;
        let both = mine + code.nregs as usize;
        let (Ok(shift), Ok(reach)) = (i32::try_from(mine * SLOT), i32::try_from(both * SLOT))
        else {
            return false;
        };
        // Every check comes before the first write.
        if plain {
            for (arg, _, tag) in &passed {
                self.guard(*arg, *tag);
            }
        }
        if ret != Kind::Other {
            self.guard_plain(d);
        }
        // cmp qword [r8 + 8], 0: no call is left to make here.
        self.bytes
            .extend_from_slice(&[0x49, 0x83, 0x78, 0x08, 0x00]);
        self.exit_if(E);
        // lea rax, [rdi + reach]; cmp rax, [r8]: the new frame has to
        // end inside the room.
        self.bytes.extend_from_slice(&[0x48, 0x8D, 0x87]);
        self.bytes.extend_from_slice(&reach.to_le_bytes());
        self.bytes.extend_from_slice(&[0x49, 0x3B, 0x00]);
        self.exit_if(A);
        if plain {
            for (arg, param, tag) in passed {
                // mov rax, [arg + 8]; mov [param + 8], rax; mov qword
                // [param], tag
                self.val(&[0x48, 0x8B, 0x87], arg);
                self.slot(&[0x48, 0x89, 0x87], mine + param, 8);
                self.slot(&[0x48, 0xC7, 0x87], mine + param, 0);
                self.bytes.extend_from_slice(&u32::from(tag).to_le_bytes());
            }
        } else {
            self.helper(self.helpers.step);
            self.exit_if(NE);
        }
        // dec qword [r8 + 8]; add rdi, shift; call
        self.bytes
            .extend_from_slice(&[0x49, 0xFF, 0x48, 0x08, 0x48, 0x81, 0xC7]);
        self.bytes.extend_from_slice(&shift.to_le_bytes());
        self.bytes.push(0xE8);
        self.calls.push((self.bytes.len(), callee));
        self.bytes.extend_from_slice(&[0; 4]);
        // sub rdi, shift; cmp edx, 1
        self.bytes.extend_from_slice(&[0x48, 0x81, 0xEF]);
        self.bytes.extend_from_slice(&shift.to_le_bytes());
        self.bytes.extend_from_slice(&[0x83, 0xFA, 0x01]);
        self.jump(&[0x0F, 0x80 | NE], To::Unwind(self.pc, callee, d));
        // inc qword [r8 + 8]
        self.bytes.extend_from_slice(&[0x49, 0xFF, 0x40, 0x08]);
        match ret.tag() {
            Some(result) => self.store(d, result),
            None => self.helper(self.helpers.landed),
        }
        true
    }

    /// Returns with 1 in `edx` and every register of the frame an
    /// unwritten one. A number or a `Bool` is returned in `rax`; any
    /// other value is left in the first register of the frame, for the
    /// caller to take. When a register of the function can hold a
    /// reference, the helper clears the frame.
    fn ret(&mut self, r: Reg) -> bool {
        let kind = self.kind(r);
        let nregs = self.code.nregs;
        if self.rets.get(self.func as usize) != Some(&kind) {
            return false;
        }
        let mine = self.kinds.get(self.func as usize);
        let plain = mine.is_some_and(|kinds| kinds.iter().all(|kind| *kind != Kind::Other));
        if let Some(tag) = kind.tag() {
            self.guard(r, tag);
        }
        if let (Some(_), true) = (kind.tag(), plain && nregs <= MAX_CLEARED) {
            for other in 0..nregs {
                self.guard_plain(other);
            }
            // mov rax, [r + 8]
            self.val(&[0x48, 0x8B, 0x87], r);
            for cleared in 0..nregs {
                self.unwritten(cleared);
            }
        } else {
            self.helper(self.helpers.step);
            self.exit_if(NE);
            if kind != Kind::Other {
                // mov rax, [first register + 8]
                self.val(&[0x48, 0x8B, 0x87], 0);
                self.unwritten(0);
            }
        }
        // mov edx, 1; ret
        self.bytes
            .extend_from_slice(&[0xBA, 0x01, 0x00, 0x00, 0x00, 0xC3]);
        true
    }

    /// `mov qword [r], tag of Bool; mov qword [r + 8], 0`: `r` held no
    /// reference.
    fn unwritten(&mut self, r: Reg) {
        self.tag(&[0x48, 0xC7, 0x87], r);
        self.bytes
            .extend_from_slice(&u32::from(Value::TAG_BOOL).to_le_bytes());
        self.val(&[0x48, 0xC7, 0x87], r);
        self.bytes.extend_from_slice(&[0; 4]);
    }

    /// The start of a template on the element of the vector in `a` at
    /// the index in `i`: the element is then at `[rdx + rax * 8]`.
    /// Leaves for the interpreter when `a` holds no vector or the index
    /// is outside it, and with `unshared`, when anything else refers to
    /// the vector.
    fn element(&mut self, shape: exe::Shape, a: Reg, i: Reg, unshared: bool) -> bool {
        let Some((tag, _)) = self.counter(i) else {
            return false;
        };
        self.guard(i, tag);
        self.guard(a, Value::TAG_AGG);
        // mov rdx, [a + 8]
        self.val(&[0x48, 0x8B, 0x97], a);
        if unshared {
            for count in [shape.strong, shape.weak] {
                // cmp qword [rdx + count], 1
                self.bytes
                    .extend_from_slice(&[0x48, 0x83, 0x7A, count, 0x01]);
                self.exit_if(NE);
            }
        }
        // mov rax, [i + 8]; cmp rax, [rdx + len]: as unsigned numbers,
        // so an index below zero is outside too.
        self.val(&[0x48, 0x8B, 0x87], i);
        self.bytes.extend_from_slice(&[0x48, 0x3B, 0x42, shape.len]);
        self.exit_if(AE);
        // mov rdx, [rdx + ptr]; lea rax, [rax + rax * 2]: an element is
        // three words.
        self.bytes
            .extend_from_slice(&[0x48, 0x8B, 0x52, shape.ptr, 0x48, 0x8D, 0x04, 0x40]);
        true
    }

    /// `d` takes the element of the vector in `a` at the index in `i`.
    fn index(&mut self, d: Reg, a: Reg, i: Reg) -> bool {
        let (Some(shape), Some(tag), true) = (self.shape, self.kind(d).tag(), d != a) else {
            return false;
        };
        if !self.element(shape, a, i, false) {
            return false;
        }
        self.guard_plain(d);
        // cmp qword [rdx + rax * 8], tag
        self.bytes.extend_from_slice(&[0x48, 0x83, 0x3C, 0xC2, tag]);
        self.exit_if(NE);
        // mov rax, [rdx + rax * 8 + 8]
        self.bytes
            .extend_from_slice(&[0x48, 0x8B, 0x44, 0xC2, 0x08]);
        self.store(d, tag);
        true
    }

    /// The element at the index in `i` of the vector in `a` becomes the
    /// value of `v`, in place: only when the vector goes back to the
    /// register it came from.
    fn set_index(&mut self, d: Reg, a: Reg, i: Reg, v: Reg) -> bool {
        let (Some(shape), Some(tag), true) = (self.shape, self.kind(v).tag(), d == a) else {
            return false;
        };
        self.guard(v, tag);
        if !self.element(shape, a, i, true) {
            return false;
        }
        // cmp qword [rdx + rax * 8], the last plain tag: the element
        // written over must need no drop.
        self.bytes
            .extend_from_slice(&[0x48, 0x83, 0x3C, 0xC2, LAST_PLAIN]);
        self.exit_if(A);
        // mov rcx, [v + 8]; mov [rdx + rax * 8 + 8], rcx; mov qword
        // [rdx + rax * 8], tag
        self.val(&[0x48, 0x8B, 0x8F], v);
        self.bytes
            .extend_from_slice(&[0x48, 0x89, 0x4C, 0xC2, 0x08, 0x48, 0xC7, 0x04, 0xC2]);
        self.bytes.extend_from_slice(&u32::from(tag).to_le_bytes());
        true
    }

    /// `d` takes the length of the vector in `a`.
    fn len(&mut self, d: Reg, a: Reg) -> bool {
        let (Some(shape), true) = (self.shape, d != a && self.kind(d) == Kind::Nat) else {
            return false;
        };
        self.guard(a, Value::TAG_AGG);
        self.guard_plain(d);
        // mov rdx, [a + 8]; mov rax, [rdx + len]
        self.val(&[0x48, 0x8B, 0x97], a);
        self.bytes.extend_from_slice(&[0x48, 0x8B, 0x42, shape.len]);
        self.store(d, Value::TAG_NAT);
        true
    }

    /// `d` takes part `k` of the record or tuple in `a`.
    fn get(&mut self, d: Reg, a: Reg, k: u32) -> bool {
        let (Some(shape), Some(tag), true) = (self.shape, self.kind(d).tag(), d != a) else {
            return false;
        };
        // Where the part is from the first: three words each.
        let Some(part) = k.checked_mul(SLOT as u32).filter(|p| *p < 1 << 30) else {
            return false;
        };
        self.guard(a, Value::TAG_AGG);
        self.guard_plain(d);
        // mov rdx, [a + 8]; cmp qword [rdx + len], k: leaves when the
        // value has `k` parts or fewer.
        self.val(&[0x48, 0x8B, 0x97], a);
        self.bytes.extend_from_slice(&[0x48, 0x81, 0x7A, shape.len]);
        self.bytes.extend_from_slice(&k.to_le_bytes());
        self.exit_if(BE);
        // mov rdx, [rdx + ptr]; cmp qword [rdx + part], tag
        self.bytes.extend_from_slice(&[0x48, 0x8B, 0x52, shape.ptr]);
        self.bytes.extend_from_slice(&[0x48, 0x83, 0xBA]);
        self.bytes.extend_from_slice(&part.to_le_bytes());
        self.bytes.push(tag);
        self.exit_if(NE);
        // mov rax, [rdx + part + 8]
        self.bytes.extend_from_slice(&[0x48, 0x8B, 0x82]);
        self.bytes.extend_from_slice(&(part + 8).to_le_bytes());
        self.store(d, tag);
        true
    }

    /// `mov eax, pc; xor edx, edx; ret`.
    fn leave(&mut self, pc: u32) {
        self.bytes.push(0xB8);
        self.bytes.extend_from_slice(&pc.to_le_bytes());
        self.bytes.extend_from_slice(&[0x31, 0xD2, 0xC3]);
    }

    /// `call` of the code that writes a record.
    fn record(&mut self) {
        self.bytes.push(0xE8);
        let distance = (RECORD as i64 - (self.bytes.len() as i64 + 4)) as i32;
        self.bytes.extend_from_slice(&distance.to_le_bytes());
    }

    /// Where a call that did not return a value goes. The callee
    /// stopped at an instruction (`edx` is 0, the instruction is in
    /// `eax`) or with its own calls recorded (`edx` is 2). Writes a
    /// record for the callee in the first case, then one for this
    /// function, and returns 2 in `edx`.
    fn unwind(&mut self, pc: u32, callee: u32, d: Reg) {
        // test edx, edx; jne over the callee's record
        self.bytes.extend_from_slice(&[0x85, 0xD2, 0x75, 12]);
        // mov esi, callee; xor ecx, ecx
        self.bytes.push(0xBE);
        self.bytes.extend_from_slice(&callee.to_le_bytes());
        self.bytes.extend_from_slice(&[0x31, 0xC9]);
        self.record();
        // mov esi, this function; mov eax, the next instruction; mov
        // ecx, d
        self.bytes.push(0xBE);
        self.bytes.extend_from_slice(&self.func.to_le_bytes());
        self.bytes.push(0xB8);
        self.bytes.extend_from_slice(&(pc + 1).to_le_bytes());
        self.bytes.push(0xB9);
        self.bytes.extend_from_slice(&d.to_le_bytes());
        self.record();
        // mov edx, 2; ret
        self.bytes
            .extend_from_slice(&[0xBA, 0x02, 0x00, 0x00, 0x00, 0xC3]);
    }

    /// Assembles the function, as `function` does.
    #[allow(clippy::unnecessary_wraps)]
    fn assembled(&mut self) -> Option<Vec<(u32, bool)>> {
        Some(self.function())
    }

    /// Assembles the function. Gives, for each instruction, where its
    /// code starts and whether it has a template.
    fn function(&mut self) -> Vec<(u32, bool)> {
        let mut at = Vec::new();
        for (pc, ins) in self.code.ins.iter().enumerate() {
            self.pc = pc as u32;
            self.seen.clear();
            let start = self.bytes.len();
            let (fixups, calls) = (self.fixups.len(), self.calls.len());
            let mut made = self.template(*ins);
            if !made {
                // A template that gave up part way left nothing.
                self.bytes.truncate(start);
                self.fixups.truncate(fixups);
                self.calls.truncate(calls);
                self.seen.clear();
                made = helped(*ins) && self.helped();
            }
            if !made {
                self.leave(pc as u32);
            }
            at.push((start as u32, made));
        }
        // Past the last instruction, and where the templates leave.
        let end = self.code.ins.len() as u32;
        let mut exits = vec![None; at.len()];
        let past = self.bytes.len() as u32;
        self.leave(end);
        for (place, to) in std::mem::take(&mut self.fixups) {
            let target = match to {
                To::Pc(pc) => at.get(pc as usize).map_or(past, |(start, _)| *start),
                To::Exit(pc) => match exits[pc as usize] {
                    Some(stub) => stub,
                    None => {
                        let stub = self.bytes.len() as u32;
                        self.leave(pc);
                        exits[pc as usize] = Some(stub);
                        stub
                    }
                },
                To::Unwind(pc, callee, d) => {
                    let stub = self.bytes.len() as u32;
                    self.unwind(pc, callee, d);
                    stub
                }
            };
            let distance = (target as i64 - (place as i64 + 4)) as i32;
            self.bytes[place..place + 4].copy_from_slice(&distance.to_le_bytes());
        }
        at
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
mod tests {
    use super::*;
    use std::rc::Rc;

    const UNSET: Value = Value::Bool(false);

    fn built(src: &str) -> (Module, Program, Jit) {
        let parsed = crate::parse::parse(src).expect("parse");
        let module = crate::lower::lower(&crate::check::check(&parsed).expect("check"));
        let prog = crate::code::compile(&module).expect("compile");
        let jit = Jit::compile(&prog, &module).expect("memory for code");
        (module, prog, jit)
    }

    fn named(module: &Module, name: &str) -> u32 {
        module.fns.iter().position(|f| f.name == name).unwrap() as u32
    }

    /// Runs `main` from its start in machine code alone, with `spare`
    /// registers after its frame and `calls` calls to make. Gives how it
    /// stopped, the registers and the records.
    fn started_with(
        src: &str,
        spare: usize,
        calls: usize,
    ) -> (Program, Stop, Vec<Value>, Vec<Rec>) {
        let (module, prog, jit) = built(src);
        let main = named(&module, "main");
        let mut room = vec![UNSET; prog.fns[main as usize].nregs as usize + spare];
        let mut recs = vec![Rec::default(); calls + 1];
        let stop = jit.run(&prog, main, 0, &mut room, calls, &mut recs);
        (prog, stop, room, recs)
    }

    fn started(src: &str) -> (Program, Stop, Vec<Value>) {
        let (prog, stop, room, _) = started_with(src, 0, 0);
        (prog, stop, room)
    }

    fn unset(room: &[Value]) -> bool {
        room.iter().all(|v| matches!(v, Value::Bool(false)))
    }

    const FIB: &str = "def fib (n : Int) : Int := if n < 2 then n else fib (n - 1) + fib (n - 2)\n\
                       def main : Int := fib 20\n";

    #[test]
    fn a_loop_runs_in_machine_code_through_its_ret() {
        let src = "def main : Int :=\n  let mut acc := 0\n  let lo : Int := -3\n  \
                   for i in lo..1000 do\n    acc := acc + i * 2 - i / 3 + i % 5\n  acc\n";
        let (_, stop, room) = started(src);
        let want: i64 = (-3..1000).map(|i| i * 2 - i / 3 + i % 5).sum();
        assert!(matches!(stop, Stop::Returned(Value::Int(got)) if got == want));
        assert!(unset(&room));
    }

    #[test]
    fn floats_bools_and_nats_run_in_machine_code() {
        let src = "def main : f64 :=\n  let mut x := 0.5\n  let mut n : Nat := 0\n  \
                   let mut small : f32 := 0.25\n  \
                   while (x < 100.0 && !(n >= 40)) || n == 0 do\n    \
                   x := x * 1.5 + 1.0 / 3.0 - 0.125\n    n := n + 3 * 1 - 2 / 1 + 7 % 4 - 3\n    \
                   small := small * small + small - small / small\n  x\n";
        let (_, stop, room) = started(src);
        let (mut x, mut n) = (0.5f64, 0u64);
        while (x < 100.0 && n < 40) || n == 0 {
            x = x * 1.5 + 1.0 / 3.0 - 0.125;
            n += 1;
        }
        assert!(matches!(stop, Stop::Returned(Value::F64(got)) if got.to_bits() == x.to_bits()));
        assert!(unset(&room));
    }

    #[test]
    fn every_plain_kind_returns_from_a_call_in_machine_code() {
        let src = "def a (x : Nat) : Nat := x + 1\ndef b (x : f32) : f32 := x * x\n\
                   def c (x : Bool) : Bool := !x\ndef d (x : f64) (y : Int) : f64 := x\n\
                   def main : Bool :=\n  let n := a 41\n  let f := b 1.5\n  let g := d 2.5 7\n  \
                   c (n == 43 || f < 2.0 || g < 2.0)\n";
        let (_, stop, room, _) = started_with(src, 64, 1);
        assert!(matches!(stop, Stop::Returned(Value::Bool(true))));
        assert!(unset(&room));
    }

    #[test]
    fn calls_run_in_machine_code_and_leave_the_room_unwritten() {
        let (_, stop, room, _) = started_with(FIB, 4096, 64);
        assert!(matches!(stop, Stop::Returned(Value::Int(6765))));
        assert!(unset(&room));
    }

    #[test]
    fn a_call_is_not_made_without_a_call_left_or_room_for_its_frame() {
        for (spare, calls) in [(4096, 0), (0, 64), (1, 64)] {
            let (prog, stop, room, _) = started_with(FIB, spare, calls);
            let Stop::At(pc) = stop else {
                panic!("did not stop at an instruction");
            };
            let main = prog.fns.iter().position(|f| f.name == "main").unwrap();
            assert!(matches!(prog.fns[main].ins[pc as usize], Ins::Call(..)));
            let nregs = prog.fns[main].nregs as usize;
            assert!(unset(&room[nregs..]));
        }
    }

    /// The frames the records describe, outermost first: the function,
    /// the instruction, the register for the result, and where the
    /// frame starts.
    fn frames(prog: &Program, recs: &[Rec]) -> Vec<(u32, u32, u32, usize)> {
        let mut base = 0;
        let mut out = Vec::new();
        for rec in recs.iter().rev() {
            out.push((rec.func, rec.pc, rec.dst, base));
            base += prog.fns[rec.func as usize].nregs as usize;
        }
        out
    }

    #[test]
    fn calls_in_progress_are_recorded_when_the_calls_run_out() {
        // Four calls can be in progress: `main`, then `fib` four deep,
        // stops at the call the fourth `fib` makes.
        let (prog, stop, room, recs) = started_with(FIB, 4096, 4);
        let Stop::Calls(records) = stop else {
            panic!("did not stop with calls in progress");
        };
        assert_eq!(records, 5);
        let frames = frames(&prog, &recs[..records]);
        let main = prog.fns.iter().position(|f| f.name == "main").unwrap() as u32;
        let fib = prog.fns.iter().position(|f| f.name == "fib").unwrap() as u32;
        assert_eq!(frames[0].0, main);
        let mut top = 0;
        for (at, (func, pc, dst, base)) in frames.iter().enumerate() {
            let code = &prog.fns[*func as usize];
            if at + 1 == frames.len() {
                // The call that stopped is at the call it could not make.
                assert!(matches!(code.ins[*pc as usize], Ins::Call(..)));
            } else {
                // A caller goes on after its call, and the result goes
                // to the register of that call.
                let Ins::Call(to, callee, _) = code.ins[*pc as usize - 1] else {
                    panic!("a record of a caller is not after a call");
                };
                assert_eq!((to, callee), (*dst, fib));
            }
            if at > 0 {
                assert_eq!(*func, fib);
                // The argument is in the frame: 20, 19, 18, 17.
                let n = code.params[0] as usize;
                assert!(matches!(room[base + n], Value::Int(got) if got == 21 - at as i64));
            }
            top = base + code.nregs as usize;
        }
        assert!(unset(&room[top..]));
    }

    #[test]
    fn a_fault_in_a_callee_stops_at_its_instruction_with_the_caller_recorded() {
        let src = "def up (x : Int) : Int := x + 9223372036854775807\n\
                   def main : Int := up 1\n";
        let (prog, stop, room, recs) = started_with(src, 64, 8);
        assert!(matches!(stop, Stop::Calls(2)));
        let frames = frames(&prog, &recs[..2]);
        let (func, pc, _, base) = frames[1];
        let Ins::Bin(_, BinOp::Add, a, _) = prog.fns[func as usize].ins[pc as usize] else {
            panic!("stopped at {pc}, which is not the `+`");
        };
        assert!(matches!(room[base + a as usize], Value::Int(1)));
    }

    #[test]
    fn an_overflow_leaves_at_its_instruction_with_the_operands_as_they_were() {
        let src = "def main : Int :=\n  let mut x := 9223372036854775807\n  x := x + 1\n  x\n";
        let (prog, stop, room) = started(src);
        let Stop::At(pc) = stop else {
            panic!("did not stop at an instruction");
        };
        let main = prog.fns.iter().position(|f| f.name == "main").unwrap();
        let Ins::Bin(_, BinOp::Add, a, b) = prog.fns[main].ins[pc as usize] else {
            panic!("stopped at {pc}, which is not the `+`");
        };
        assert!(matches!(room[a as usize], Value::Int(i64::MAX)));
        assert!(matches!(room[b as usize], Value::Int(1)));
    }

    #[test]
    fn a_register_that_holds_a_reference_is_not_written() {
        let (module, prog, jit) = built("def main : Int :=\n  let x := 7\n  x\n");
        let main = named(&module, "main");
        let text: Rc<str> = Rc::from("kept");
        let nregs = prog.fns[main as usize].nregs as usize;
        let mut frame = vec![Value::Str(text.clone()); nregs];
        assert!(matches!(
            jit.run(&prog, main, 0, &mut frame, 0, &mut []),
            Stop::At(0)
        ));
        assert_eq!(Rc::strong_count(&text), nregs + 1);
        assert!(frame.iter().all(|v| matches!(v, Value::Str(_))));
    }

    #[test]
    fn a_ret_does_not_clear_a_frame_that_holds_a_reference() {
        let (module, prog, jit) = built("def main : Int :=\n  let x := 7\n  let y := x\n  y\n");
        let main = named(&module, "main");
        let code = &prog.fns[main as usize];
        let ret = code.ins.len() as u32 - 1;
        let Ins::Ret(r) = code.ins[ret as usize] else {
            panic!("the last instruction is not the `ret`");
        };
        let text: Rc<str> = Rc::from("kept");
        for held in (0..code.nregs).filter(|held| *held != r) {
            let mut frame = vec![Value::Int(7); code.nregs as usize];
            frame[held as usize] = Value::Str(text.clone());
            let stop = jit.run(&prog, main, ret, &mut frame, 0, &mut []);
            assert!(matches!(stop, Stop::At(at) if at == ret));
            assert_eq!(Rc::strong_count(&text), 2);
            assert!(matches!(frame[r as usize], Value::Int(7)));
        }
    }

    #[test]
    fn nothing_runs_outside_a_function_or_on_a_frame_too_short() {
        let (module, prog, jit) = built("def main : Int :=\n  let x := 7\n  x\n");
        let main = named(&module, "main");
        let nregs = prog.fns[main as usize].nregs as usize;
        let mut short = vec![UNSET; nregs - 1];
        assert!(matches!(
            jit.run(&prog, main, 0, &mut short, 0, &mut []),
            Stop::At(0)
        ));
        let mut frame = vec![UNSET; nregs];
        assert!(matches!(
            jit.run(&prog, u32::MAX, 0, &mut frame, 0, &mut []),
            Stop::At(0)
        ));
        let stop = jit.run(&prog, main, u32::MAX, &mut frame, 0, &mut []);
        assert!(matches!(stop, Stop::At(u32::MAX)));
        assert!(unset(&frame));
    }

    #[test]
    fn no_call_is_made_when_there_is_no_room_for_a_record() {
        let (module, prog, jit) = built(FIB);
        let main = named(&module, "main");
        let mut room = vec![UNSET; prog.fns[main as usize].nregs as usize + 4096];
        let stop = jit.run(&prog, main, 0, &mut room, 64, &mut []);
        let Stop::At(pc) = stop else {
            panic!("did not stop at an instruction");
        };
        assert!(matches!(
            prog.fns[main as usize].ins[pc as usize],
            Ins::Call(..)
        ));
    }
    /// Runs alone the first instruction of `name` that `pick` takes, on
    /// a frame that holds `held` in the registers `pick` names. Gives
    /// whether it ran in machine code, and what those registers hold
    /// after.
    fn one(
        src: &str,
        name: &str,
        pick: impl Fn(&Ins) -> Option<Vec<Reg>>,
        held: Vec<Value>,
    ) -> (bool, Vec<Value>) {
        let (module, mut prog, _) = built(src);
        let func = named(&module, name);
        let found = prog.fns[func as usize].ins.iter().enumerate();
        let (pc, regs) = found
            .filter_map(|(pc, ins)| Some((pc as u32, pick(ins)?)))
            .next()
            .expect("the instruction");
        // The function ends after the instruction, so that machine
        // code stops there with the registers as the instruction left
        // them.
        prog.fns[func as usize].ins.truncate(pc as usize + 1);
        let jit = Jit::compile(&prog, &module).expect("machine code");
        let code = &prog.fns[func as usize];
        let mut frame = vec![UNSET; code.nregs as usize];
        for (reg, value) in regs.iter().zip(held) {
            frame[*reg as usize] = value;
        }
        let stop = jit.run(&prog, func, pc, &mut frame, 0, &mut []);
        let after = regs
            .iter()
            .map(|reg| std::mem::replace(&mut frame[*reg as usize], UNSET))
            .collect();
        (matches!(stop, Stop::At(at) if at > pc), after)
    }

    fn ints(value: &Value) -> Vec<i64> {
        let Value::Agg(items) = value else {
            panic!("not a vector");
        };
        let int = |v: &Value| match v {
            Value::Int(i) => *i,
            _ => panic!("not an Int"),
        };
        items.as_slice().iter().map(int).collect()
    }

    fn three() -> Value {
        Value::agg(vec![Value::Int(1), Value::Int(2), Value::Int(3)])
    }

    const PUT: &str = "def put (v : Vec Int ?) (i : Nat) (x : Int) : Vec Int ? :=\n  \
                       let mut w := v\n  w[i] := x\n  w\n\
                       def main : Vec Int ? := put [1, 2, 3] 1 9\n";

    /// The write of `put`, on the vector, with the index and the value.
    fn put(vector: Value, index: Value, value: Value) -> (bool, Value) {
        let pick = |ins: &Ins| match ins {
            Ins::SetIndex(d, a, i, v) if d == a => Some(vec![*a, *i, *v]),
            _ => None,
        };
        let (ran, mut after) = one(PUT, "put", pick, vec![vector, index, value]);
        (ran, after.swap_remove(0))
    }

    const AT: &str = "def at (v : Vec Int ?) (i : Nat) : Int := v[i]\n\
                      def main : Int := at [1, 2, 3] 1\n";

    /// The read of `at`, on the vector, with the index, into a register
    /// that holds `before`.
    fn at(vector: Value, index: Value, before: Value) -> (bool, Value) {
        let pick = |ins: &Ins| match ins {
            Ins::Index(d, a, i) => Some(vec![*a, *i, *d]),
            _ => None,
        };
        let (ran, mut after) = one(AT, "at", pick, vec![vector, index, before]);
        (ran, after.swap_remove(2))
    }

    #[test]
    fn the_parts_of_a_vector_are_found() {
        let shape = exe::shape().expect("the layout the templates are written for");
        let mut places = [shape.strong, shape.weak, shape.ptr, shape.len];
        places.sort_unstable();
        assert!(places.windows(2).all(|pair| pair[0] + 8 <= pair[1]));
        assert!(places[3] <= 32);
    }

    #[test]
    fn an_element_is_written_in_a_vector_nothing_else_holds() {
        for (index, want) in [(0, [9, 2, 3]), (1, [1, 9, 3]), (2, [1, 2, 9])] {
            let (ran, got) = put(three(), Value::Nat(index), Value::Int(9));
            assert!(ran);
            assert_eq!(ints(&got), want);
        }
        // A `Bool` goes where a number was: neither needs a drop.
        let flags = Value::agg(vec![Value::Bool(true), Value::Int(2)]);
        let (ran, got) = put(flags, Value::Nat(0), Value::Int(9));
        assert!(ran);
        assert_eq!(ints(&got), [9, 2]);
    }

    #[test]
    fn an_element_is_not_written_outside_the_vector() {
        for index in [3, 4, 1 << 63, u64::MAX] {
            let (ran, got) = put(three(), Value::Nat(index), Value::Int(9));
            assert!(!ran, "index {index}");
            assert_eq!(ints(&got), [1, 2, 3]);
        }
        let (ran, got) = put(Value::agg(Vec::new()), Value::Nat(0), Value::Int(9));
        assert!(!ran);
        assert!(ints(&got).is_empty());
    }

    #[test]
    fn an_element_is_not_written_in_a_vector_something_else_holds() {
        let other = three();
        let (ran, got) = put(other.clone(), Value::Nat(1), Value::Int(9));
        assert!(!ran);
        assert_eq!((ints(&got), ints(&other)), (vec![1, 2, 3], vec![1, 2, 3]));
        let vector = three();
        let Value::Agg(items) = &vector else {
            panic!("not a vector");
        };
        items.set_weak_for_test(2);
        let (ran, got) = put(vector, Value::Nat(1), Value::Int(9));
        assert!(!ran);
        assert_eq!(ints(&got), [1, 2, 3]);
        if let Value::Agg(after) = &got {
            assert_eq!(after.strong_count(), 1);
            after.set_weak_for_test(1);
        }
    }

    #[test]
    fn an_element_with_a_reference_count_is_not_written_over() {
        let text: Rc<str> = Rc::from("kept");
        let mixed = Value::agg(vec![Value::Int(1), Value::Str(text.clone())]);
        let (ran, got) = put(mixed, Value::Nat(1), Value::Int(9));
        assert!(!ran);
        assert_eq!(Rc::strong_count(&text), 2);
        drop(got);
        assert_eq!(Rc::strong_count(&text), 1);
    }

    #[test]
    fn a_write_leaves_when_a_register_holds_another_kind() {
        let text: Rc<str> = Rc::from("kept");
        let (ran, _) = put(Value::Str(text.clone()), Value::Nat(1), Value::Int(9));
        assert!(!ran);
        assert_eq!(Rc::strong_count(&text), 1);
        for (index, value) in [
            (Value::Int(-1), Value::Int(9)),
            (Value::Nat(1), Value::Nat(9)),
            (Value::Nat(1), Value::Str(text.clone())),
            (Value::Str(text.clone()), Value::Int(9)),
        ] {
            let (ran, got) = put(three(), index, value);
            assert!(!ran);
            assert_eq!(ints(&got), [1, 2, 3]);
        }
        assert_eq!(Rc::strong_count(&text), 1);
    }

    #[test]
    fn an_element_is_read_from_a_vector_others_hold_too() {
        let vector = three();
        for (index, want) in [(0, 1), (1, 2), (2, 3)] {
            let (ran, got) = at(vector.clone(), Value::Nat(index), UNSET);
            assert!(ran);
            assert!(matches!(got, Value::Int(got) if got == want));
        }
        assert_eq!(ints(&vector), [1, 2, 3]);
    }

    #[test]
    fn a_read_leaves_what_it_cannot_do_to_the_interpreter() {
        for index in [3, 1 << 63, u64::MAX] {
            let (ran, got) = at(three(), Value::Nat(index), UNSET);
            assert!(!ran, "index {index}");
            assert!(matches!(got, Value::Bool(false)));
        }
        let (ran, _) = at(Value::agg(Vec::new()), Value::Nat(0), UNSET);
        assert!(!ran);
        // An element of another kind than the register's, and one with
        // a reference count.
        let text: Rc<str> = Rc::from("kept");
        for element in [Value::Nat(2), Value::F64(2.0), Value::Str(text.clone())] {
            let (ran, got) = at(Value::agg(vec![element]), Value::Nat(0), UNSET);
            assert!(!ran);
            assert!(matches!(got, Value::Bool(false)));
        }
        assert_eq!(Rc::strong_count(&text), 1);
        // A register that holds a reference is not written over.
        let (ran, got) = at(three(), Value::Nat(1), Value::Str(text.clone()));
        assert!(!ran);
        assert!(matches!(got, Value::Str(_)));
        assert_eq!(Rc::strong_count(&text), 2);
        // No vector, and an index of another kind.
        let (ran, _) = at(Value::Str(text.clone()), Value::Nat(0), UNSET);
        assert!(!ran);
        let (ran, _) = at(three(), Value::Int(-1), UNSET);
        assert!(!ran);
    }

    #[test]
    fn the_length_of_a_vector_is_read_and_of_a_text_is_not() {
        let src = "def size (v : Vec Int ?) : Nat := v.len\ndef main : Nat := size [1, 2, 3]\n";
        let pick = |ins: &Ins| match ins {
            Ins::Len(d, a) => Some(vec![*a, *d]),
            _ => None,
        };
        for (vector, want) in [(three(), 3), (Value::agg(Vec::new()), 0)] {
            let (ran, after) = one(src, "size", pick, vec![vector.clone(), UNSET]);
            assert!(ran);
            assert!(matches!(after[1], Value::Nat(got) if got == want));
        }
        let text: Rc<str> = Rc::from("kept");
        let (ran, after) = one(src, "size", pick, vec![Value::Str(text.clone()), UNSET]);
        assert!(!ran);
        assert!(matches!(after[1], Value::Bool(false)));
        let held = vec![three(), Value::Str(text.clone())];
        let (ran, after) = one(src, "size", pick, held);
        assert!(!ran);
        assert!(matches!(after[1], Value::Str(_)));
    }
    #[test]
    fn a_read_into_the_register_of_its_index() {
        let (module, mut prog, _) = built(AT);
        let func = named(&module, "at");
        let code = &mut prog.fns[func as usize];
        let found = code
            .ins
            .iter()
            .position(|ins| matches!(ins, Ins::Index(..)));
        let pc = found.expect("the read");
        let Ins::Index(_, a, i) = code.ins[pc] else {
            unreachable!()
        };
        // The same read with its result in the register of the index,
        // which the compiler does not write but the template allows.
        code.ins[pc] = Ins::Index(i, a, i);
        let jit = Jit::compile(&prog, &module).expect("memory for code");
        let mut frame = vec![UNSET; prog.fns[func as usize].nregs as usize];
        frame[a as usize] = Value::agg(vec![Value::Nat(7), Value::Nat(0), Value::Nat(5)]);
        frame[i as usize] = Value::Nat(2);
        let stop = jit.run(&prog, func, pc as u32, &mut frame, 0, &mut []);
        assert!(matches!(stop, Stop::At(at) if at as usize == pc + 1));
        assert!(matches!(frame[i as usize], Value::Nat(5)));
    }

    const PART: &str = "type Pt := {x : Int, y : Int}\n\
                        def part (p : Pt) : Int := p.y\n\
                        def main : Int := part {x := 1, y := 2}\n";

    /// The read of `part`, on what `p` holds.
    fn part(p: Value) -> (bool, Vec<Value>) {
        let pick = |ins: &Ins| match ins {
            Ins::Get(d, a, 1) => Some(vec![*a, *d]),
            _ => None,
        };
        one(PART, "part", pick, vec![p])
    }

    #[test]
    fn a_part_of_a_record_is_read() {
        let (ran, after) = part(Value::agg(vec![Value::Int(1), Value::Int(2)]));
        assert!(ran);
        assert!(matches!(after[1], Value::Int(2)));
        // And when something else holds the record too.
        let held = Value::agg(vec![Value::Int(1), Value::Int(-7)]);
        let (ran, after) = part(held.clone());
        assert!(ran);
        assert!(matches!(after[1], Value::Int(-7)));
        assert_eq!(ints(&held), [1, -7]);
    }

    #[test]
    fn a_part_is_not_read_where_there_is_none_or_another_kind() {
        // One part where two are read, none at all, a part of another
        // kind, and a value that is no record: all left alone.
        let short = Value::agg(vec![Value::Int(1)]);
        let wrong = Value::agg(vec![Value::Int(1), Value::Nat(2)]);
        let held = Value::agg(vec![Value::Int(1), three()]);
        for p in [short, Value::agg(vec![]), wrong, held, Value::Int(3)] {
            let (ran, after) = part(p);
            assert!(!ran);
            assert!(matches!(after[1], Value::Bool(false)));
        }
    }

    const MADE: &str = "type Pt := {x : Int, y : Int}\n\
                        def mk (a : Int) : Pt := {x := a, y := a + 1}\n\
                        def main : Int := (mk 3).y\n";

    const SAME: &str = "def same (v : Vec Int ?) : Vec Int ? := v\n\
                        def main : Vec Int ? := same [1, 2, 3]\n";

    #[test]
    fn records_and_vectors_go_through_calls_and_returns_in_machine_code() {
        let (_, stop, room, _) = started_with(MADE, 4096, 64);
        assert!(matches!(stop, Stop::Returned(Value::Int(4))));
        assert!(unset(&room));
        let (_, stop, room, _) = started_with(PART, 4096, 64);
        assert!(matches!(stop, Stop::Returned(Value::Int(2))));
        assert!(unset(&room));
        let (_, stop, room, _) = started_with(SAME, 4096, 64);
        let Stop::Returned(got) = stop else {
            panic!("the vector is not returned");
        };
        assert_eq!(ints(&got), [1, 2, 3]);
        assert!(unset(&room));
    }

    #[test]
    fn a_call_that_carries_a_record_stops_where_there_is_no_room() {
        // No calls left, and no registers after the frame: the call is
        // left to the interpreter, and nothing is written.
        for (spare, calls) in [(4096, 0), (0, 64)] {
            let (prog, stop, room, _) = started_with(MADE, spare, calls);
            let Stop::At(pc) = stop else {
                panic!("the call ran with {spare} registers and {calls} calls");
            };
            let main = prog.fns.iter().position(|f| f.name == "main").unwrap();
            assert!(matches!(prog.fns[main].ins[pc as usize], Ins::Call(..)));
            assert!(room
                .iter()
                .skip(prog.fns[main].nregs as usize)
                .all(|v| { matches!(v, Value::Bool(false)) }));
        }
    }

    /// The first instruction of `name` that `pick` takes.
    fn found(prog: &Program, func: u32, pick: impl Fn(&Ins) -> bool) -> u32 {
        let ins = &prog.fns[func as usize].ins;
        ins.iter().position(pick).expect("the instruction") as u32
    }

    #[test]
    fn the_step_helper_refuses_what_it_is_not_given_whole() {
        let (module, prog, _) = built(AT);
        let at = named(&module, "at");
        let code = &prog.fns[at as usize];
        let nregs = code.nregs as usize;
        let pc = found(&prog, at, |ins| matches!(ins, Ins::Index(..)));
        let Ins::Index(d, a, i) = code.ins[pc as usize] else {
            unreachable!()
        };
        let frame = || {
            let mut frame = vec![UNSET; nregs];
            frame[a as usize] = three();
            frame[i as usize] = Value::Nat(1);
            frame
        };
        // It runs the read.
        let mut room = frame();
        assert!(step(&prog, &mut room, at, pc));
        assert!(matches!(room[d as usize], Value::Int(2)));
        // No such function, no such instruction, a frame too short.
        assert!(!step(&prog, &mut frame(), prog.fns.len() as u32, pc));
        assert!(!step(&prog, &mut frame(), at, code.ins.len() as u32));
        assert!(!step(&prog, &mut frame()[..nregs - 1], at, pc));
        // A fault leaves every register as it was.
        let mut room = frame();
        room[i as usize] = Value::Nat(3);
        assert!(!step(&prog, &mut room, at, pc));
        assert!(matches!(room[d as usize], Value::Bool(false)));
        assert_eq!(ints(&room[a as usize]), [1, 2, 3]);
        // An instruction that is not one of the helper's.
        let (module, prog, _) = built(FIB);
        let fib = named(&module, "fib");
        let pc = found(&prog, fib, |ins| matches!(ins, Ins::JumpIf(..)));
        let mut room = vec![Value::Int(1); prog.fns[fib as usize].nregs as usize];
        assert!(!step(&prog, &mut room, fib, pc));
        assert!(room.iter().all(|v| matches!(v, Value::Int(1))));
    }

    #[test]
    fn the_step_helper_returns_and_drops_what_the_frame_held() {
        let (module, prog, _) = built(PUT);
        let put = named(&module, "put");
        let code = &prog.fns[put as usize];
        let pc = found(&prog, put, |ins| matches!(ins, Ins::Ret(_)));
        let Ins::Ret(r) = code.ins[pc as usize] else {
            unreachable!()
        };
        let text: Rc<str> = Rc::from("kept");
        // One register past the frame, which is not the function's.
        let mut room = vec![Value::Str(text.clone()); code.nregs as usize + 1];
        room[r as usize] = three();
        assert!(step(&prog, &mut room, put, pc));
        assert_eq!(ints(&room[0]), [1, 2, 3]);
        assert!(unset(&room[1..code.nregs as usize]));
        assert!(matches!(room[code.nregs as usize], Value::Str(_)));
        assert_eq!(Rc::strong_count(&text), 2);
    }

    #[test]
    fn the_step_helper_passes_arguments_or_writes_nothing() {
        let (module, prog, _) = built(PUT);
        let (main, put) = (named(&module, "main"), named(&module, "put"));
        let code = &prog.fns[main as usize];
        let into = &prog.fns[put as usize];
        let (nregs, wide) = (code.nregs as usize, into.nregs as usize);
        let pc = found(&prog, main, |ins| matches!(ins, Ins::Call(..)));
        let Ins::Call(d, _, args) = code.ins[pc as usize] else {
            unreachable!()
        };
        let regs = &code.args[args.0 as usize..(args.0 + args.1) as usize];
        let frame = |spare: usize| {
            let mut room = vec![UNSET; nregs + spare];
            room[regs[0] as usize] = three();
            room[regs[1] as usize] = Value::Nat(1);
            room[regs[2] as usize] = Value::Int(9);
            room
        };
        let mut room = frame(wide);
        assert!(step(&prog, &mut room, main, pc));
        let past = &room[nregs..];
        assert_eq!(ints(&past[into.params[0] as usize]), [1, 2, 3]);
        assert!(matches!(past[into.params[1] as usize], Value::Nat(1)));
        assert!(matches!(past[into.params[2] as usize], Value::Int(9)));
        // The caller keeps what it passed.
        assert_eq!(ints(&room[regs[0] as usize]), [1, 2, 3]);
        // One register short of the callee's frame: nothing is written.
        let mut room = frame(wide - 1);
        assert!(!step(&prog, &mut room, main, pc));
        assert!(unset(&room[nregs..]));
        // What the callee gave is moved to the call's register.
        let mut room = frame(wide);
        room[nregs] = Value::Int(5);
        assert!(landed(&prog, &mut room, main, pc));
        assert!(matches!(room[d as usize], Value::Int(5)));
        assert!(matches!(room[nregs], Value::Bool(false)));
        // Not at a call, no register past the frame, no such function.
        assert!(!landed(
            &prog,
            &mut frame(wide),
            main,
            code.ins.len() as u32 - 1
        ));
        assert!(!landed(&prog, &mut frame(0), main, pc));
        assert!(!landed(&prog, &mut frame(wide), prog.fns.len() as u32, pc));
    }

    #[test]
    fn arguments_are_not_passed_to_a_function_that_takes_another_number() {
        let (module, prog, _) = built(PUT);
        let (main, at) = (named(&module, "main"), named(&module, "put"));
        let code = &prog.fns[main as usize];
        let frame = vec![Value::Int(1); code.nregs as usize];
        let mut past = vec![UNSET; prog.fns[at as usize].nregs as usize];
        // Two arguments for three parameters, arguments that are not
        // in the code, a callee that is not in the program.
        assert!(passed(&prog, code, &frame, &mut past, at, (0, 2)).is_none());
        let len = code.args.len() as u32;
        assert!(passed(&prog, code, &frame, &mut past, at, (len, 3)).is_none());
        let none = prog.fns.len() as u32;
        assert!(passed(&prog, code, &frame, &mut past, none, (0, 3)).is_none());
        // An argument register the frame does not have.
        assert!(passed(&prog, code, &frame[..0], &mut past, at, (0, 3)).is_none());
        assert!(unset(&past));
    }

    /// R5 of the specification: how fast machine code is made, with the
    /// steps before it timed apart. An operation is a line of a body in
    /// the canonical text of the IR; an `else` is not counted.
    #[test]
    #[ignore = "a measurement: run with --release --ignored --nocapture"]
    fn the_rate_of_code_generation() {
        use std::fmt::Write as _;
        use std::time::Instant;
        let mut src = String::new();
        for f in 0..4000 {
            let _ = write!(
                src,
                "def f{f} (a : Int) (b : f64) (v : Vec Int ?) : Int :=\n  let mut acc := a\n  \
                 for i in 0..v.len do\n    acc := acc + v[i] * 3 - a / 7\n  \
                 if b < 1.5 then acc + {f} else acc - {f}\n"
            );
        }
        src.push_str("def main : Int := f0 1 2.0 [1, 2]\n");
        let start = Instant::now();
        let parsed = crate::parse::parse(&src).expect("parse");
        let parse = start.elapsed();
        let start = Instant::now();
        let checked = crate::check::check(&parsed).expect("check");
        let check = start.elapsed();
        let start = Instant::now();
        let module = crate::lower::lower(&checked);
        let lower = start.elapsed();
        let start = Instant::now();
        let prog = crate::code::compile(&module).expect("compile");
        let bytecode = start.elapsed();
        let mut best = f64::MAX;
        for _ in 0..5 {
            let start = Instant::now();
            let jit = Jit::compile(&prog, &module).expect("memory for code");
            best = best.min(start.elapsed().as_secs_f64());
            drop(jit);
        }
        let ops: usize = module
            .fns
            .iter()
            .map(|f| {
                let text = f.dump();
                let body = text.lines().filter(|l| l.starts_with("  "));
                body.filter(|l| l.trim() != "else").count()
            })
            .sum();
        let both = bytecode.as_secs_f64() + best;
        println!(
            "{ops} operations: parse {parse:.2?}, check {check:.2?}, lower {lower:.2?}, \
             bytecode {bytecode:.2?}, machine code {:.2} ms (best of 5)",
            best * 1e3
        );
        println!(
            "machine code alone {:.0} operations a second, with bytecode {:.0}",
            ops as f64 / best,
            ops as f64 / both
        );
    }
}
