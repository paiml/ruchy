//! x86-64 machine-code emitter for the Ruchy 5.0 JIT (System V AMD64 ABI).
//!
//! Mirrors `src/jit/a64.rs` (ARM64).

use super::{exe, Kind, Pass, To, LAST_PLAIN, MAX_CLEARED, SLOT};
use crate::ast::{BinOp, UnOp};
use crate::code::{Args, Code, Ins, Prim, Program};
use crate::ir::Reg;
use crate::value::Value;

/// The entry, `mov r8, rdx; jmp rsi`, then the code that writes a
/// record from `esi`, `eax` and `ecx`: `mov r9, [r8 + 16]`,
/// `mov [r9], esi`, `mov [r9 + 4], eax`, `mov [r9 + 8], ecx`,
/// `add qword [r8 + 16], 12`, `ret`.
const START: [u8; 26] = [
    0x49, 0x89, 0xD0, 0xFF, 0xE6, 0x4D, 0x8B, 0x48, 0x10, 0x41, 0x89, 0x31, 0x41, 0x89, 0x41, 0x04,
    0x41, 0x89, 0x49, 0x08, 0x49, 0x83, 0x40, 0x10, 0x0C, 0xC3,
];
/// Where the code that writes a record starts.
const RECORD: usize = 5;

/// The code every program starts with.
pub(super) fn start() -> Vec<u8> {
    START.to_vec()
}

/// Sets the distance of the call at `place` to the code at `target`.
pub(super) fn link(bytes: &mut [u8], place: usize, target: usize) -> Option<()> {
    let distance = (target as i64 - (place as i64 + 4)) as i32;
    bytes
        .get_mut(place..place + 4)?
        .copy_from_slice(&distance.to_le_bytes());
    Some(())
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
/// operand of a register is `[rdi + disp32]`: `rdi` is the frame.
pub(super) struct Asm<'c> {
    pub(super) prog: &'c Program,
    /// What the registers of each function hold.
    pub(super) kinds: &'c [Vec<Kind>],
    /// What each function returns.
    pub(super) rets: &'c [Kind],
    /// Where the parts of a vector are, when they are where the
    /// templates can use them.
    pub(super) shape: Option<exe::Shape>,
    /// The function being assembled.
    pub(super) func: u32,
    pub(super) code: &'c Code,
    pub(super) bytes: Vec<u8>,
    /// The four bytes at each place are a jump distance yet to be set.
    pub(super) fixups: Vec<(usize, To)>,
    /// The instruction being assembled.
    pub(super) pc: u32,
    /// The registers this instruction has seen the tag of.
    pub(super) seen: Vec<(Reg, Option<u8>)>,
    /// The four bytes at each place are the distance of a call to the
    /// code of that function, yet to be set.
    pub(super) calls: Vec<(usize, u32)>,
    /// Where the helpers are.
    pub(super) helpers: exe::Helpers,
}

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
        // Of a register seen before: with no tag it was seen here, and a tag
        // tells whether what it holds is counted.
        let plain = |tag: &Option<u8>| tag.is_none_or(|tag| tag <= LAST_PLAIN);
        if self.seen.iter().any(|(seen, tag)| *seen == r && plain(tag)) {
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
    fn whole(&mut self, op: BinOp, a: Reg, b: Reg, signed: bool, const_div: Option<i64>) -> bool {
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
                let div = const_div.filter(|_| signed);
                let magic = div.map(|div| (div, super::signed_div_magic(div)));
                match magic {
                    Some((div, _)) if div & (div - 1) == 0 => self.by_power(op, a, div),
                    Some((div, Some(magic))) => self.by_magic(op, a, div, magic),
                    _ => self.divided(op, a, b, signed),
                }
            }
            _ => return false,
        }
        true
    }

    /// A division by a power of two, or its remainder.
    fn by_power(&mut self, op: BinOp, a: Reg, div: i64) {
        let rax_a: &[u8] = &[0x48, 0x8B, 0x87];
        let k = div.trailing_zeros() as u8;
        self.val(rax_a, a);
        if op == BinOp::Rem {
            self.bytes.extend_from_slice(&[0x49, 0x89, 0xC1]); // mov r9, rax
        }
        // mov rdx, rax; sar rdx, 63; shr rdx, (64-k); add rax, rdx; sar rax, k
        self.bytes.extend_from_slice(&[
            0x48,
            0x89,
            0xC2,
            0x48,
            0xC1,
            0xFA,
            63,
            0x48,
            0xC1,
            0xEA,
            64 - k,
            0x48,
            0x01,
            0xD0,
            0x48,
            0xC1,
            0xF8,
            k,
        ]);
        if op == BinOp::Rem {
            // shl rax, k; sub r9, rax; mov rax, r9
            self.bytes
                .extend_from_slice(&[0x48, 0xC1, 0xE0, k, 0x49, 0x29, 0xC1, 0x4C, 0x89, 0xC8]);
        }
    }

    /// A division by a constant as a multiplication, or its remainder.
    fn by_magic(&mut self, op: BinOp, a: Reg, div: i64, (m, shift, add_n): (i64, u8, bool)) {
        let rax_a: &[u8] = &[0x48, 0x8B, 0x87];
        self.val(rax_a, a);
        if add_n || op == BinOp::Rem {
            self.bytes.extend_from_slice(&[0x49, 0x89, 0xC1]); // mov r9, rax
        }
        // mov rcx, imm64(m); imul rcx
        self.bytes.extend_from_slice(&[0x48, 0xB9]);
        self.bytes.extend_from_slice(&m.to_le_bytes());
        self.bytes.extend_from_slice(&[0x48, 0xF7, 0xE9]);
        if add_n {
            self.bytes.extend_from_slice(&[0x4C, 0x01, 0xCA]); // add rdx, r9
        }
        if shift > 0 {
            self.bytes.extend_from_slice(&[0x48, 0xC1, 0xFA, shift]);
            // sar rdx, shift
        }
        // mov rax, rdx; shr rdx, 63; add rax, rdx
        self.bytes
            .extend_from_slice(&[0x48, 0x89, 0xD0, 0x48, 0xC1, 0xEA, 63, 0x48, 0x01, 0xD0]);
        if op == BinOp::Rem {
            // mov rcx, imm64(div); imul rax, rcx; sub r9, rax; mov rax, r9
            self.bytes.extend_from_slice(&[0x48, 0xB9]);
            self.bytes.extend_from_slice(&div.to_le_bytes());
            self.bytes
                .extend_from_slice(&[0x48, 0x0F, 0xAF, 0xC1, 0x49, 0x29, 0xC1, 0x4C, 0x89, 0xC8]);
        }
    }

    /// A division, or its remainder.
    fn divided(&mut self, op: BinOp, a: Reg, b: Reg, signed: bool) {
        let rax_a: &[u8] = &[0x48, 0x8B, 0x87];
        let rcx_b: &[u8] = &[0x48, 0x8B, 0x8F];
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
        let const_div = super::const_div_rhs(self.code, self.pc, !self.seen.is_empty(), a, b);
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
                let made = self.whole(op, a, b, kind == Kind::Int, const_div);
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

    /// `wrapping_add`, `wrapping_sub` or `wrapping_mul`: arithmetic on two
    /// `Nat`s without the check that the result fits.
    fn wrapping(&mut self, d: Reg, p: Prim, a: Reg, b: Reg) -> bool {
        // add, sub or imul rax, [b]
        let code: &[u8] = match p {
            Prim::WrappingAdd => &[0x48, 0x03, 0x87],
            Prim::WrappingSub => &[0x48, 0x2B, 0x87],
            Prim::WrappingMul => &[0x48, 0x0F, 0xAF, 0x87],
            _ => return false,
        };
        self.guard(a, Value::TAG_NAT);
        self.guard(b, Value::TAG_NAT);
        self.guard_plain(d);
        self.val(&[0x48, 0x8B, 0x87], a);
        self.val(code, b);
        self.store(d, Value::TAG_NAT);
        true
    }

    /// Built-ins with a template: `int_to_f64`, `f64_to_f32`, `f32_to_f64`,
    /// `nat`, `fin`, the `sum` of `f64`s and the wrapping arithmetic.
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
        if let &[a, b] = slice {
            return self.wrapping(d, p, a, b);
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
            Ins::Check(c, _) if self.kind(c) == Kind::Bool => {
                self.guard(c, Value::TAG_BOOL);
                // cmp byte [c + 8], 1; jne exit
                self.val(&[0x80, 0xBF], c);
                self.bytes.push(1);
                self.exit_if(NE);
                true
            }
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
    /// this one. The arguments are put there by this code when each is a
    /// number, a `Bool`, or a value whose parts are in a list; otherwise
    /// by the helper.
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
        let passed = self.passes(regs, &code.params, kinds);
        let mine = self.code.nregs as usize;
        let both = mine + code.nregs as usize;
        let (Ok(shift), Ok(reach)) = (i32::try_from(mine * SLOT), i32::try_from(both * SLOT))
        else {
            return false;
        };
        // Every check comes before the first write.
        for (arg, _, tag) in passed.iter().flatten() {
            if let Some(tag) = tag {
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
        match passed {
            Some(passed) => self.pass(&passed, d, mine),
            None => _ = self.helped(),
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
            None => self.land(d, mine),
        }
        true
    }

    /// The arguments this code can take to the parameters of a call: with
    /// the register, the parameter and the tag, or no tag for a value
    /// that may count references. None when the helper has to.
    fn passes(&self, regs: &[Reg], params: &[Reg], kinds: &[Kind]) -> Option<Vec<Pass>> {
        if regs.len() > MAX_CLEARED as usize {
            return None;
        }
        let mut passed: Vec<Pass> = Vec::new();
        for (arg, param) in regs.iter().zip(params) {
            let kind = self.kind(*arg);
            if kinds.get(*param as usize) != Some(&kind) {
                return None;
            }
            // Twice the same reference is one the helper counts.
            let again = passed.iter().any(|(other, _, _)| other == arg);
            if kind == Kind::Other && (again || self.shape.is_none()) {
                return None;
            }
            passed.push((*arg, *param as usize, kind.tag()));
        }
        Some(passed)
    }

    /// Puts the arguments of a call in the frame past this one, whose
    /// registers hold no reference.
    fn pass(&mut self, passed: &[Pass], d: Reg, mine: usize) {
        let mut held = Vec::new();
        for (arg, _, _) in passed.iter().filter(|(_, _, tag)| tag.is_none()) {
            self.counted(*arg, &mut held);
            // cmp qword [rdx + strong], -1: a count that has no number
            // after it.
            self.strong(&[0x48, 0x83, 0x7A]);
            self.bytes.push(0xFF);
            self.held_if(E, &mut held);
        }
        for (arg, param, tag) in passed {
            let (arg, to) = (*arg, mine + param);
            if let Some(tag) = tag {
                // mov rax, [arg + 8]; mov [param + 8], rax; mov qword
                // [param], tag
                self.val(&[0x48, 0x8B, 0x87], arg);
                self.slot(&[0x48, 0x89, 0x87], to, 8);
                self.slot(&[0x48, 0xC7, 0x87], to, 0);
                self.bytes.extend_from_slice(&u32::from(*tag).to_le_bytes());
                continue;
            }
            if arg != d {
                self.counted(arg, &mut held);
                // inc qword [rdx + strong]
                self.strong(&[0x48, 0xFF, 0x42]);
            }
            self.copied(arg as usize, to);
            if arg == d {
                // `d` is written over with the result: its value is
                // given away and not counted twice.
                self.unwritten(arg);
            }
        }
        self.or_helped(&held);
    }

    /// Takes where the header of the value in `r` is to `rdx`. Jumps,
    /// from the places it adds to `held`, when that is not a value with
    /// parts in a list.
    fn counted(&mut self, r: Reg, held: &mut Vec<usize>) {
        const { assert!(Value::TAG_VARIANT == Value::TAG_AGG + 1) };
        // mov rax, [r]; sub rax, 6; cmp rax, 1; ja held
        self.tag(&[0x48, 0x8B, 0x87], r);
        self.bytes
            .extend_from_slice(&[0x48, 0x83, 0xE8, Value::TAG_AGG, 0x48, 0x83, 0xF8, 0x01]);
        self.held_if(A, held);
        // The header of a variant is a word further than that of a
        // tuple: mov rdx, [r + rax * 8 + 8]
        self.val(&[0x48, 0x8B, 0x94, 0xC7], r);
    }

    /// The instruction `code` on the count of the header `rdx` is at.
    fn strong(&mut self, code: &[u8]) {
        if let Some(shape) = self.shape {
            self.bytes.extend_from_slice(code);
            self.bytes.push(shape.strong);
        }
    }

    /// A jump `or_helped` or `ret` has go to what the helper does.
    fn held_if(&mut self, cond: u8, held: &mut Vec<usize>) {
        self.bytes.extend_from_slice(&[0x0F, 0x80 | cond]);
        held.push(self.bytes.len());
        self.bytes.extend_from_slice(&[0; 4]);
    }

    /// Copies a value from a register to another. Neither counts it.
    fn copied(&mut self, from: usize, to: usize) {
        for word in [0, 8, 16] {
            // mov rax, [from + word]; mov [to + word], rax
            self.slot(&[0x48, 0x8B, 0x87], from, word);
            self.slot(&[0x48, 0x89, 0x87], to, word);
        }
    }

    /// Has the helper do this instruction for the jumps at `held`, and
    /// not for the code before.
    fn or_helped(&mut self, held: &[usize]) {
        if held.is_empty() {
            return;
        }
        // jmp done
        self.bytes.push(0xE9);
        let done = self.bytes.len();
        self.bytes.extend_from_slice(&[0; 4]);
        for at in held {
            self.goes_here(*at);
        }
        self.helped();
        self.goes_here(done);
    }

    /// Takes the value of `r` from the count of its references. Jumps,
    /// from the places it adds to `held`, when it is the last or not one
    /// this code counts.
    fn uncounted(&mut self, r: Reg, held: &mut Vec<usize>) {
        // cmp qword [r], LAST_PLAIN; jbe plain
        self.tag(&[0x48, 0x83, 0xBF], r);
        self.bytes.extend_from_slice(&[LAST_PLAIN, 0x0F, 0x80 | BE]);
        let plain = self.bytes.len();
        self.bytes.extend_from_slice(&[0; 4]);
        self.counted(r, held);
        // cmp qword [rdx + strong], 1; jbe held
        self.strong(&[0x48, 0x83, 0x7A]);
        self.bytes.push(0x01);
        self.held_if(BE, held);
        // dec qword [rdx + strong]
        self.strong(&[0x48, 0xFF, 0x4A]);
        self.goes_here(plain);
    }

    /// Takes the value a call left in the first register past the frame,
    /// `mine`, to `d`. The helper does it when `d` holds a value that
    /// has to be let go.
    fn land(&mut self, d: Reg, mine: usize) {
        // cmp qword [d], LAST_PLAIN; ja held
        self.tag(&[0x48, 0x83, 0xBF], d);
        self.bytes.extend_from_slice(&[LAST_PLAIN, 0x0F, 0x80 | A]);
        let held = self.bytes.len();
        self.bytes.extend_from_slice(&[0; 4]);
        self.copied(mine, d as usize);
        self.unwritten(mine as Reg);
        // jmp done
        self.bytes.push(0xE9);
        let done = self.bytes.len();
        self.bytes.extend_from_slice(&[0; 4]);
        self.goes_here(held);
        self.helper(self.helpers.landed);
        self.goes_here(done);
    }

    /// Has the jump whose distance is at `at` go to the next instruction
    /// written.
    fn goes_here(&mut self, at: usize) {
        let distance = (self.bytes.len() - at - 4) as u32;
        self.bytes[at..at + 4].copy_from_slice(&distance.to_le_bytes());
    }

    /// Returns with 1 in `edx` and every register of the frame an
    /// unwritten one. A number or a `Bool` is returned in `rax`; any
    /// other value is left in the first register of the frame, for the
    /// caller to take. The helper clears the frame when a register holds
    /// the last reference to a value, or one this code does not count.
    fn ret(&mut self, r: Reg) -> bool {
        let kind = self.kind(r);
        let nregs = self.code.nregs;
        if self.rets.get(self.func as usize) != Some(&kind) {
            return false;
        }
        if let Some(tag) = kind.tag() {
            self.guard(r, tag);
        }
        if nregs > MAX_CLEARED {
            self.cleared_by_helper(kind);
            self.returned();
            return true;
        }
        for other in 0..nregs {
            if self.kind(other) != Kind::Other {
                self.guard_plain(other);
            }
        }
        // A part of the frame that is clear when the helper takes over
        // stays so: it clears the rest.
        let mut held = Vec::new();
        for other in 0..nregs {
            if other == r {
                continue;
            }
            if self.kind(other) == Kind::Other {
                self.uncounted(other, &mut held);
            }
            self.unwritten(other);
        }
        if kind != Kind::Other {
            // mov rax, [r + 8]
            self.val(&[0x48, 0x8B, 0x87], r);
            self.unwritten(r);
        } else if r != 0 {
            self.copied(r as usize, 0);
            self.unwritten(r);
        }
        self.returned();
        if !held.is_empty() {
            for at in held {
                self.goes_here(at);
            }
            self.cleared_by_helper(kind);
            self.returned();
        }
        true
    }

    /// Has the helper clear the frame. It leaves the value in the first
    /// register, and from there a number or a `Bool` goes to `rax`.
    fn cleared_by_helper(&mut self, kind: Kind) {
        self.helped();
        if kind != Kind::Other {
            // mov rax, [first register + 8]
            self.val(&[0x48, 0x8B, 0x87], 0);
            self.unwritten(0);
        }
    }

    /// `mov edx, 1; ret`
    fn returned(&mut self) {
        self.bytes
            .extend_from_slice(&[0xBA, 0x01, 0x00, 0x00, 0x00, 0xC3]);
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
    /// Releases a plain or shared (`strong > 1`) `Value::TAG_AGG` / `Value::TAG_VARIANT`
    /// in the destination slot at `[rdx]` without clobbering `rax` or `rdx`.
    fn release_shared_at_rdx(&mut self, shape: exe::Shape) {
        self.seen.clear();
        // mov rcx, [rdx]; cmp rcx, LAST_PLAIN; jbe rel32 done
        self.bytes.extend_from_slice(&[0x48, 0x8B, 0x0A]);
        self.bytes
            .extend_from_slice(&[0x48, 0x83, 0xF9, LAST_PLAIN]);
        self.bytes
            .extend_from_slice(&[0x0F, 0x86, 0x00, 0x00, 0x00, 0x00]);
        let jbe_done = self.bytes.len() - 4;
        // cmp rcx, TAG_AGG; je agg_ptr
        self.bytes
            .extend_from_slice(&[0x48, 0x83, 0xF9, Value::TAG_AGG]);
        self.bytes.extend_from_slice(&[0x74, 0x00]);
        let je_agg = self.bytes.len() - 1;
        // cmp rcx, TAG_VARIANT; jne exit
        self.bytes
            .extend_from_slice(&[0x48, 0x83, 0xF9, Value::TAG_VARIANT]);
        self.exit_if(NE);
        // Variant: mov r10, [rdx + 16]; jmp dec_strong
        self.bytes.extend_from_slice(&[0x4C, 0x8B, 0x52, 0x10]);
        self.bytes.extend_from_slice(&[0xEB, 0x00]);
        let jmp_dec = self.bytes.len() - 1;
        // agg_ptr: mov r10, [rdx + 8]
        let agg_disp = self.bytes.len() - (je_agg + 1);
        self.bytes[je_agg] = agg_disp as u8;
        self.bytes.extend_from_slice(&[0x4C, 0x8B, 0x52, 0x08]);
        // dec_strong: mov rcx, [r10 + strong]; cmp rcx, 1; jbe exit; sub rcx, 1; mov [r10 + strong], rcx
        let dec_disp = self.bytes.len() - (jmp_dec + 1);
        self.bytes[jmp_dec] = dec_disp as u8;
        self.bytes
            .extend_from_slice(&[0x49, 0x8B, 0x4A, shape.strong]);
        self.bytes.extend_from_slice(&[0x48, 0x83, 0xF9, 0x01]);
        self.exit_if(BE);
        self.bytes.extend_from_slice(&[0x48, 0x83, 0xE9, 0x01]);
        self.bytes
            .extend_from_slice(&[0x49, 0x89, 0x4A, shape.strong]);
        // done:
        let done_disp = (self.bytes.len() - (jbe_done + 4)) as i32;
        self.bytes[jbe_done..jbe_done + 4].copy_from_slice(&done_disp.to_le_bytes());
    }

    fn write_other_to_rdx(&mut self, shape: exe::Shape, v: Reg) {
        self.seen.clear();
        // mov rax, [v + 0]
        self.tag(&[0x48, 0x8B, 0x87], v);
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
        // Variant: load ptr -> rax; check strong != usize::MAX before mutating [rdx]
        self.mem(&[0x48, 0x8B, 0x87], v, 16);
        self.bytes
            .extend_from_slice(&[0x48, 0x8B, 0x48, shape.strong]);
        self.bytes.extend_from_slice(&[0x48, 0x83, 0xC1, 0x01]);
        self.exit_if(E);
        self.release_shared_at_rdx(shape);
        // Commit atomically (no exits remain): inc strong, copy vtag + ptr + tag
        self.bytes
            .extend_from_slice(&[0x48, 0x83, 0x40, shape.strong, 0x01]);
        self.val(&[0x48, 0x8B, 0x8F], v);
        self.bytes.extend_from_slice(&[0x48, 0x89, 0x4A, 0x08]);
        self.bytes.extend_from_slice(&[0x48, 0x89, 0x42, 0x10]);
        self.bytes.extend_from_slice(&[0x48, 0xC7, 0x02]);
        self.bytes
            .extend_from_slice(&u32::from(Value::TAG_VARIANT).to_le_bytes());
        self.bytes
            .extend_from_slice(&[0xE9, 0x00, 0x00, 0x00, 0x00]);
        let jmp_done = self.bytes.len() - 4;
        // agg_path:
        let agg_disp = (self.bytes.len() - (je_agg + 4)) as i32;
        self.bytes[je_agg..je_agg + 4].copy_from_slice(&agg_disp.to_le_bytes());
        // Agg: load ptr -> rax; check strong != usize::MAX before mutating [rdx]
        self.val(&[0x48, 0x8B, 0x87], v);
        self.bytes
            .extend_from_slice(&[0x48, 0x8B, 0x48, shape.strong]);
        self.bytes.extend_from_slice(&[0x48, 0x83, 0xC1, 0x01]);
        self.exit_if(E);
        self.release_shared_at_rdx(shape);
        // Commit atomically: inc strong, store ptr + tag
        self.bytes
            .extend_from_slice(&[0x48, 0x83, 0x40, shape.strong, 0x01]);
        self.bytes.extend_from_slice(&[0x48, 0x89, 0x42, 0x08]);
        self.bytes.extend_from_slice(&[0x48, 0xC7, 0x02]);
        self.bytes
            .extend_from_slice(&u32::from(Value::TAG_AGG).to_le_bytes());
        // done:
        let done_disp = (self.bytes.len() - (jmp_done + 4)) as i32;
        self.bytes[jmp_done..jmp_done + 4].copy_from_slice(&done_disp.to_le_bytes());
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
            // lea rdx, [rdx + rax * 8]
            self.bytes.extend_from_slice(&[0x48, 0x8D, 0x14, 0xC2]);
            self.release_shared_at_rdx(shape);
            // mov rcx, [v + 8]; mov [rdx + 8], rcx; mov qword [rdx], tag
            self.val(&[0x48, 0x8B, 0x8F], v);
            self.bytes.extend_from_slice(&[0x48, 0x89, 0x4A, 0x08]);
            self.bytes.extend_from_slice(&[0x48, 0xC7, 0x02]);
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
        if part > 0 {
            self.bytes.extend_from_slice(&[0x48, 0x81, 0xC2]);
            self.bytes.extend_from_slice(&part.to_le_bytes());
        }
        if let Some(tag) = v_tag {
            self.release_shared_at_rdx(shape);
            // mov rcx, [v + 8]; mov [rdx + 8], rcx; mov qword [rdx], tag
            self.val(&[0x48, 0x8B, 0x8F], v);
            self.bytes.extend_from_slice(&[0x48, 0x89, 0x4A, 0x08]);
            self.bytes.extend_from_slice(&[0x48, 0xC7, 0x02]);
            self.bytes.extend_from_slice(&u32::from(tag).to_le_bytes());
        } else {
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
    pub(super) fn assembled(&mut self) -> Option<Vec<(u32, bool)>> {
        Some(self.function())
    }

    /// The code of an instruction. Whether it has a template: without one
    /// it leaves for the interpreter.
    fn instruction(&mut self, ins: Ins) -> bool {
        let start = self.bytes.len();
        let (fixups, calls) = (self.fixups.len(), self.calls.len());
        if self.template(ins) {
            if !super::keeps_tags(ins, self.fixups.len() != fixups) {
                self.seen.clear();
            }
            return true;
        }
        // A template that gave up part way left nothing.
        self.bytes.truncate(start);
        self.fixups.truncate(fixups);
        self.calls.truncate(calls);
        self.seen.clear();
        let made = super::helped(ins) && self.helped();
        if !made {
            self.leave(self.pc);
            self.seen.clear();
        }
        made
    }

    /// Assembles the function. Gives, for each instruction, where its
    /// code starts and whether it has a template.
    fn function(&mut self) -> Vec<(u32, bool)> {
        let landed_on = super::landed_on(self.code);
        let mut at = Vec::new();
        for (pc, ins) in self.code.ins.iter().enumerate() {
            self.pc = pc as u32;
            if landed_on[pc] {
                self.seen.clear();
            }
            let start = self.bytes.len() as u32;
            at.push((start, self.instruction(*ins)));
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

#[cfg(test)]
mod gm_tests {
    use super::super::signed_div_magic;
    #[test]
    fn magic_succeeds_for_all_small_and_prime_divisors() {
        for d in (3..=200)
            .chain([1000, 65537, 1_000_000_007])
            .filter(|d| d & (d - 1) != 0)
        {
            let (m, shift, add_n) =
                signed_div_magic(d).unwrap_or_else(|| panic!("missing magic for d={d}"));
            for n in (-256..=256).chain([i64::MIN, i64::MIN + 1, i64::MAX - 1, i64::MAX]) {
                let mut t = ((n as i128 * m as i128) >> 64) as i64;
                if add_n {
                    t = t.wrapping_add(n);
                }
                if shift > 0 {
                    t >>= shift;
                }
                let q = t.wrapping_add(((t as u64) >> 63) as i64);
                assert_eq!(q, n / d, "GM quotient mismatch for {n} / {d}");
            }
        }
    }
}
