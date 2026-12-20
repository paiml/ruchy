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
#[cfg(target_arch = "x86_64")]
use crate::code::Prim;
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
        self.seen.retain(|(r, _)| *r != d);
        self.seen.push((d, Some(tag)));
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
        if kind == Kind::Bool {
            if self.kind(b) != Kind::Bool || !matches!(op, BinOp::Eq | BinOp::Ne) {
                return false;
            }
            self.guard(a, Value::TAG_BOOL);
            self.guard(b, Value::TAG_BOOL);
            self.guard_plain(d);
            // movzx eax, byte [a + 8]; cmp al, [b + 8]
            self.val(&[0x0F, 0xB6, 0x87], a);
            self.val(&[0x3A, 0x87], b);
            self.store_cond(d, if op == BinOp::Eq { E } else { NE });
            return true;
        }
        let (Some(tag), true) = (kind.tag(), self.kind(b) == kind) else {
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
            (UnOp::Neg, Kind::F64) => {
                self.guard(a, Value::TAG_F64);
                self.guard_plain(d);
                self.load_float(Kind::F64, a);
                self.compare_float(Kind::F64, None);
                self.exit_if(P);
                // mov rax, [a + 8]; mov rcx, 0x8000_0000_0000_0000; xor rax, rcx
                self.val(&[0x48, 0x8B, 0x87], a);
                self.bytes.extend_from_slice(&[0x48, 0xB9]);
                self.bytes
                    .extend_from_slice(&0x8000_0000_0000_0000u64.to_le_bytes());
                self.bytes.extend_from_slice(&[0x48, 0x31, 0xC8]);
                self.store(d, Value::TAG_F64);
                true
            }
            (UnOp::Neg, Kind::F32) => {
                self.guard(a, Value::TAG_F32);
                self.guard_plain(d);
                self.load_float(Kind::F32, a);
                self.compare_float(Kind::F32, None);
                self.exit_if(P);
                // mov eax, [a + 8]; xor eax, 0x8000_0000
                self.val(&[0x8B, 0x87], a);
                self.bytes.push(0x35);
                self.bytes.extend_from_slice(&0x8000_0000u32.to_le_bytes());
                self.store(d, Value::TAG_F32);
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

    /// Native scalar conversion primitives (`int_to_f64`, `f64_to_f32`, `f32_to_f64`, `nat`).
    fn prim(&mut self, d: Reg, p: Prim, args: Args) -> bool {
        let Some(slice) = self
            .code
            .args
            .get(args.0 as usize..(args.0 as usize + args.1 as usize))
        else {
            return false;
        };
        if let (Prim::Fin, &[a, i]) = (p, slice) {
            let Some(shape) = self.shape else {
                return false;
            };
            self.guard(a, Value::TAG_AGG);
            self.guard(i, Value::TAG_NAT);
            self.guard_plain(d);
            // mov rdx, [a + 8]; mov rax, [i + 8]; cmp rax, [rdx + shape.len]; jae exit
            self.val(&[0x48, 0x8B, 0x97], a);
            self.val(&[0x48, 0x8B, 0x87], i);
            self.bytes.extend_from_slice(&[0x48, 0x3B, 0x42, shape.len]);
            self.exit_if(AE);
            self.store(d, Value::TAG_NAT);
            return true;
        }
        let &[a] = slice else {
            return false;
        };
        match p {
            Prim::Sum if self.kind(d) == Kind::F64 => {
                let Some(shape) = self.shape else {
                    return false;
                };
                self.guard(a, Value::TAG_AGG);
                self.guard_plain(d);
                // mov rdx, [a + 8]; mov rcx, [rdx + shape.len]; mov rdx, [rdx + shape.ptr]
                self.val(&[0x48, 0x8B, 0x97], a);
                self.bytes.extend_from_slice(&[0x48, 0x8B, 0x4A, shape.len]);
                self.bytes.extend_from_slice(&[0x48, 0x8B, 0x52, shape.ptr]);
                // xorpd xmm0, xmm0; test rcx, rcx; jz done
                self.bytes.extend_from_slice(&[0x66, 0x0F, 0x57, 0xC0]);
                self.bytes.extend_from_slice(&[0x48, 0x85, 0xC9]);
                self.bytes.extend_from_slice(&[0x74, 0x00]);
                let jz_done_patch = self.bytes.len() - 1;
                let loop_top = self.bytes.len();
                // cmp qword [rdx], TAG_F64; jne exit
                self.bytes
                    .extend_from_slice(&[0x48, 0x83, 0x3A, Value::TAG_F64]);
                self.exit_if(NE);
                // addsd xmm0, [rdx + 8]; add rdx, SLOT; sub rcx, 1; jnz loop_top
                self.bytes
                    .extend_from_slice(&[0xF2, 0x0F, 0x58, 0x42, 0x08]);
                self.bytes
                    .extend_from_slice(&[0x48, 0x83, 0xC2, SLOT as u8]);
                self.bytes.extend_from_slice(&[0x48, 0x83, 0xE9, 0x01]);
                let back = (loop_top as isize) - ((self.bytes.len() + 2) as isize);
                self.bytes.extend_from_slice(&[0x75, back as i8 as u8]);
                let done_disp = self.bytes.len() - (jz_done_patch + 1);
                self.bytes[jz_done_patch] = done_disp as u8;
                // Canonical NaN guard + store f64
                self.compare_float(Kind::F64, None);
                self.exit_if(P);
                self.val(&[0xF2, 0x0F, 0x11, 0x87], d);
                self.set_tag(d, Value::TAG_F64);
                true
            }
            Prim::IntToF64 => {
                self.guard(a, Value::TAG_INT);
                self.guard_plain(d);
                // cvtsi2sd xmm0, qword [rdi + a*24 + 8]
                self.val(&[0xF2, 0x48, 0x0F, 0x2A, 0x87], a);
                // movsd [rdi + d*24 + 8], xmm0
                self.val(&[0xF2, 0x0F, 0x11, 0x87], d);
                self.set_tag(d, Value::TAG_F64);
                true
            }
            Prim::F64ToF32 => {
                self.guard(a, Value::TAG_F64);
                self.guard_plain(d);
                self.load_float(Kind::F64, a);
                self.compare_float(Kind::F64, None);
                self.exit_if(P);
                // cvtsd2ss xmm0, xmm0
                self.bytes.extend_from_slice(&[0xF2, 0x0F, 0x5A, 0xC0]);
                // movss [rdi + d*24 + 8], xmm0
                self.val(&[0xF3, 0x0F, 0x11, 0x87], d);
                self.set_tag(d, Value::TAG_F32);
                true
            }
            Prim::F32ToF64 => {
                self.guard(a, Value::TAG_F32);
                self.guard_plain(d);
                self.load_float(Kind::F32, a);
                self.compare_float(Kind::F32, None);
                self.exit_if(P);
                // cvtss2sd xmm0, xmm0
                self.bytes.extend_from_slice(&[0xF3, 0x0F, 0x5A, 0xC0]);
                // movsd [rdi + d*24 + 8], xmm0
                self.val(&[0xF2, 0x0F, 0x11, 0x87], d);
                self.set_tag(d, Value::TAG_F64);
                true
            }
            Prim::Nat => {
                self.guard(a, Value::TAG_NAT);
                self.guard_plain(d);
                self.val(&[0x48, 0x8B, 0x87], a);
                self.store(d, Value::TAG_NAT);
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
        if d == a {
            return true;
        }
        let Some(tag) = self.kind(a).tag() else {
            let Some(shape) = self.shape else {
                return false;
            };
            self.seen.clear();
            // mov rax, [a + 0]
            self.tag(&[0x48, 0x8B, 0x87], a);
            // cmp rax, TAG_AGG; je rel32 agg_path
            self.bytes
                .extend_from_slice(&[0x48, 0x83, 0xF8, Value::TAG_AGG]);
            self.bytes
                .extend_from_slice(&[0x0F, 0x84, 0x00, 0x00, 0x00, 0x00]);
            let je_agg_patch = self.bytes.len() - 4;
            // cmp rax, TAG_VARIANT; jne exit
            self.bytes
                .extend_from_slice(&[0x48, 0x83, 0xF8, Value::TAG_VARIANT]);
            self.exit_if(NE);
            // Variant path: check a's strong != usize::MAX before touching d
            self.mem(&[0x48, 0x8B, 0x97], a, 16);
            self.bytes
                .extend_from_slice(&[0x48, 0x8B, 0x4A, shape.strong]);
            self.bytes.extend_from_slice(&[0x48, 0x83, 0xC1, 0x01]);
            self.exit_if(E);
            // Release d (either plain or shared TAG_AGG with strong > 1); deopts cleanly before mutating a
            self.release_shared_agg_or_plain(d, shape);
            // Commit a.strong += 1
            self.mem(&[0x48, 0x8B, 0x97], a, 16);
            self.bytes
                .extend_from_slice(&[0x48, 0x8B, 0x4A, shape.strong]);
            self.bytes.extend_from_slice(&[0x48, 0x83, 0xC1, 0x01]);
            self.bytes
                .extend_from_slice(&[0x48, 0x89, 0x4A, shape.strong]);
            // Copy vtag ([a + 8] -> [d + 8]), AggRc ptr (rdx -> [d + 16]), tag = TAG_VARIANT
            self.val(&[0x48, 0x8B, 0x87], a);
            self.val(&[0x48, 0x89, 0x87], d);
            self.mem(&[0x48, 0x89, 0x97], d, 16);
            self.tag(&[0x48, 0xC7, 0x87], d);
            self.bytes
                .extend_from_slice(&u32::from(Value::TAG_VARIANT).to_le_bytes());
            // jmp rel32 done
            self.bytes
                .extend_from_slice(&[0xE9, 0x00, 0x00, 0x00, 0x00]);
            let jmp_done_patch = self.bytes.len() - 4;
            // agg_path:
            let agg_disp = (self.bytes.len() - (je_agg_patch + 4)) as i32;
            self.bytes[je_agg_patch..je_agg_patch + 4].copy_from_slice(&agg_disp.to_le_bytes());
            // Check a's strong != usize::MAX before touching d
            self.val(&[0x48, 0x8B, 0x87], a);
            self.bytes
                .extend_from_slice(&[0x48, 0x8B, 0x48, shape.strong]);
            self.bytes.extend_from_slice(&[0x48, 0x83, 0xC1, 0x01]);
            self.exit_if(E);
            // Release d (either plain or shared TAG_AGG with strong > 1); deopts cleanly before mutating a
            self.release_shared_agg_or_plain(d, shape);
            // Commit a.strong += 1
            self.val(&[0x48, 0x8B, 0x87], a);
            self.bytes
                .extend_from_slice(&[0x48, 0x8B, 0x48, shape.strong]);
            self.bytes.extend_from_slice(&[0x48, 0x83, 0xC1, 0x01]);
            self.bytes
                .extend_from_slice(&[0x48, 0x89, 0x48, shape.strong]);
            self.val(&[0x48, 0x89, 0x87], d);
            self.tag(&[0x48, 0xC7, 0x87], d);
            self.bytes
                .extend_from_slice(&u32::from(Value::TAG_AGG).to_le_bytes());
            // done:
            let done_disp = (self.bytes.len() - (jmp_done_patch + 4)) as i32;
            self.bytes[jmp_done_patch..jmp_done_patch + 4]
                .copy_from_slice(&done_disp.to_le_bytes());
            self.seen.clear();
            return true;
        };
        self.guard(a, tag);
        if let Some(shape) = self.shape {
            self.release_shared_agg_or_plain(d, shape);
        } else {
            self.guard_plain(d);
        }
        self.val(&[0x48, 0x8B, 0x87], a);
        self.store(d, tag);
        true
    }

    /// Ensures register `d` can be overwritten without calling Rust `Drop`:
    /// either `[d] <= LAST_PLAIN`, or `[d] == TAG_AGG` with `strong > 1` (decremented inline).
    fn release_shared_agg_or_plain(&mut self, d: Reg, shape: exe::Shape) {
        if self
            .seen
            .iter()
            .any(|(r, t)| *r == d && t.is_some_and(|t| t <= LAST_PLAIN))
        {
            return;
        }
        self.seen.clear();
        // mov rax, [d + 0]; cmp rax, LAST_PLAIN; jbe rel32 done
        self.tag(&[0x48, 0x8B, 0x87], d);
        self.bytes
            .extend_from_slice(&[0x48, 0x83, 0xF8, LAST_PLAIN]);
        self.bytes
            .extend_from_slice(&[0x0F, 0x86, 0x00, 0x00, 0x00, 0x00]);
        let jbe_done = self.bytes.len() - 4;
        // cmp rax, TAG_AGG; je agg_ptr
        self.bytes
            .extend_from_slice(&[0x48, 0x83, 0xF8, Value::TAG_AGG]);
        self.bytes.extend_from_slice(&[0x74, 0x00]);
        let je_agg = self.bytes.len() - 1;
        // cmp rax, TAG_VARIANT; jne exit
        self.bytes
            .extend_from_slice(&[0x48, 0x83, 0xF8, Value::TAG_VARIANT]);
        self.exit_if(NE);
        // Variant: mov rdx, [d + 16]; jmp dec_strong
        self.mem(&[0x48, 0x8B, 0x97], d, 16);
        self.bytes.extend_from_slice(&[0xEB, 0x00]);
        let jmp_dec = self.bytes.len() - 1;
        // agg_ptr: mov rdx, [d + 8]
        let agg_disp = self.bytes.len() - (je_agg + 1);
        self.bytes[je_agg] = agg_disp as u8;
        self.val(&[0x48, 0x8B, 0x97], d);
        // dec_strong: mov rcx, [rdx + shape.strong]; cmp rcx, 1; jbe exit; sub rcx, 1; mov [rdx + shape.strong], rcx
        let dec_disp = self.bytes.len() - (jmp_dec + 1);
        self.bytes[jmp_dec] = dec_disp as u8;
        self.bytes
            .extend_from_slice(&[0x48, 0x8B, 0x4A, shape.strong]);
        self.bytes.extend_from_slice(&[0x48, 0x83, 0xF9, 0x01]);
        self.exit_if(BE);
        self.bytes.extend_from_slice(&[0x48, 0x83, 0xE9, 0x01]);
        self.bytes
            .extend_from_slice(&[0x48, 0x89, 0x4A, shape.strong]);
        // done:
        let done_disp = (self.bytes.len() - (jbe_done + 4)) as i32;
        self.bytes[jbe_done..jbe_done + 4].copy_from_slice(&done_disp.to_le_bytes());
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
            Ins::SetField(d, a, k, v) => self.set_field(d, a, k, v),
            Ins::Len(d, a) => self.len(d, a),
            Ins::Get(d, a, k) => self.get(d, a, k),
            Ins::IsVariant(d, a, v) => self.is_variant(d, a, v),
            Ins::Payload(d, a, v, k) => self.payload(d, a, v, k),
            Ins::Prim(d, p, args) => self.prim(d, p, args),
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
    /// Increments `strong` on the `*const AggInner` currently in `rax`, exiting on overflow.
    fn inc_agg_strong_rax(&mut self, shape: exe::Shape) {
        self.bytes
            .extend_from_slice(&[0x48, 0x8B, 0x48, shape.strong]);
        self.bytes.extend_from_slice(&[0x48, 0x83, 0xC1, 0x01]);
        self.exit_if(E);
        self.bytes
            .extend_from_slice(&[0x48, 0x89, 0x48, shape.strong]);
    }

    /// Reads a `Value::TAG_AGG` or `Value::TAG_VARIANT` from `[rdx]` into register `d`
    /// (which may be plain or hold a shared `Value::TAG_AGG` with `strong > 1`),
    /// atomically checking source overflow and releasing `d` before committing.
    fn read_other_from_rdx(&mut self, shape: exe::Shape, d: Reg) {
        self.seen.clear();
        // Save source slot pointer in r10 (mov r10, rdx)
        self.bytes.extend_from_slice(&[0x49, 0x89, 0xD2]);
        // mov rax, [r10]
        self.bytes.extend_from_slice(&[0x49, 0x8B, 0x02]);
        // cmp rax, TAG_AGG; je rel32 agg_path
        self.bytes
            .extend_from_slice(&[0x48, 0x83, 0xF8, Value::TAG_AGG]);
        self.bytes
            .extend_from_slice(&[0x0F, 0x84, 0x00, 0x00, 0x00, 0x00]);
        let je_agg = self.bytes.len() - 4;
        // cmp rax, TAG_VARIANT; jne exit
        self.bytes
            .extend_from_slice(&[0x48, 0x83, 0xF8, Value::TAG_VARIANT]);
        self.exit_if(NE);
        // Variant: check source strong != usize::MAX before touching d
        self.bytes.extend_from_slice(&[0x49, 0x8B, 0x42, 0x10]);
        self.bytes
            .extend_from_slice(&[0x48, 0x8B, 0x48, shape.strong]);
        self.bytes.extend_from_slice(&[0x48, 0x83, 0xC1, 0x01]);
        self.exit_if(E);
        // Release d (plain or shared TAG_AGG); deopts cleanly before mutating source
        self.release_shared_agg_or_plain(d, shape);
        // Commit source strong += 1 and store Variant into d
        self.bytes.extend_from_slice(&[0x49, 0x8B, 0x42, 0x10]);
        self.bytes
            .extend_from_slice(&[0x48, 0x8B, 0x48, shape.strong]);
        self.bytes.extend_from_slice(&[0x48, 0x83, 0xC1, 0x01]);
        self.bytes
            .extend_from_slice(&[0x48, 0x89, 0x48, shape.strong]);
        self.bytes.extend_from_slice(&[0x49, 0x8B, 0x4A, 0x08]);
        self.val(&[0x48, 0x89, 0x8F], d);
        self.mem(&[0x48, 0x89, 0x87], d, 16);
        self.tag(&[0x48, 0xC7, 0x87], d);
        self.bytes
            .extend_from_slice(&u32::from(Value::TAG_VARIANT).to_le_bytes());
        self.bytes
            .extend_from_slice(&[0xE9, 0x00, 0x00, 0x00, 0x00]);
        let jmp_done = self.bytes.len() - 4;
        // agg_path:
        let agg_disp = (self.bytes.len() - (je_agg + 4)) as i32;
        self.bytes[je_agg..je_agg + 4].copy_from_slice(&agg_disp.to_le_bytes());
        // Check source strong != usize::MAX before touching d
        self.bytes.extend_from_slice(&[0x49, 0x8B, 0x42, 0x08]);
        self.bytes
            .extend_from_slice(&[0x48, 0x8B, 0x48, shape.strong]);
        self.bytes.extend_from_slice(&[0x48, 0x83, 0xC1, 0x01]);
        self.exit_if(E);
        // Release d (plain or shared TAG_AGG); deopts cleanly before mutating source
        self.release_shared_agg_or_plain(d, shape);
        // Commit source strong += 1 and store Agg into d
        self.bytes.extend_from_slice(&[0x49, 0x8B, 0x42, 0x08]);
        self.bytes
            .extend_from_slice(&[0x48, 0x8B, 0x48, shape.strong]);
        self.bytes.extend_from_slice(&[0x48, 0x83, 0xC1, 0x01]);
        self.bytes
            .extend_from_slice(&[0x48, 0x89, 0x48, shape.strong]);
        self.val(&[0x48, 0x89, 0x87], d);
        self.tag(&[0x48, 0xC7, 0x87], d);
        self.bytes
            .extend_from_slice(&u32::from(Value::TAG_AGG).to_le_bytes());
        // done:
        let done_disp = (self.bytes.len() - (jmp_done + 4)) as i32;
        self.bytes[jmp_done..jmp_done + 4].copy_from_slice(&done_disp.to_le_bytes());
        self.seen.clear();
    }

    fn index(&mut self, d: Reg, a: Reg, i: Reg) -> bool {
        let (Some(shape), true) = (self.shape, d != a) else {
            return false;
        };
        if !self.element(shape, a, i, false) {
            return false;
        }
        if let Some(tag) = self.kind(d).tag() {
            self.guard_plain(d);
            // cmp qword [rdx + rax * 8], tag
            self.bytes.extend_from_slice(&[0x48, 0x83, 0x3C, 0xC2, tag]);
            self.exit_if(NE);
            // mov rax, [rdx + rax * 8 + 8]
            self.bytes
                .extend_from_slice(&[0x48, 0x8B, 0x44, 0xC2, 0x08]);
            self.store(d, tag);
        } else {
            // lea rdx, [rdx + rax * 8]
            self.bytes.extend_from_slice(&[0x48, 0x8D, 0x14, 0xC2]);
            self.read_other_from_rdx(shape, d);
        }
        true
    }

    /// The element at the index in `i` of the vector in `a` becomes the
    /// value of `v`, in place: only when the vector goes back to the
    /// register it came from.
    /// Writes a `Value::TAG_AGG` or `Value::TAG_VARIANT` from register `v` into the
    /// plain destination slot at `[rdx]`, incrementing `v`'s `AggRc` strong count inline.
    fn write_other_to_rdx(&mut self, shape: exe::Shape, v: Reg) {
        self.seen.clear();
        // Check [rdx] <= LAST_PLAIN
        self.bytes
            .extend_from_slice(&[0x48, 0x83, 0x3A, LAST_PLAIN]);
        self.exit_if(A);
        // mov rax, [v + 0]
        self.tag(&[0x48, 0x8B, 0x87], v);
        // cmp rax, TAG_AGG; je agg_path
        self.bytes
            .extend_from_slice(&[0x48, 0x83, 0xF8, Value::TAG_AGG]);
        self.bytes.extend_from_slice(&[0x74, 0x00]);
        let je_agg = self.bytes.len() - 1;
        // cmp rax, TAG_VARIANT; jne exit
        self.bytes
            .extend_from_slice(&[0x48, 0x83, 0xF8, Value::TAG_VARIANT]);
        self.exit_if(NE);
        // Variant: mov rax, [v + 16]; inc strong; copy vtag [v + 8] -> [rdx + 8], ptr -> [rdx + 16], tag -> [rdx]
        self.mem(&[0x48, 0x8B, 0x87], v, 16);
        self.inc_agg_strong_rax(shape);
        self.val(&[0x48, 0x8B, 0x8F], v);
        self.bytes.extend_from_slice(&[0x48, 0x89, 0x4A, 0x08]);
        self.bytes.extend_from_slice(&[0x48, 0x89, 0x42, 0x10]);
        self.bytes.extend_from_slice(&[0x48, 0xC7, 0x02]);
        self.bytes
            .extend_from_slice(&u32::from(Value::TAG_VARIANT).to_le_bytes());
        self.bytes.extend_from_slice(&[0xEB, 0x00]);
        let jmp_done = self.bytes.len() - 1;
        // agg_path:
        let agg_disp = self.bytes.len() - (je_agg + 1);
        self.bytes[je_agg] = agg_disp as u8;
        // mov rax, [v + 8]; inc strong; store into [rdx + 8], tag -> [rdx]
        self.val(&[0x48, 0x8B, 0x87], v);
        self.inc_agg_strong_rax(shape);
        self.bytes.extend_from_slice(&[0x48, 0x89, 0x42, 0x08]);
        self.bytes.extend_from_slice(&[0x48, 0xC7, 0x02]);
        self.bytes
            .extend_from_slice(&u32::from(Value::TAG_AGG).to_le_bytes());
        // done:
        let done_disp = self.bytes.len() - (jmp_done + 1);
        self.bytes[jmp_done] = done_disp as u8;
        self.seen.clear();
    }

    fn set_index(&mut self, d: Reg, a: Reg, i: Reg, v: Reg) -> bool {
        let (Some(shape), true) = (self.shape, d == a) else {
            return false;
        };
        if let Some(tag) = self.kind(v).tag() {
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
        } else {
            if !self.element(shape, a, i, true) {
                return false;
            }
            // lea rdx, [rdx + rax * 8]
            self.bytes.extend_from_slice(&[0x48, 0x8D, 0x14, 0xC2]);
            self.write_other_to_rdx(shape, v);
        }
        true
    }

    /// Native in-place COW `Ins::SetField(d, a, k, v)` when uniquely owned (`strong == 1 && weak == 1`).
    fn set_field(&mut self, d: Reg, a: Reg, k: u32, v: Reg) -> bool {
        let (Some(shape), true) = (self.shape, d == a) else {
            return false;
        };
        let Some(part) = k.checked_mul(SLOT as u32).filter(|p| *p < 1 << 30) else {
            return false;
        };
        let v_tag = self.kind(v).tag();
        if let Some(tag) = v_tag {
            self.guard(v, tag);
        }
        self.guard(a, Value::TAG_AGG);
        // mov rdx, [a + 8]
        self.val(&[0x48, 0x8B, 0x97], a);
        for count in [shape.strong, shape.weak] {
            // cmp qword [rdx + count], 1; jne exit
            self.bytes
                .extend_from_slice(&[0x48, 0x83, 0x7A, count, 0x01]);
            self.exit_if(NE);
        }
        // cmp qword [rdx + len], k; jbe exit
        self.bytes.extend_from_slice(&[0x48, 0x81, 0x7A, shape.len]);
        self.bytes.extend_from_slice(&k.to_le_bytes());
        self.exit_if(BE);
        // mov rdx, [rdx + ptr]
        self.bytes.extend_from_slice(&[0x48, 0x8B, 0x52, shape.ptr]);
        if let Some(tag) = v_tag {
            // cmp qword [rdx + part], LAST_PLAIN; ja exit
            self.bytes.extend_from_slice(&[0x48, 0x83, 0xBA]);
            self.bytes.extend_from_slice(&part.to_le_bytes());
            self.bytes.push(LAST_PLAIN);
            self.exit_if(A);
            // mov rcx, [v + 8]; mov [rdx + part + 8], rcx
            self.val(&[0x48, 0x8B, 0x8F], v);
            self.bytes.extend_from_slice(&[0x48, 0x89, 0x8A]);
            self.bytes.extend_from_slice(&(part + 8).to_le_bytes());
            // mov qword [rdx + part], tag
            self.bytes.extend_from_slice(&[0x48, 0xC7, 0x82]);
            self.bytes.extend_from_slice(&part.to_le_bytes());
            self.bytes.extend_from_slice(&u32::from(tag).to_le_bytes());
        } else {
            if part > 0 {
                self.bytes.extend_from_slice(&[0x48, 0x81, 0xC2]);
                self.bytes.extend_from_slice(&part.to_le_bytes());
            }
            self.write_other_to_rdx(shape, v);
        }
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
        let (Some(shape), true) = (self.shape, d != a) else {
            return false;
        };
        let (tag, is_agg) = match self.kind(d).tag() {
            Some(t) => (t, false),
            None => (Value::TAG_AGG, true),
        };
        // Where the part is from the first: three words each.
        let Some(part) = k.checked_mul(SLOT as u32).filter(|p| *p < 1 << 30) else {
            return false;
        };
        self.guard(a, Value::TAG_AGG);
        if !is_agg {
            self.guard_plain(d);
        }
        // mov rdx, [a + 8]; cmp qword [rdx + len], k: leaves when the
        // value has `k` parts or fewer.
        self.val(&[0x48, 0x8B, 0x97], a);
        self.bytes.extend_from_slice(&[0x48, 0x81, 0x7A, shape.len]);
        self.bytes.extend_from_slice(&k.to_le_bytes());
        self.exit_if(BE);
        // mov rdx, [rdx + ptr]
        self.bytes.extend_from_slice(&[0x48, 0x8B, 0x52, shape.ptr]);
        if !is_agg {
            self.bytes.extend_from_slice(&[0x48, 0x83, 0xBA]);
            self.bytes.extend_from_slice(&part.to_le_bytes());
            self.bytes.push(tag);
            self.exit_if(NE);
            self.bytes.extend_from_slice(&[0x48, 0x8B, 0x82]);
            self.bytes.extend_from_slice(&(part + 8).to_le_bytes());
            self.store(d, tag);
        } else {
            if part > 0 {
                // add rdx, part
                self.bytes.extend_from_slice(&[0x48, 0x81, 0xC2]);
                self.bytes.extend_from_slice(&part.to_le_bytes());
            }
            self.read_other_from_rdx(shape, d);
        }
        true
    }

    /// Native `Ins::IsVariant(d, a, want)` on `#[repr(C, u64)] Value::Variant`.
    fn is_variant(&mut self, d: Reg, a: Reg, want: u32) -> bool {
        if self.kind(d) != Kind::Bool || d == a {
            return false;
        }
        self.guard(a, Value::TAG_VARIANT);
        self.guard_plain(d);
        // mov eax, [rdi + a*24 + 8] (u32 variant index zero-extended to rax)
        self.val(&[0x8B, 0x87], a);
        // cmp eax, want; sete al; movzx eax, al
        self.bytes.push(0x3D);
        self.bytes.extend_from_slice(&want.to_le_bytes());
        self.bytes
            .extend_from_slice(&[0x0F, 0x94, 0xC0, 0x0F, 0xB6, 0xC0]);
        self.store(d, Value::TAG_BOOL);
        true
    }

    /// Native `Ins::Payload(d, a, want, k)` on `#[repr(C, u64)] Value::Variant`.
    fn payload(&mut self, d: Reg, a: Reg, want: u32, k: u32) -> bool {
        let (Some(shape), true) = (self.shape, d != a) else {
            return false;
        };
        let (tag, is_agg) = match self.kind(d).tag() {
            Some(t) => (t, false),
            None => (Value::TAG_AGG, true),
        };
        let Some(part) = k.checked_mul(SLOT as u32).filter(|p| *p < 1 << 30) else {
            return false;
        };
        self.guard(a, Value::TAG_VARIANT);
        if !is_agg {
            self.guard_plain(d);
        }
        // mov eax, [rdi + a*24 + 8]; cmp eax, want; jne exit
        self.val(&[0x8B, 0x87], a);
        self.bytes.push(0x3D);
        self.bytes.extend_from_slice(&want.to_le_bytes());
        self.exit_if(NE);
        // mov rdx, [rdi + a*24 + 16] (AggRc -> *const AggInner)
        let off16 = (a as usize * SLOT + 16) as u32;
        self.bytes.extend_from_slice(&[0x48, 0x8B, 0x97]);
        self.bytes.extend_from_slice(&off16.to_le_bytes());
        // cmp qword [rdx + shape.len], k; jbe exit
        self.bytes.extend_from_slice(&[0x48, 0x81, 0x7A, shape.len]);
        self.bytes.extend_from_slice(&k.to_le_bytes());
        self.exit_if(BE);
        // mov rdx, [rdx + shape.ptr]
        self.bytes.extend_from_slice(&[0x48, 0x8B, 0x52, shape.ptr]);
        if !is_agg {
            self.bytes.extend_from_slice(&[0x48, 0x83, 0xBA]);
            self.bytes.extend_from_slice(&part.to_le_bytes());
            self.bytes.push(tag);
            self.exit_if(NE);
            self.bytes.extend_from_slice(&[0x48, 0x8B, 0x82]);
            self.bytes.extend_from_slice(&(part + 8).to_le_bytes());
            self.store(d, tag);
        } else {
            if part > 0 {
                // add rdx, part
                self.bytes.extend_from_slice(&[0x48, 0x81, 0xC2]);
                self.bytes.extend_from_slice(&part.to_le_bytes());
            }
            self.read_other_from_rdx(shape, d);
        }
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
        let mut jump_targets = std::collections::HashSet::new();
        for ins in &self.code.ins {
            if let Ins::Jump(t)
            | Ins::JumpIf(_, _, t)
            | Ins::ForTest(_, _, t)
            | Ins::ForNext(_, t) = *ins
            {
                jump_targets.insert(t as usize);
            }
        }
        let mut at = Vec::new();
        for (pc, ins) in self.code.ins.iter().enumerate() {
            self.pc = pc as u32;
            if jump_targets.contains(&pc) {
                self.seen.clear();
            }
            let start = self.bytes.len();
            let (fixups, calls) = (self.fixups.len(), self.calls.len());
            let saved_seen = self.seen.clone();
            let mut made = self.template(*ins);
            if !made {
                // A template that gave up part way left nothing.
                self.bytes.truncate(start);
                self.fixups.truncate(fixups);
                self.calls.truncate(calls);
                self.seen.clear();
                made = helped(*ins) && self.helped();
                let _ = saved_seen;
            } else if matches!(ins, Ins::Const(..)) {
                // Const writes the exact same tag in both JIT and interpreter.
            } else if matches!(
                ins,
                Ins::Move(..)
                    | Ins::Bin(..)
                    | Ins::Un(..)
                    | Ins::JumpIf(..)
                    | Ins::Len(..)
                    | Ins::Get(..)
                    | Ins::IsVariant(..)
                    | Ins::Payload(..)
                    | Ins::Prim(..)
            ) && self.fixups.len() == fixups
            {
                // Pure ALU op with zero deopt exits: output tag is guaranteed in this basic block.
            } else {
                self.seen.clear();
            }
            if !made {
                self.leave(pc as u32);
                self.seen.clear();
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
mod tests;
