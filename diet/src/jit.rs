//! The JIT: machine code for the bytecode, on x86-64 Linux.
//!
//! One pass, one template per instruction, no register allocation: the
//! values stay in the interpreter's frame, and machine code and the
//! interpreter can swap at any instruction. Only instructions on
//! numbers and `Bool`s and the jumps have a template. Machine code hands
//! the run back to the interpreter, at the same instruction and with
//! nothing changed, for
//!
//! - an instruction without a template (calls, vectors, contracts,
//!   `ret`),
//! - a register that does not hold the kind of value its type says,
//! - and any result that is not plain: an overflow, a zero divisor, a
//!   division by `-1`, a NaN.
//!
//! The interpreter then runs that instruction, so every fault and every
//! NaN is made in one place and the two engines cannot disagree on them.
//!
//! Float templates use SSE2 scalar operations, one per instruction: the
//! same operations the interpreter's Rust compiles to.

use crate::ast::{BinOp, UnOp};
use crate::code::{Code, Ins, Program};
use crate::ir::{Module, Reg};
use crate::types::Ty;
use crate::value::Value;

mod exe;

/// The bytes of a register in a frame: the tag, then the value.
const SLOT: usize = 24;
const _: () = assert!(std::mem::size_of::<Value>() == SLOT);

/// The highest tag of a value without a reference count.
const LAST_PLAIN: u8 = Value::TAG_BOOL;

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
            Ty::Nat => Kind::Nat,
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
}

/// Where a jump in the machine code goes.
#[derive(Clone, Copy)]
enum To {
    /// The code of an instruction of this function.
    Pc(u32),
    /// Back to the interpreter, at this instruction.
    Exit(u32),
}

// Conditions, as the low four bits of `jcc` and `setcc`.
const O: u8 = 0x0;
const B: u8 = 0x2;
const AE: u8 = 0x3;
const E: u8 = 0x4;
const NE: u8 = 0x5;
const BE: u8 = 0x6;
const A: u8 = 0x7;
const P: u8 = 0xA;
const L: u8 = 0xC;
const GE: u8 = 0xD;
const LE: u8 = 0xE;
const G: u8 = 0xF;

/// The machine code of one function as it is assembled. Every memory
/// operand is `[rdi + disp32]`: `rdi` is the frame.
struct Asm<'c> {
    code: &'c Code,
    kinds: Vec<Kind>,
    bytes: Vec<u8>,
    /// The four bytes at each place are a jump distance yet to be set.
    fixups: Vec<(usize, To)>,
    /// The instruction being assembled.
    pc: u32,
    /// The registers this instruction has seen the tag of.
    seen: Vec<(Reg, Option<u8>)>,
}

impl Asm<'_> {
    fn kind(&self, r: Reg) -> Kind {
        self.kinds.get(r as usize).copied().unwrap_or(Kind::Other)
    }

    /// `code`, then the place of register `r` plus `plus`.
    fn mem(&mut self, code: &[u8], r: Reg, plus: usize) {
        // A frame is below 2^31 bytes: `compile` checks it.
        let disp = (r as usize * SLOT + plus) as u32;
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
            _ => self.branch(ins),
        }
    }

    /// `mov eax, pc; ret`.
    fn leave(&mut self, pc: u32) {
        self.bytes.push(0xB8);
        self.bytes.extend_from_slice(&pc.to_le_bytes());
        self.bytes.push(0xC3);
    }

    /// Assembles the function. Gives, for each instruction, where its
    /// code starts and whether it has a template.
    fn function(&mut self) -> Vec<(u32, bool)> {
        let mut at = Vec::new();
        for (pc, ins) in self.code.ins.iter().enumerate() {
            self.pc = pc as u32;
            self.seen.clear();
            let start = self.bytes.len();
            let fixups = self.fixups.len();
            let made = self.template(*ins);
            if !made {
                // A template that gave up part way left nothing.
                self.bytes.truncate(start);
                self.fixups.truncate(fixups);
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
    /// For each function: its registers, and for each instruction with
    /// a template, where its code starts.
    fns: Vec<(usize, Vec<Option<u32>>)>,
}

impl Jit {
    /// `None` when the host gives no memory for code, or a function is
    /// too large for the templates.
    pub(crate) fn compile(prog: &Program, module: &Module) -> Option<Jit> {
        // jmp rsi
        let mut bytes = vec![0xFF, 0xE6];
        let mut fns = Vec::new();
        for (code, f) in prog.fns.iter().zip(&module.fns) {
            let nregs = code.nregs as usize;
            if nregs.checked_mul(SLOT)? > i32::MAX as usize || nregs != f.regs.len() {
                return None;
            }
            let mut asm = Asm {
                code,
                kinds: f.regs.iter().map(Kind::of).collect(),
                bytes,
                fixups: Vec::new(),
                pc: 0,
                seen: Vec::new(),
            };
            let at = asm.function();
            bytes = asm.bytes;
            if bytes.len() > i32::MAX as usize {
                return None;
            }
            let starts = at.iter().map(|(start, made)| made.then_some(*start));
            fns.push((nregs, starts.collect()));
        }
        let exe = exe::Exe::new(&bytes)?;
        Some(Jit { exe, fns })
    }

    /// Runs machine code from instruction `pc` of `func` on its frame,
    /// and gives the instruction the interpreter goes on from. That is
    /// `pc` itself when it has no template.
    pub(crate) fn run(&self, func: u32, pc: u32, frame: &mut [Value]) -> u32 {
        let Some((nregs, starts)) = self.fns.get(func as usize) else {
            return pc;
        };
        let Some(Some(start)) = starts.get(pc as usize) else {
            return pc;
        };
        if frame.len() != *nregs {
            return pc;
        }
        self.exe.run(*start as usize, frame).unwrap_or(pc)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    fn built(src: &str) -> (Module, Program, Jit) {
        let parsed = crate::parse::parse(src).expect("parse");
        let module = crate::lower::lower(&crate::check::check(&parsed).expect("check"));
        let prog = crate::code::compile(&module).expect("compile");
        let jit = Jit::compile(&prog, &module).expect("memory for code");
        (module, prog, jit)
    }

    /// Runs `main` from its start in machine code alone. Gives where it
    /// stopped and its frame.
    fn started(src: &str) -> (Program, u32, Vec<Value>, u32) {
        let (module, prog, jit) = built(src);
        let main = module.fns.iter().position(|f| f.name == "main").unwrap() as u32;
        let mut frame = vec![Value::Bool(false); prog.fns[main as usize].nregs as usize];
        let pc = jit.run(main, 0, &mut frame);
        (prog, main, frame, pc)
    }

    #[test]
    fn a_loop_runs_in_machine_code_up_to_its_ret() {
        let src = "def main : Int :=\n  let mut acc := 0\n  let lo : Int := -3\n  \
                   for i in lo..1000 do\n    acc := acc + i * 2 - i / 3 + i % 5\n  acc\n";
        let (prog, main, frame, pc) = started(src);
        let Ins::Ret(r) = prog.fns[main as usize].ins[pc as usize] else {
            panic!("stopped at {pc}, which is not the `ret`");
        };
        let want: i64 = (-3..1000).map(|i| i * 2 - i / 3 + i % 5).sum();
        assert!(matches!(frame[r as usize], Value::Int(got) if got == want));
    }

    #[test]
    fn floats_bools_and_nats_run_in_machine_code() {
        let src = "def main : f64 :=\n  let mut x := 0.5\n  let mut n : Nat := 0\n  \
                   let mut small : f32 := 0.25\n  \
                   while (x < 100.0 && !(n >= 40)) || n == 0 do\n    \
                   x := x * 1.5 + 1.0 / 3.0 - 0.125\n    n := n + 3 * 1 - 2 / 1 + 7 % 4 - 3\n    \
                   small := small * small + small - small / small\n  x\n";
        let (prog, main, frame, pc) = started(src);
        let Ins::Ret(r) = prog.fns[main as usize].ins[pc as usize] else {
            panic!("stopped at {pc}, which is not the `ret`");
        };
        let (mut x, mut n) = (0.5f64, 0u64);
        while (x < 100.0 && n < 40) || n == 0 {
            x = x * 1.5 + 1.0 / 3.0 - 0.125;
            n += 1;
        }
        assert!(matches!(frame[r as usize], Value::F64(got) if got.to_bits() == x.to_bits()));
    }

    #[test]
    fn an_overflow_leaves_at_its_instruction_with_the_operands_as_they_were() {
        let src = "def main : Int :=\n  let mut x := 9223372036854775807\n  x := x + 1\n  x\n";
        let (prog, main, frame, pc) = started(src);
        let Ins::Bin(_, BinOp::Add, a, b) = prog.fns[main as usize].ins[pc as usize] else {
            panic!("stopped at {pc}, which is not the `+`");
        };
        assert!(matches!(frame[a as usize], Value::Int(i64::MAX)));
        assert!(matches!(frame[b as usize], Value::Int(1)));
    }

    #[test]
    fn a_register_that_holds_a_reference_is_not_written() {
        let (module, prog, jit) = built("def main : Int :=\n  let x := 7\n  x\n");
        let main = module.fns.iter().position(|f| f.name == "main").unwrap() as u32;
        let text: Rc<str> = Rc::from("kept");
        let nregs = prog.fns[main as usize].nregs as usize;
        let mut frame = vec![Value::Str(text.clone()); nregs];
        assert_eq!(jit.run(main, 0, &mut frame), 0);
        assert_eq!(Rc::strong_count(&text), nregs + 1);
        assert!(frame.iter().all(|v| matches!(v, Value::Str(_))));
    }

    #[test]
    fn nothing_runs_outside_a_function_or_on_a_frame_of_another_size() {
        let (module, prog, jit) = built("def main : Int :=\n  let x := 7\n  x\n");
        let main = module.fns.iter().position(|f| f.name == "main").unwrap() as u32;
        let nregs = prog.fns[main as usize].nregs as usize;
        let mut short = vec![Value::Bool(false); nregs - 1];
        assert_eq!(jit.run(main, 0, &mut short), 0);
        let mut frame = vec![Value::Bool(false); nregs];
        assert_eq!(jit.run(u32::MAX, 0, &mut frame), 0);
        assert_eq!(jit.run(main, u32::MAX, &mut frame), u32::MAX);
        assert!(frame.iter().all(|v| matches!(v, Value::Bool(false))));
    }
}
