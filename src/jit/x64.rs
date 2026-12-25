//! x86-64 machine-code emitter for the Ruchy 5.0 JIT (System V AMD64 ABI).
//!
//! It has the steps the templates in `src/jit/both.rs` are made of, as
//! `src/jit/a64.rs` has them for ARM64.

use super::both::Place;
use super::{exe, Asm, Kind, To, SLOT};
use crate::ast::BinOp;
use crate::code::Prim;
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

/// No code is longer than this: every jump and call then reaches.
pub(super) const MAX_CODE: usize = i32::MAX as usize;

/// The code every program starts with.
pub(super) fn start() -> Vec<u8> {
    START.to_vec()
}

/// The prefix of an instruction on 64 bits with these registers.
fn wide(reg: Temp, base: Temp) -> u8 {
    0x48 | (reg >> 3) << 2 | base >> 3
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
pub(super) type Cond = u8;
const O: u8 = 0x0;
const LO: u8 = 0x2;
pub(super) const HS: u8 = 0x3;
pub(super) const EQ: u8 = 0x4;
pub(super) const NE: u8 = 0x5;
pub(super) const LS: u8 = 0x6;
pub(super) const HI: u8 = 0x7;
const P: u8 = 0xA;
const L: u8 = 0xC;
pub(super) const GE: u8 = 0xD;
const LE: u8 = 0xE;
const G: u8 = 0xF;

/// A register for work, by its number.
pub(super) type Temp = u8;
/// `rax`, with a number, a `Bool` or the bits of a float, and the tag of a
/// value that is copied.
pub(super) const NUMBER: Temp = 0;
pub(super) const TAGS: Temp = NUMBER;
/// `rcx`, with a second number, a count of references, or a number on its
/// way into a part.
pub(super) const OTHER: Temp = 1;
pub(super) const COUNT: Temp = OTHER;
pub(super) const INTO: Temp = OTHER;
/// `rdx`, with where the parts of a value are.
pub(super) const PART: Temp = 2;
/// `r10`, with the same over code that changes `rdx`.
const KEPT: Temp = 10;
/// `rdi`, with where the frame is.
const FRAME: Temp = 7;

impl Asm<'_> {
    /// `op` with `reg` and the word `plus` bytes into the value at `place`.
    fn quad(&mut self, op: u8, reg: Temp, place: Place, plus: usize) {
        let base = match place {
            Place::Frame(_) => FRAME,
            Place::Part => PART,
            Place::Kept => KEPT,
        };
        let registers = (reg & 7) << 3 | base & 7;
        self.bytes.extend_from_slice(&[wide(reg, base), op]);
        if let Place::Frame(r) = place {
            self.bytes.push(0x80 | registers);
            self.far(r, plus);
        } else if plus > 0 {
            self.bytes
                .extend_from_slice(&[0x40 | registers, plus as u8]);
        } else {
            self.bytes.push(registers);
        }
    }

    /// `mov reg, [place + plus]`
    pub(super) fn read(&mut self, reg: Temp, place: Place, plus: usize) {
        self.quad(0x8B, reg, place, plus);
    }

    /// `mov [place + plus], reg`
    pub(super) fn write(&mut self, reg: Temp, place: Place, plus: usize) {
        self.quad(0x89, reg, place, plus);
    }

    /// `mov qword [place], tag`
    pub(super) fn write_tag(&mut self, tag: u8, place: Place) {
        self.quad(0xC7, 0, place, 0);
        self.bytes.extend_from_slice(&u32::from(tag).to_le_bytes());
    }

    /// `mov reg, [base + at]`: a word of the header at `base`.
    pub(super) fn read_header(&mut self, reg: Temp, base: Temp, at: u8) {
        let registers = 0x40 | (reg & 7) << 3 | base & 7;
        self.bytes
            .extend_from_slice(&[wide(reg, base), 0x8B, registers, at]);
    }

    /// `mov [base + at], reg`
    pub(super) fn write_header(&mut self, reg: Temp, base: Temp, at: u8) {
        let registers = 0x40 | (reg & 7) << 3 | base & 7;
        self.bytes
            .extend_from_slice(&[wide(reg, base), 0x89, registers, at]);
    }

    /// `cmp qword [rdx + at], 1`
    pub(super) fn test_header_one(&mut self, at: u8) {
        self.bytes.extend_from_slice(&[0x48, 0x83, 0x7A, at, 0x01]);
    }

    /// `cmp reg, with`
    pub(super) fn test(&mut self, reg: Temp, with: u8) {
        self.bytes
            .extend_from_slice(&[0x48, 0x83, 0xF8 | reg, with]);
    }

    /// `cmp qword [r], tag`
    pub(super) fn test_tag(&mut self, r: Reg, tag: u8) {
        self.tag(&[0x48, 0x83, 0xBF], r);
        self.bytes.push(tag);
    }

    /// `add reg, 1`. The result is 0 for a count with no number after it.
    pub(super) fn one_more(&mut self, reg: Temp) {
        self.bytes
            .extend_from_slice(&[0x48, 0x83, 0xC0 | reg, 0x01]);
    }

    /// As `one_more`: here both set the conditions.
    pub(super) fn one_more_or_zero(&mut self, reg: Temp) {
        self.one_more(reg);
    }

    /// `sub reg, 1`
    pub(super) fn one_less(&mut self, reg: Temp) {
        self.bytes
            .extend_from_slice(&[0x48, 0x83, 0xE8 | reg, 0x01]);
    }

    /// `add qword [base + at], 1`
    pub(super) fn count_in_place(&mut self, base: Temp, at: u8) {
        self.bytes
            .extend_from_slice(&[0x48, 0x83, 0x40 | base, at, 0x01]);
    }

    /// The registers with the tag and the header of a value that is let go.
    /// For one that is written to `Part` they are not those of the value
    /// that comes there.
    pub(super) fn letting_go(of: Place) -> (Temp, Temp) {
        match of {
            Place::Frame(_) => (NUMBER, PART),
            _ => (OTHER, KEPT),
        }
    }

    /// `mov r10, rdx`
    pub(super) fn keep_part(&mut self) {
        self.bytes.extend_from_slice(&[0x49, 0x89, 0xD2]);
    }

    /// A jump, always, whose distance is set later.
    pub(super) fn go(&mut self, to: To) {
        self.jump(&[0xE9], to);
    }

    /// A jump when the condition holds.
    pub(super) fn go_if(&mut self, cond: Cond, to: To) {
        self.jump(&[0x0F, 0x80 | cond], to);
    }

    fn jump(&mut self, code: &[u8], to: To) {
        self.bytes.extend_from_slice(code);
        self.fixups.push((self.bytes.len(), to));
        self.bytes.extend_from_slice(&[0; 4]);
    }

    /// A jump, always, to where `goes_here` is told. Gives its place.
    pub(super) fn skip(&mut self) -> usize {
        self.bytes.extend_from_slice(&[0xE9, 0, 0, 0, 0]);
        self.bytes.len() - 4
    }

    /// `skip` when the condition holds.
    pub(super) fn skip_if(&mut self, cond: Cond) -> usize {
        self.bytes
            .extend_from_slice(&[0x0F, 0x80 | cond, 0, 0, 0, 0]);
        self.bytes.len() - 4
    }

    /// `skip` over a few instructions, with a distance of one byte.
    pub(super) fn skip_near(&mut self) -> usize {
        self.bytes.extend_from_slice(&[0xEB, 0]);
        self.bytes.len() - 1
    }

    /// `skip_near` when the condition holds.
    pub(super) fn skip_near_if(&mut self, cond: Cond) -> usize {
        self.bytes.extend_from_slice(&[0x70 | cond, 0]);
        self.bytes.len() - 1
    }

    /// `goes_here` for `skip_near`.
    pub(super) fn near_goes_here(&mut self, at: usize) {
        self.bytes[at] = (self.bytes.len() - at - 1) as u8;
    }

    /// `code`, then the place `plus` bytes into the value of `r`.
    fn word_of(&mut self, code: &[u8], r: Reg, plus: usize) {
        self.bytes.extend_from_slice(code);
        self.far(r, plus);
    }

    /// How far the word `plus` bytes into the value of `r` is from the start
    /// of the frame. `r` can be a register of the frame after this one.
    fn far(&mut self, r: Reg, plus: usize) {
        // A frame is below 2^31 bytes: `compile` checks it, and `call`
        // checks two frames.
        let far = (r as usize * SLOT + plus) as u32;
        self.bytes.extend_from_slice(&far.to_le_bytes());
    }

    /// `code`, then the place of the tag of `r`.
    fn tag(&mut self, code: &[u8], r: Reg) {
        self.word_of(code, r, 0);
    }

    /// `code`, then the place of the value of `r`.
    fn val(&mut self, code: &[u8], r: Reg) {
        self.word_of(code, r, 8);
    }

    /// Stores the condition as the `Bool` in `d`.
    pub(super) fn store_cond(&mut self, d: Reg, cond: u8) {
        // setcc al; movzx eax, al
        self.bytes
            .extend_from_slice(&[0x0F, 0x90 | cond, 0xC0, 0x0F, 0xB6, 0xC0]);
        self.store(d, Value::TAG_BOOL);
    }

    /// `Int` or `Nat` arithmetic. `false` when there is no template.
    pub(super) fn whole(
        &mut self,
        op: BinOp,
        a: Reg,
        b: Reg,
        signed: bool,
        const_div: Option<i64>,
    ) -> bool {
        let rax_a: &[u8] = &[0x48, 0x8B, 0x87];
        let rcx_b: &[u8] = &[0x48, 0x8B, 0x8F];
        let carry = if signed { O } else { LO };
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
        self.exit_if(EQ);
        if signed {
            // cmp rcx, -1
            self.bytes.extend_from_slice(&[0x48, 0x83, 0xF9, 0xFF]);
            self.exit_if(EQ);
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
    pub(super) fn float(&mut self, kind: Kind, d: Reg, op: BinOp, a: Reg, b: Reg) -> bool {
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
    pub(super) fn compare(&mut self, kind: Kind, op: BinOp, a: Reg, b: Reg) -> u8 {
        let whole = |signed: u8, unsigned: u8| if kind == Kind::Int { signed } else { unsigned };
        if matches!(kind, Kind::Int | Kind::Nat) {
            // mov rax, [a]; cmp rax, [b]
            self.val(&[0x48, 0x8B, 0x87], a);
            self.val(&[0x48, 0x3B, 0x87], b);
            return match op {
                BinOp::Eq => EQ,
                BinOp::Ne => NE,
                BinOp::Lt => whole(L, LO),
                BinOp::Le => whole(LE, LS),
                BinOp::Gt => whole(G, HI),
                _ => whole(GE, HS),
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
                    EQ
                } else {
                    NE
                }
            }
            BinOp::Lt | BinOp::Gt => HI,
            _ => HS,
        }
    }

    /// Leaves for the interpreter when the `Bool` in `c` is `false`.
    pub(super) fn exit_unless(&mut self, c: Reg) {
        // cmp byte [c + 8], 1; jne exit
        self.val(&[0x80, 0xBF], c);
        self.bytes.push(1);
        self.exit_if(NE);
    }

    /// Whether two `Bool`s are the same, or with `same` as `false`
    /// whether they are not.
    pub(super) fn same_bools(&mut self, d: Reg, a: Reg, b: Reg, same: bool) {
        // movzx eax, byte [a + 8]; cmp al, [b + 8]
        self.val(&[0x0F, 0xB6, 0x87], a);
        self.val(&[0x3A, 0x87], b);
        self.store_cond(d, if same { EQ } else { NE });
    }

    /// The number in `r` as the result of the function.
    pub(super) fn result_from(&mut self, r: Reg) {
        // mov rax, [r + 8]
        self.val(&[0x48, 0x8B, 0x87], r);
    }

    /// A call of the helper at `at` for this instruction, with the
    /// frame, the function, the instruction and the `Ctx`. `rdi` and
    /// `r8` are kept on the stack, which is set to a multiple of 16
    /// bytes for the call. Ends with `test eax, eax`.
    pub(super) fn helper(&mut self, at: u64) {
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
    pub(super) fn helped(&mut self) -> bool {
        self.helper(self.helpers.step);
        self.exit_if(NE);
        true
    }

    /// Takes where the header of the value in `r` is to `rdx`. Jumps,
    /// from the places it adds to `held`, when that is not a value with
    /// parts in a list.
    pub(super) fn counted(&mut self, r: Reg, held: &mut Vec<usize>) {
        const { assert!(Value::TAG_VARIANT == Value::TAG_AGG + 1) };
        // mov rax, [r]; sub rax, 6; cmp rax, 1; ja held
        self.tag(&[0x48, 0x8B, 0x87], r);
        self.bytes
            .extend_from_slice(&[0x48, 0x83, 0xE8, Value::TAG_AGG, 0x48, 0x83, 0xF8, 0x01]);
        held.push(self.skip_if(HI));
        // The header of a variant is a word further than that of a
        // tuple: mov rdx, [r + rax * 8 + 8]
        self.val(&[0x48, 0x8B, 0x94, 0xC7], r);
    }

    /// Has the jump whose distance is at `at` go to the next instruction
    /// written.
    pub(super) fn goes_here(&mut self, at: usize) {
        let distance = (self.bytes.len() - at - 4) as u32;
        self.bytes[at..at + 4].copy_from_slice(&distance.to_le_bytes());
    }

    /// `mov edx, 1; ret`
    pub(super) fn returned(&mut self) {
        self.bytes
            .extend_from_slice(&[0xBA, 0x01, 0x00, 0x00, 0x00, 0xC3]);
    }

    /// `rax = -[a]`. Leaves for the interpreter when that does not fit.
    pub(super) fn negated(&mut self, a: Reg) {
        // mov rax, [a]; neg rax
        self.result_from(a);
        self.bytes.extend_from_slice(&[0x48, 0xF7, 0xD8]);
        self.exit_if(O);
    }

    /// The float in `a` with the other sign becomes the value of `d`.
    pub(super) fn negated_float(&mut self, kind: Kind, d: Reg, a: Reg, tag: u8) {
        if kind == Kind::F64 {
            // mov rax, [a + 8]; mov rcx, 0x8000_0000_0000_0000; xor rax, rcx
            self.result_from(a);
            self.bytes.extend_from_slice(&[0x48, 0xB9]);
            self.bytes
                .extend_from_slice(&0x8000_0000_0000_0000u64.to_le_bytes());
            self.bytes.extend_from_slice(&[0x48, 0x31, 0xC8]);
        } else {
            // mov eax, [a + 8]; xor eax, 0x8000_0000
            self.val(&[0x8B, 0x87], a);
            self.bytes.push(0x35);
            self.bytes.extend_from_slice(&0x8000_0000u32.to_le_bytes());
        }
        self.store(d, tag);
    }

    /// `eax` is 1 when the `Bool` in `a` is `false`, else 0.
    pub(super) fn inverted(&mut self, a: Reg) {
        // movzx eax, byte [a]; xor eax, 1
        self.val(&[0x0F, 0xB6, 0x87], a);
        self.bytes.extend_from_slice(&[0x83, 0xF0, 0x01]);
    }

    /// The float in `a` goes to `xmm0`.
    pub(super) fn float_from(&mut self, kind: Kind, a: Reg) {
        self.load_float(kind, a);
    }

    /// Leaves for the interpreter when the float in `xmm0` is a NaN.
    pub(super) fn exit_if_nan(&mut self, kind: Kind) {
        self.compare_float(kind, None);
        self.exit_if(P);
    }

    /// `movsd` or `movss [d + 8], xmm0`, and the tag.
    pub(super) fn store_float(&mut self, kind: Kind, d: Reg, tag: u8) {
        self.val(&[Self::float_prefix(kind), 0x0F, 0x11, 0x87], d);
        self.set_tag(d, tag);
    }

    /// `cvtsi2sd xmm0, qword [a + 8]`
    pub(super) fn whole_as_float(&mut self, a: Reg) {
        self.val(&[0xF2, 0x48, 0x0F, 0x2A, 0x87], a);
    }

    /// `cvtsd2ss xmm0, xmm0` or, from an `f32`, `cvtss2sd xmm0, xmm0`.
    pub(super) fn other_float(&mut self, from: Kind) {
        self.bytes
            .extend_from_slice(&[Self::float_prefix(from), 0x0F, 0x5A, 0xC0]);
    }

    /// `rax` takes the number in `i`. Leaves for the interpreter when it is
    /// not below the length of the vector in `a`.
    pub(super) fn below_length(&mut self, shape: exe::Shape, a: Reg, i: Reg) {
        // mov rdx, [a + 8]; mov rax, [i + 8]; cmp rax, [rdx + shape.len]; jae exit
        self.read(PART, Place::Frame(a), 8);
        self.result_from(i);
        self.bytes.extend_from_slice(&[0x48, 0x3B, 0x42, shape.len]);
        self.exit_if(HS);
    }

    /// `xmm0` takes the sum of the `f64`s in the vector in `a`.
    pub(super) fn sum(&mut self, shape: exe::Shape, a: Reg) {
        // mov rdx, [a + 8]; mov rcx, [rdx + shape.len]; mov rdx, [rdx + shape.ptr]
        self.read(PART, Place::Frame(a), 8);
        self.read_header(OTHER, PART, shape.len);
        self.read_header(PART, PART, shape.ptr);
        // xorpd xmm0, xmm0; test rcx, rcx; jz done
        self.bytes.extend_from_slice(&[0x66, 0x0F, 0x57, 0xC0]);
        self.bytes.extend_from_slice(&[0x48, 0x85, 0xC9]);
        let done = self.skip_near_if(EQ);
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
        self.one_less(OTHER);
        let back = (loop_top as isize) - ((self.bytes.len() + 2) as isize);
        self.bytes.extend_from_slice(&[0x75, back as i8 as u8]);
        self.near_goes_here(done);
    }

    /// `rax` takes the sum, difference or product of two `Nat`s, without a
    /// check that it fits.
    pub(super) fn wrapped(&mut self, p: Prim, a: Reg, b: Reg) {
        // add, sub or imul rax, [b]
        let code: &[u8] = match p {
            Prim::WrappingAdd => &[0x48, 0x03, 0x87],
            Prim::WrappingSub => &[0x48, 0x2B, 0x87],
            _ => &[0x48, 0x0F, 0xAF, 0x87],
        };
        self.result_from(a);
        self.val(code, b);
    }

    /// `mov rax, bits`
    pub(super) fn fixed(&mut self, bits: u64) {
        self.bytes.extend_from_slice(&[0x48, 0xB8]);
        self.bytes.extend_from_slice(&bits.to_le_bytes());
    }

    /// The number, float or `Bool` in `a` becomes the value of `d`.
    pub(super) fn moved_plain(&mut self, d: Reg, a: Reg, _: Kind, tag: u8) {
        self.result_from(a);
        self.store(d, tag);
    }

    /// `cmp byte [c + 8], want`
    pub(super) fn test_bool(&mut self, c: Reg, want: bool) {
        self.val(&[0x80, 0xBF], c);
        self.bytes.push(u8::from(want));
    }

    /// `mov rax, [i + 8]; cmp rax, [hi + 8]`
    pub(super) fn test_counter(&mut self, i: Reg, hi: Reg) {
        self.result_from(i);
        self.val(&[0x48, 0x3B, 0x87], hi);
    }

    /// `inc qword [i + 8]`: the counter is below the bound.
    pub(super) fn next(&mut self, i: Reg) {
        self.val(&[0x48, 0xFF, 0x87], i);
    }

    /// Leaves for the interpreter when no call is left to make here, or the
    /// new frame, which ends `reach` bytes from the start of this one, does
    /// not end inside the room.
    pub(super) fn room_or_exit(&mut self, reach: i32) {
        // cmp qword [r8 + 8], 0
        self.bytes
            .extend_from_slice(&[0x49, 0x83, 0x78, 0x08, 0x00]);
        self.exit_if(EQ);
        // lea rax, [rdi + reach]; cmp rax, [r8]
        self.bytes.extend_from_slice(&[0x48, 0x8D, 0x87]);
        self.bytes.extend_from_slice(&reach.to_le_bytes());
        self.bytes.extend_from_slice(&[0x49, 0x3B, 0x00]);
        self.exit_if(HI);
    }

    /// Calls the code of `callee` with the frame `shift` bytes further.
    pub(super) fn call_code(&mut self, shift: i32, callee: u32, d: Reg) {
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
        self.go_if(NE, To::Unwind(self.pc, callee, d));
        // inc qword [r8 + 8]
        self.bytes.extend_from_slice(&[0x49, 0xFF, 0x40, 0x08]);
    }

    /// `cmp qword [rdx + strong], with`, for the header `counted` found.
    fn test_count(&mut self, with: u8) {
        if let Some(shape) = self.shape {
            self.bytes
                .extend_from_slice(&[0x48, 0x83, 0x7A, shape.strong, with]);
        }
    }

    /// Whether nothing else refers to the value `counted` found: then `LS`.
    pub(super) fn test_last(&mut self) {
        self.test_count(0x01);
    }

    /// Whether the count `counted` found has no number after it: then `EQ`.
    pub(super) fn test_full(&mut self) {
        self.test_count(0xFF);
    }

    /// `inc` or `dec qword [rdx + strong]`
    pub(super) fn count(&mut self, more: bool) {
        if let Some(shape) = self.shape {
            let which = if more { 0x42 } else { 0x4A };
            self.bytes
                .extend_from_slice(&[0x48, 0xFF, which, shape.strong]);
        }
    }

    /// `mov qword [r + 8], 0`
    pub(super) fn zero(&mut self, r: Reg) {
        self.val(&[0x48, 0xC7, 0x87], r);
        self.bytes.extend_from_slice(&[0; 4]);
    }

    /// The element at the index in `i` is then at `[rdx + rax * 8]`, for
    /// `rdx` with the header of a vector. Leaves for the interpreter when
    /// the index is outside it.
    pub(super) fn element_at(&mut self, shape: exe::Shape, i: Reg) {
        // mov rax, [i + 8]; cmp rax, [rdx + len]: as unsigned numbers,
        // so an index below zero is outside too.
        self.result_from(i);
        self.bytes.extend_from_slice(&[0x48, 0x3B, 0x42, shape.len]);
        self.exit_if(HS);
        // mov rdx, [rdx + ptr]; lea rax, [rax + rax * 2]: an element is
        // three words.
        self.read_header(PART, PART, shape.ptr);
        self.bytes.extend_from_slice(&[0x48, 0x8D, 0x04, 0x40]);
    }

    /// `lea rdx, [rdx + rax * 8]`
    pub(super) fn point_at_element(&mut self) {
        self.bytes.extend_from_slice(&[0x48, 0x8D, 0x14, 0xC2]);
    }

    /// `rax` takes the number in the element. Leaves for the interpreter
    /// when it does not have the tag.
    pub(super) fn take_element(&mut self, tag: u8) {
        // cmp qword [rdx + rax * 8], tag
        self.bytes.extend_from_slice(&[0x48, 0x83, 0x3C, 0xC2, tag]);
        self.exit_if(NE);
        // mov rax, [rdx + rax * 8 + 8]
        self.bytes
            .extend_from_slice(&[0x48, 0x8B, 0x44, 0xC2, 0x08]);
    }

    /// `take_element` for the part `part` bytes after the one at `rdx`.
    pub(super) fn take_number(&mut self, part: u32, tag: u8) {
        self.bytes.extend_from_slice(&[0x48, 0x83, 0xBA]);
        self.bytes.extend_from_slice(&part.to_le_bytes());
        self.bytes.push(tag);
        self.exit_if(NE);
        self.bytes.extend_from_slice(&[0x48, 0x8B, 0x82]);
        self.bytes.extend_from_slice(&(part + 8).to_le_bytes());
    }

    /// `cmp qword [rdx + len], k`
    pub(super) fn test_length(&mut self, shape: exe::Shape, k: u32) {
        self.bytes.extend_from_slice(&[0x48, 0x81, 0x7A, shape.len]);
        self.bytes.extend_from_slice(&k.to_le_bytes());
    }

    /// `add rdx, part`
    pub(super) fn forward(&mut self, part: u32) {
        self.bytes.extend_from_slice(&[0x48, 0x81, 0xC2]);
        self.bytes.extend_from_slice(&part.to_le_bytes());
    }

    /// Whether the variant in `a` is variant `want`. Uses `eax`.
    pub(super) fn test_variant(&mut self, _: Temp, a: Reg, want: u32) {
        // mov eax, [a + 8]; cmp eax, want
        self.val(&[0x8B, 0x87], a);
        self.bytes.push(0x3D);
        self.bytes.extend_from_slice(&want.to_le_bytes());
    }

    /// `mov eax, pc; xor edx, edx; ret`.
    pub(super) fn leave(&mut self, pc: u32) {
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
    /// function, and returns 2 in `edx`. Never `None`, as it can be on ARM64.
    #[allow(clippy::unnecessary_wraps)]
    pub(super) fn unwind(&mut self, pc: u32, callee: u32, d: Reg) -> Option<()> {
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
        Some(())
    }

    /// Has the jump at `place`, whose distance is its last four bytes, go to
    /// `target`. `None` when it is too far.
    pub(super) fn reaches(&mut self, place: usize, target: usize) -> Option<()> {
        let distance = i32::try_from(target as i64 - (place as i64 + 4)).ok()?;
        self.bytes[place..place + 4].copy_from_slice(&distance.to_le_bytes());
        Some(())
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
