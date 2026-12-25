//! The templates for arm64 Linux: what `jit` says of its templates
//! holds of these, instruction for instruction.
//!
//! The registers:
//!
//! | register | holds |
//! |---|---|
//! | `x10` | the frame |
//! | `x8` | what the code is given besides the frame (`exe::Ctx`) |
//! | `x0`, `x1` | a value at work; at a return, the result and how the code stopped |
//! | `x2`, `x3` | a vector and an index into it |
//! | `x13`, `x14`, `x15` | a tag, a second operand, a product or quotient |
//! | `x16` | a distance too long for one instruction |
//! | `x9`, `x11`, `x12` | the parts of a record as it is written |
//! | `x17` | the return address while a record is written |
//! | `d0`, `d1` | floats |
//!
//! All of them are registers a callee may change. A call keeps the
//! return address of its caller on the stack, 16 bytes for each call in
//! progress, and nothing else is put there.
//!
//! A float is loaded and stored directly in a scalar float register
//! (`d`/`s`), and one operation is made on it: no multiply and add are
//! made as one.

use super::both::Place;
use super::{exe, Asm, Kind, To, SLOT};
use crate::ast::BinOp;
use crate::code::Prim;
use crate::ir::Reg;
use crate::value::Value;

/// The entry, `mov x10, x0; mov x8, x2; br x1`, then the code that
/// writes a record from `w11`, `w0` and `w12`: `ldr x9, [x8, #16]`,
/// `str w11, [x9]`, `str w0, [x9, #4]`, `str w12, [x9, #8]`,
/// `add x9, x9, #12`, `str x9, [x8, #16]`, `ret`.
const START: [u32; 10] = [
    0xAA00_03EA,
    0xAA02_03E8,
    0xD61F_0020,
    0xF940_0909,
    0xB900_012B,
    0xB900_0520,
    0xB900_092C,
    0x9100_3129,
    0xF900_0909,
    0xD65F_03C0,
];
/// Where the code that writes a record starts.
const RECORD: usize = 12;
const _: () = assert!(std::mem::size_of::<exe::Rec>() == 12);

/// The code every program starts with.
pub(super) fn start() -> Vec<u8> {
    START.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// No code is longer than this: every jump and call then reaches.
pub(super) const MAX_CODE: usize = 1 << 27;

// The registers.
const A: u32 = 0;
const STOP: u32 = 1;
const VECTOR: u32 = 2;
const INDEX: u32 = 3;
const CTX: u32 = 8;
const FRAME: u32 = 10;
const FUNC: u32 = 11;
const DST: u32 = 12;
const TAG: u32 = 13;
const SECOND: u32 = 14;
const THIRD: u32 = 15;
const FAR: u32 = 16;
const ZERO: u32 = 31;

// Conditions.
pub(super) type Cond = u32;
pub(super) const EQ: u32 = 0x0;
pub(super) const NE: u32 = 0x1;
pub(super) const HS: u32 = 0x2;
const LO: u32 = 0x3;
const MI: u32 = 0x4;
const VS: u32 = 0x6;
pub(super) const HI: u32 = 0x8;
pub(super) const LS: u32 = 0x9;
pub(super) const GE: u32 = 0xA;
const LT: u32 = 0xB;
const GT: u32 = 0xC;
const LE: u32 = 0xD;

/// How many bytes a load or a store moves.
#[derive(Clone, Copy, PartialEq)]
enum Size {
    Byte,
    Word,
    Quad,
}

impl Size {
    /// The bytes as a power of two, and the instruction's bits for it.
    fn parts(self) -> (u32, u32) {
        match self {
            Size::Byte => (0, 0x0000_0000),
            Size::Word => (2, 0x8000_0000),
            Size::Quad => (3, 0xC000_0000),
        }
    }

    /// The bytes of the value of a register of this kind.
    fn of(kind: Kind) -> Size {
        if kind == Kind::F32 {
            Size::Word
        } else {
            Size::Quad
        }
    }
}

/// Sets the distance of the call at `place` to the code at `target`.
/// `None` when it is too far.
pub(super) fn link(bytes: &mut [u8], place: usize, target: usize) -> Option<()> {
    let word = 0x9400_0000 | far(place, target, 26)?;
    bytes
        .get_mut(place..place + 4)?
        .copy_from_slice(&word.to_le_bytes());
    Some(())
}

/// The distance from `place` to `target` in instructions, in a field of
/// `bits` bits. `None` when it does not fit.
fn far(place: usize, target: usize, bits: u32) -> Option<u32> {
    let distance = (i64::try_from(target).ok()? - i64::try_from(place).ok()?) / 4;
    let most = 1i64 << (bits - 1);
    (-most..most)
        .contains(&distance)
        .then_some(distance as u32 & ((1u32 << bits) - 1))
}

/// A register for work, by its number.
pub(super) type Temp = u32;
/// A number, a `Bool` or the bits of a float.
pub(super) const NUMBER: Temp = A;
/// The tag of a value that is copied, and a count of references.
pub(super) const TAGS: Temp = TAG;
pub(super) const COUNT: Temp = TAG;
/// A second number.
pub(super) const OTHER: Temp = SECOND;
/// A number on its way into a part.
pub(super) const INTO: Temp = A;
/// Where the parts of a value are.
pub(super) const PART: Temp = VECTOR;
/// The same, over code that changes `PART`.
const KEPT: Temp = THIRD;

impl Asm<'_> {
    /// Where the word `plus` bytes into the value at `place` is.
    fn at(place: Place, plus: usize) -> (u32, usize) {
        match place {
            // A frame is below 2^31 bytes: `compile` checks it, and `call`
            // checks two frames.
            Place::Frame(r) => (FRAME, r as usize * SLOT + plus),
            Place::Part => (PART, plus),
            Place::Kept => (KEPT, plus),
        }
    }

    /// `ldr reg, [place + plus]`
    pub(super) fn read(&mut self, reg: Temp, place: Place, plus: usize) {
        let (base, off) = Self::at(place, plus);
        self.access(false, Size::Quad, reg, base, off);
    }

    /// `str reg, [place + plus]`
    pub(super) fn write(&mut self, reg: Temp, place: Place, plus: usize) {
        let (base, off) = Self::at(place, plus);
        self.access(true, Size::Quad, reg, base, off);
    }

    /// The value at `place` takes the tag.
    pub(super) fn write_tag(&mut self, tag: u8, place: Place) {
        self.number(TAG, tag.into());
        self.write(TAG, place, 0);
    }

    /// `ldr reg, [base, #at]`: a word of the header at `base`.
    pub(super) fn read_header(&mut self, reg: Temp, base: Temp, at: u8) {
        self.access(false, Size::Quad, reg, base, at.into());
    }

    /// `str reg, [base, #at]`
    pub(super) fn write_header(&mut self, reg: Temp, base: Temp, at: u8) {
        self.access(true, Size::Quad, reg, base, at.into());
    }

    /// Whether the word at `at` of the header at `PART` is 1: then `EQ`.
    pub(super) fn test_header_one(&mut self, at: u8) {
        self.read_header(TAG, PART, at);
        self.cmp_imm(TAG, 1);
    }

    /// `cmp reg, #with`
    pub(super) fn test(&mut self, reg: Temp, with: u8) {
        self.cmp_imm(reg, with.into());
    }

    /// Compares the tag of `r`.
    pub(super) fn test_tag(&mut self, r: Reg, tag: u8) {
        self.read(TAG, Place::Frame(r), 0);
        self.cmp_imm(TAG, tag.into());
    }

    /// `add reg, reg, #1`
    pub(super) fn one_more(&mut self, reg: Temp) {
        self.word(0x9100_0400 | reg << 5 | reg);
    }

    /// `adds reg, reg, #1`: `EQ` for a count with no number after it.
    pub(super) fn one_more_or_zero(&mut self, reg: Temp) {
        self.word(0xB100_0400 | reg << 5 | reg);
    }

    /// `sub reg, reg, #1`
    pub(super) fn one_less(&mut self, reg: Temp) {
        self.word(0xD100_0400 | reg << 5 | reg);
    }

    /// Adds 1 to the word at `at` of the header at `base`.
    pub(super) fn count_in_place(&mut self, base: Temp, at: u8) {
        self.read_header(COUNT, base, at);
        self.one_more(COUNT);
        self.write_header(COUNT, base, at);
    }

    /// The registers with the tag and the header of a value that is let go.
    /// For one that is written to `Part` they are not those of the value
    /// that comes there.
    pub(super) fn letting_go(of: Place) -> (Temp, Temp) {
        match of {
            Place::Frame(_) => (TAG, PART),
            _ => (TAG, SECOND),
        }
    }

    /// `mov x15, x2`
    pub(super) fn keep_part(&mut self) {
        self.word(0xAA00_03E0 | PART << 16 | KEPT);
    }

    /// A jump, always, whose distance is set later.
    pub(super) fn go(&mut self, to: To) {
        self.fixups.push((self.bytes.len(), to));
        self.word(0x1400_0000);
    }

    /// A jump when the condition holds.
    pub(super) fn go_if(&mut self, cond: Cond, to: To) {
        self.fixups.push((self.bytes.len(), to));
        self.word(0x5400_0000 | cond);
    }

    /// A jump, always, to where `goes_here` is told. Gives its place.
    pub(super) fn skip(&mut self) -> usize {
        self.word(0x1400_0000);
        self.bytes.len() - 4
    }

    /// `skip` when the condition holds.
    pub(super) fn skip_if(&mut self, cond: Cond) -> usize {
        self.word(0x5400_0000 | cond);
        self.bytes.len() - 4
    }

    /// `skip`: no jump is shorter here.
    pub(super) fn skip_near(&mut self) -> usize {
        self.skip()
    }

    /// `skip_if`: no jump is shorter here.
    pub(super) fn skip_near_if(&mut self, cond: Cond) -> usize {
        self.skip_if(cond)
    }

    /// `goes_here` for `skip_near`.
    pub(super) fn near_goes_here(&mut self, at: usize) {
        self.goes_here(at);
    }

    /// Has the branch at `at` go to the next instruction written. It is a
    /// few words on.
    pub(super) fn goes_here(&mut self, at: usize) {
        let words = ((self.bytes.len() - at) / 4) as u32;
        assert!(words < 1 << 18, "a jump over more code than it can");
        // The distance starts at the first bit of `b`, and at the sixth of
        // `b.cond` and `cbz`.
        let bit = if self.bytes[at + 3] == 0x14 { 0 } else { 5 };
        let place = self.bytes[at..at + 4].iter_mut();
        for (byte, more) in place.zip((words << bit).to_le_bytes()) {
            *byte |= more;
        }
    }

    fn word(&mut self, word: u32) {
        self.bytes.extend_from_slice(&word.to_le_bytes());
    }

    /// `rd = bits`.
    fn number(&mut self, rd: u32, bits: u64) {
        // movz, then a movk for each other part that is not 0
        self.word(0xD280_0000 | ((bits & 0xFFFF) as u32) << 5 | rd);
        for part in 1..4u32 {
            let chunk = ((bits >> (16 * part)) & 0xFFFF) as u32;
            if chunk != 0 {
                self.word(0xF280_0000 | part << 21 | chunk << 5 | rd);
            }
        }
    }

    /// A load to `rt`, or a store of it, at `off` bytes from `base`.
    /// When `fp` is true, `rt` is a scalar float register (`s`/`d`).
    fn access_raw(&mut self, store: bool, fp: bool, size: Size, rt: u32, base: u32, off: usize) {
        let (scale, bits) = size.parts();
        let load = if store { 0 } else { 0x0040_0000 };
        let v = if fp { 0x0400_0000 } else { 0 };
        let scaled = off >> scale;
        if scaled << scale == off && scaled < 4096 {
            // ldr or str rt, [base, #off]
            self.word(0x3900_0000 | bits | v | load | (scaled as u32) << 10 | base << 5 | rt);
        } else {
            // ldr or str rt, [base, x16]
            self.number(FAR, off as u64);
            self.word(0x3820_6800 | bits | v | load | FAR << 16 | base << 5 | rt);
        }
    }

    /// A load to `rt`, or a store of it, at `off` bytes from `base`.
    fn access(&mut self, store: bool, size: Size, rt: u32, base: u32, off: usize) {
        self.access_raw(store, false, size, rt, base, off);
    }

    /// A load or a store at the place `plus` bytes into the register
    /// `slot` registers from the start of the frame. It can be a
    /// register of the frame after this one.
    fn slot(&mut self, store: bool, size: Size, rt: u32, slot: usize, plus: usize) {
        // A frame is below 2^31 bytes: `compile` checks it, and `call`
        // checks two frames.
        self.access(store, size, rt, FRAME, slot * SLOT + plus);
    }

    /// A direct float load or store at the value part of `r`.
    fn slot_float(&mut self, store: bool, kind: Kind, fd: u32, r: Reg) {
        self.access_raw(
            store,
            true,
            Size::of(kind),
            fd,
            FRAME,
            r as usize * SLOT + 8,
        );
    }

    /// `rt` takes the value of `r`.
    fn load(&mut self, size: Size, rt: u32, r: Reg) {
        self.slot(false, size, rt, r as usize, 8);
    }

    /// `cmp rn, #imm`, of 64 bits.
    fn cmp_imm(&mut self, rn: u32, imm: u32) {
        self.word(0xF100_001F | imm << 10 | rn << 5);
    }

    /// `cmp rn, rm`, of 64 bits.
    fn cmp(&mut self, rn: u32, rm: u32) {
        self.word(0xEB00_001F | rm << 16 | rn << 5);
    }

    /// Stores the condition as the `Bool` in `d`.
    pub(super) fn store_cond(&mut self, d: Reg, cond: u32) {
        // cset w0, cond
        self.word(0x1A9F_07E0 | (cond ^ 1) << 12 | A);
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
        match op {
            BinOp::Add | BinOp::Sub => {
                self.load(Size::Quad, A, a);
                self.load(Size::Quad, SECOND, b);
                // adds or subs x0, x0, x14
                let (code, carry) = if op == BinOp::Add {
                    (0xAB00_0000, HS)
                } else {
                    (0xEB00_0000, LO)
                };
                self.word(code | SECOND << 16 | A << 5 | A);
                self.exit_if(if signed { VS } else { carry });
            }
            BinOp::Mul => {
                self.load(Size::Quad, A, a);
                self.load(Size::Quad, SECOND, b);
                // smulh or umulh x15, x0, x14; mul x0, x0, x14
                let high = if signed { 0x9B40_7C00 } else { 0x9BC0_7C00 };
                self.word(high | SECOND << 16 | A << 5 | THIRD);
                self.word(0x9B00_7C00 | SECOND << 16 | A << 5 | A);
                if signed {
                    // cmp x15, x0, asr #63: the high half is the sign
                    // of the low half when the product fits.
                    self.word(0xEB80_001F | A << 16 | 63 << 10 | THIRD << 5);
                } else {
                    self.cmp_imm(THIRD, 0);
                }
                self.exit_if(NE);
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
        let k = div.trailing_zeros();
        self.load(Size::Quad, A, a);
        self.word(0x9340_FC00 | (63 << 16) | (A << 5) | THIRD);
        self.word(0x8B40_0000 | (THIRD << 16) | ((64 - k) << 10) | (A << 5) | THIRD);
        self.word(0x9340_FC00 | (k << 16) | (THIRD << 5) | THIRD);
        if op == BinOp::Rem {
            self.word(0xCB00_0000 | (THIRD << 16) | (k << 10) | (A << 5) | A);
        } else {
            self.word(0xAA00_03E0 | (THIRD << 16) | A);
        }
    }

    /// A division by a constant as a multiplication, or its remainder.
    fn by_magic(&mut self, op: BinOp, a: Reg, div: i64, (m, shift, add_n): (i64, u8, bool)) {
        self.load(Size::Quad, A, a);
        self.number(SECOND, m as u64);
        self.word(0x9B40_7C00 | (SECOND << 16) | (A << 5) | THIRD);
        if add_n {
            self.word(0x8B00_0000 | (A << 16) | (THIRD << 5) | THIRD);
        }
        if shift > 0 {
            self.word(0x9340_FC00 | (u32::from(shift) << 16) | (THIRD << 5) | THIRD);
        }
        self.word(0x8B40_FC00 | (THIRD << 16) | (THIRD << 5) | THIRD);
        if op == BinOp::Rem {
            self.number(SECOND, div as u64);
            self.word(0x9B00_8000 | (SECOND << 16) | (A << 10) | (THIRD << 5) | A);
        } else {
            self.word(0xAA00_03E0 | (THIRD << 16) | A);
        }
    }

    /// A division, or its remainder.
    fn divided(&mut self, op: BinOp, a: Reg, b: Reg, signed: bool) {
        self.load(Size::Quad, SECOND, b);
        self.cmp_imm(SECOND, 0);
        self.exit_if(EQ);
        if signed {
            // cmn x14, #1
            self.word(0xB100_041F | SECOND << 5);
            self.exit_if(EQ);
        }
        self.load(Size::Quad, A, a);
        // sdiv or udiv x15, x0, x14
        let divide = if signed { 0x9AC0_0C00 } else { 0x9AC0_0800 };
        self.word(divide | SECOND << 16 | A << 5 | THIRD);
        if op == BinOp::Rem {
            // msub x0, x15, x14, x0
            self.word(0x9B00_8000 | SECOND << 16 | A << 10 | THIRD << 5 | A);
        } else {
            // mov x0, x15
            self.word(0xAA00_03E0 | THIRD << 16 | A);
        }
    }

    /// The bit of a float instruction that says it is on an `f64`.
    fn double(kind: Kind) -> u32 {
        if kind == Kind::F64 {
            0x0040_0000
        } else {
            0
        }
    }

    /// The float register `fd` takes the value of `r` directly.
    fn load_float(&mut self, kind: Kind, fd: u32, r: Reg) {
        self.slot_float(false, kind, fd, r);
    }

    /// Compares the float registers `fn_` and `fm`.
    fn compare_float(&mut self, kind: Kind, fn_: u32, fm: u32) {
        self.word(0x1E20_2000 | Self::double(kind) | fm << 16 | fn_ << 5);
    }

    /// Float arithmetic. `false` when there is no template.
    pub(super) fn float(&mut self, kind: Kind, d: Reg, op: BinOp, a: Reg, b: Reg) -> bool {
        let code = match op {
            BinOp::Mul => 0x0800,
            BinOp::Div => 0x1800,
            BinOp::Add => 0x2800,
            BinOp::Sub => 0x3800,
            _ => return false,
        };
        self.load_float(kind, 0, a);
        self.load_float(kind, 1, b);
        // d0 = d0 op d1
        self.word(0x1E20_0000 | Self::double(kind) | 1 << 16 | code);
        // A NaN is not equal to itself: the interpreter makes it.
        self.compare_float(kind, 0, 0);
        self.exit_if(VS);
        self.slot_float(true, kind, 0, d);
        true
    }

    /// An order or an equality of two numbers of `kind`, as the
    /// condition to store.
    pub(super) fn compare(&mut self, kind: Kind, op: BinOp, a: Reg, b: Reg) -> u32 {
        let whole = |signed: u32, unsigned: u32| if kind == Kind::Int { signed } else { unsigned };
        if matches!(kind, Kind::Int | Kind::Nat) {
            self.load(Size::Quad, A, a);
            self.load(Size::Quad, SECOND, b);
            self.cmp(A, SECOND);
            return match op {
                BinOp::Eq => EQ,
                BinOp::Ne => NE,
                BinOp::Lt => whole(LT, LO),
                BinOp::Le => whole(LE, LS),
                BinOp::Gt => whole(GT, HI),
                _ => whole(GE, HS),
            };
        }
        self.load_float(kind, 0, a);
        self.load_float(kind, 1, b);
        self.compare_float(kind, 0, 1);
        // After a float compare each of these is false when either is
        // a NaN.
        match op {
            BinOp::Eq | BinOp::Ne => {
                // With a NaN the interpreter answers.
                self.exit_if(VS);
                if op == BinOp::Eq {
                    EQ
                } else {
                    NE
                }
            }
            BinOp::Lt => MI,
            BinOp::Le => LS,
            BinOp::Gt => GT,
            _ => GE,
        }
    }

    /// Leaves for the interpreter when the `Bool` in `c` is `false`.
    pub(super) fn exit_unless(&mut self, c: Reg) {
        self.load(Size::Byte, A, c);
        self.cmp_imm(A, 1);
        self.exit_if(NE);
    }

    /// Whether two `Bool`s are the same, or with `same` as `false`
    /// whether they are not.
    pub(super) fn same_bools(&mut self, d: Reg, a: Reg, b: Reg, same: bool) {
        self.load(Size::Byte, A, a);
        self.load(Size::Byte, SECOND, b);
        self.cmp(A, SECOND);
        self.store_cond(d, if same { EQ } else { NE });
    }

    /// The number in `r` as the result of the function.
    pub(super) fn result_from(&mut self, r: Reg) {
        self.load(Size::Quad, A, r);
    }

    /// Adds 1 to the calls the code may still have in progress, or
    /// takes 1 away.
    fn calls_left(&mut self, more: bool) {
        // ldr x13, [x8, #8]; add or sub x13, x13, #1; str x13, [x8, #8]
        self.access(false, Size::Quad, TAG, CTX, 8);
        let code = if more { 0x9100_0400 } else { 0xD100_0400 };
        self.word(code | TAG << 5 | TAG);
        self.access(true, Size::Quad, TAG, CTX, 8);
    }

    /// A call of the helper at `at` for this instruction, with the
    /// frame, the function, the instruction and the `Ctx`. `x10`, `x8`
    /// and `x30` are kept on the stack. The helper's answer is in `x0`.
    pub(super) fn helper(&mut self, at: u64) {
        // stp x10, x8, [sp, #-32]!; str x30, [sp, #16]
        self.word(0xA9BE_23EA);
        self.word(0xF900_0BFE);
        // mov x0, x10; mov w1, func; mov w2, pc; mov x3, x8
        self.word(0xAA0A_03E0);
        self.number(1, self.func.into());
        self.number(2, self.pc.into());
        self.word(0xAA08_03E3);
        // blr x16
        self.number(FAR, at);
        self.word(0xD63F_0200);
        // ldr x30, [sp, #16]; ldp x10, x8, [sp], #32
        self.word(0xF940_0BFE);
        self.word(0xA8C2_23EA);
        // The helper may have written any register.
        self.seen.clear();
    }

    /// An instruction the helper runs: leaves for the interpreter when
    /// the helper could not.
    pub(super) fn helped(&mut self) -> bool {
        self.helper(self.helpers.step);
        self.cmp_imm(A, 0);
        self.exit_if(NE);
        true
    }

    /// `mov w1, #1; ret`
    pub(super) fn returned(&mut self) {
        self.word(0x5280_0020 | STOP);
        self.word(0xD65F_03C0);
    }

    /// `x0 = -[a]`. Leaves for the interpreter when that does not fit.
    pub(super) fn negated(&mut self, a: Reg) {
        self.load(Size::Quad, A, a);
        // negs x0, x0
        self.word(0xEB00_03E0 | A << 16 | A);
        self.exit_if(VS);
    }

    /// The float in `d0`, which came from `a`, with the other sign becomes
    /// the value of `d`.
    pub(super) fn negated_float(&mut self, kind: Kind, d: Reg, _: Reg, tag: u8) {
        // fneg d0, d0 (or s0, s0)
        self.word(0x1E21_4000 | Self::double(kind));
        self.store_float(kind, d, tag);
    }

    /// `w0` is 1 when the `Bool` in `a` is `false`, else 0.
    pub(super) fn inverted(&mut self, a: Reg) {
        self.load(Size::Byte, A, a);
        // eor w0, w0, #1
        self.word(0x5200_0000 | A << 5 | A);
    }

    /// The float in `a` goes to `d0`.
    pub(super) fn float_from(&mut self, kind: Kind, a: Reg) {
        self.load_float(kind, 0, a);
    }

    /// Leaves for the interpreter when the float in `d0` is a NaN.
    pub(super) fn exit_if_nan(&mut self, kind: Kind) {
        self.compare_float(kind, 0, 0);
        self.exit_if(VS);
    }

    /// `d0` becomes the value of `d`.
    pub(super) fn store_float(&mut self, kind: Kind, d: Reg, tag: u8) {
        self.slot_float(true, kind, 0, d);
        self.set_tag(d, tag);
    }

    /// `d0` takes the `Int` in `a`.
    pub(super) fn whole_as_float(&mut self, a: Reg) {
        self.load(Size::Quad, A, a);
        // scvtf d0, x0
        self.word(0x9E62_0000 | A << 5);
    }

    /// `fcvt s0, d0` or, from an `f32`, `fcvt d0, s0`.
    pub(super) fn other_float(&mut self, from: Kind) {
        self.word(if from == Kind::F64 {
            0x1E62_4000
        } else {
            0x1E22_C000
        });
    }

    /// `x0` takes the number in `i`. Leaves for the interpreter when it is
    /// not below the length of the vector in `a`.
    pub(super) fn below_length(&mut self, shape: exe::Shape, a: Reg, i: Reg) {
        self.load(Size::Quad, VECTOR, a);
        self.read_header(TAG, VECTOR, shape.len);
        self.load(Size::Quad, A, i);
        self.cmp(A, TAG);
        self.exit_if(HS);
    }

    /// `d0` takes the sum of the `f64`s in the vector in `a`.
    pub(super) fn sum(&mut self, shape: exe::Shape, a: Reg) {
        self.load(Size::Quad, VECTOR, a);
        self.read_header(SECOND, VECTOR, shape.len);
        self.read_header(VECTOR, VECTOR, shape.ptr);
        // fmov d0, xzr (0.0)
        self.word(0x9E67_03E0);
        // cbz SECOND, done
        let done = self.bytes.len();
        self.word(0xB400_0000 | SECOND);
        let loop_top = self.bytes.len();
        self.access(false, Size::Quad, TAG, VECTOR, 0);
        self.cmp_imm(TAG, Value::TAG_F64.into());
        self.exit_if(NE);
        // ldr d1, [VECTOR, #8]
        self.word(0xFD40_0401 | VECTOR << 5);
        // fadd d0, d0, d1
        self.word(0x1E61_2800);
        // add VECTOR, VECTOR, #24
        self.word(0x9100_6000 | VECTOR << 5 | VECTOR);
        // subs SECOND, SECOND, #1
        self.word(0xF100_0400 | SECOND << 5 | SECOND);
        // b.ne loop_top
        let back_words = ((loop_top as isize - self.bytes.len() as isize) / 4) as i32;
        self.word(0x5400_0000 | (((back_words as u32) & 0x7_FFFF) << 5) | NE);
        self.goes_here(done);
    }

    /// `x0` takes the sum, difference or product of two `Nat`s, without a
    /// check that it fits.
    pub(super) fn wrapped(&mut self, p: Prim, a: Reg, b: Reg) {
        // add, sub or mul x0, x0, x14
        let code = match p {
            Prim::WrappingAdd => 0x8B00_0000,
            Prim::WrappingSub => 0xCB00_0000,
            _ => 0x9B00_7C00,
        };
        self.load(Size::Quad, A, a);
        self.load(Size::Quad, SECOND, b);
        self.word(code | SECOND << 16 | A << 5 | A);
    }

    /// `x0 = bits`
    pub(super) fn fixed(&mut self, bits: u64) {
        self.number(A, bits);
    }

    /// The number, float or `Bool` in `a` becomes the value of `d`.
    pub(super) fn moved_plain(&mut self, d: Reg, a: Reg, kind: Kind, tag: u8) {
        if matches!(kind, Kind::F64 | Kind::F32) {
            self.slot_float(false, kind, 0, a);
            self.store_float(kind, d, tag);
        } else {
            self.load(Size::Quad, A, a);
            self.store(d, tag);
        }
    }

    /// Whether the `Bool` in `c` is `want`: then `EQ`.
    pub(super) fn test_bool(&mut self, c: Reg, want: bool) {
        self.load(Size::Byte, A, c);
        // cmp w0, #want
        self.word(0x7100_001F | u32::from(want) << 10 | A << 5);
    }

    /// Compares the numbers in `i` and `hi`.
    pub(super) fn test_counter(&mut self, i: Reg, hi: Reg) {
        self.load(Size::Quad, A, i);
        self.load(Size::Quad, SECOND, hi);
        self.cmp(A, SECOND);
    }

    /// Adds 1 to the number in `i`: the counter is below the bound.
    pub(super) fn next(&mut self, i: Reg) {
        self.load(Size::Quad, A, i);
        self.one_more(A);
        self.write(A, Place::Frame(i), 8);
    }

    /// Leaves for the interpreter when no call is left to make here, or the
    /// new frame, which ends `reach` bytes from the start of this one, does
    /// not end inside the room.
    pub(super) fn room_or_exit(&mut self, reach: i32) {
        // ldr x13, [x8, #8]; cmp x13, #0
        self.access(false, Size::Quad, TAG, CTX, 8);
        self.cmp_imm(TAG, 0);
        self.exit_if(EQ);
        // add x14, x10, reach; ldr x13, [x8]; cmp x14, x13
        self.number(FAR, reach as u64);
        self.word(0x8B00_0000 | FAR << 16 | FRAME << 5 | SECOND);
        self.access(false, Size::Quad, TAG, CTX, 0);
        self.cmp(SECOND, TAG);
        self.exit_if(HI);
    }

    /// Calls the code of `callee` with the frame `shift` bytes further.
    pub(super) fn call_code(&mut self, shift: i32, callee: u32, d: Reg) {
        self.calls_left(false);
        // add x10, x10, shift; str x30, [sp, #-16]!; bl; ldr x30,
        // [sp], #16
        self.number(FAR, shift as u64);
        self.word(0x8B00_0000 | FAR << 16 | FRAME << 5 | FRAME);
        self.word(0xF81F_0FFE);
        self.calls.push((self.bytes.len(), callee));
        self.word(0x9400_0000);
        self.word(0xF841_07FE);
        // sub x10, x10, shift; cmp w1, #1
        self.number(FAR, shift as u64);
        self.word(0xCB00_0000 | FAR << 16 | FRAME << 5 | FRAME);
        self.word(0x7100_001F | 1 << 10 | STOP << 5);
        self.go_if(NE, To::Unwind(self.pc, callee, d));
        // `calls_left` keeps `x0`.
        self.calls_left(true);
    }

    /// Reads the count of references to the value in `r` into `x13`,
    /// and where its header is into `x2`. Jumps, from the places it
    /// adds to `held`, when that is not a value with parts in a list.
    pub(super) fn counted(&mut self, r: Reg, held: &mut Vec<usize>) {
        const { assert!(Value::TAG_VARIANT == Value::TAG_AGG + 1) };
        self.read(TAG, Place::Frame(r), 0);
        // sub x14, x13, #6; cmp x14, #1; b.hi held
        self.word(0xD100_0000 | u32::from(Value::TAG_AGG) << 10 | TAG << 5 | SECOND);
        self.cmp_imm(SECOND, 1);
        held.push(self.skip_if(HI));
        // The header of a variant is a word further than that of a
        // tuple: add x2, x10, x14, lsl #3
        self.word(0x8B00_0C00 | SECOND << 16 | FRAME << 5 | VECTOR);
        self.access(false, Size::Quad, VECTOR, VECTOR, r as usize * SLOT + 8);
        if let Some(shape) = self.shape {
            self.read_header(COUNT, PART, shape.strong);
        }
    }

    /// Whether nothing else refers to the value `counted` found: then `LS`.
    pub(super) fn test_last(&mut self) {
        self.cmp_imm(COUNT, 1);
    }

    /// Whether the count `counted` found has no number after it: then `EQ`.
    pub(super) fn test_full(&mut self) {
        // cmn x13, #1
        self.word(0xB100_041F | COUNT << 5);
    }

    /// Adds 1 to the count `counted` found, or takes 1 away.
    pub(super) fn count(&mut self, more: bool) {
        if more {
            self.one_more(COUNT);
        } else {
            self.one_less(COUNT);
        }
        if let Some(shape) = self.shape {
            self.write_header(COUNT, PART, shape.strong);
        }
    }

    /// The number of `r` is 0.
    pub(super) fn zero(&mut self, r: Reg) {
        self.write(ZERO, Place::Frame(r), 8);
    }

    /// `x2` with the header of a vector is then where the element at the
    /// index in `i` is. Leaves for the interpreter when the index is
    /// outside it.
    pub(super) fn element_at(&mut self, shape: exe::Shape, i: Reg) {
        // As unsigned numbers, so an index below zero is outside too.
        self.load(Size::Quad, INDEX, i);
        self.read_header(TAG, VECTOR, shape.len);
        self.cmp(INDEX, TAG);
        self.exit_if(HS);
        self.read_header(VECTOR, VECTOR, shape.ptr);
        // add x3, x3, x3, lsl #1; add x2, x2, x3, lsl #3: an element
        // is three words.
        self.word(0x8B00_0400 | INDEX << 16 | INDEX << 5 | INDEX);
        self.word(0x8B00_0C00 | INDEX << 16 | VECTOR << 5 | VECTOR);
    }

    /// Nothing to do: after `element_at`, `x2` is where the element is.
    pub(super) fn point_at_element(&mut self) {}

    /// `x0` takes the number in the element. Leaves for the interpreter
    /// when it does not have the tag.
    pub(super) fn take_element(&mut self, tag: u8) {
        self.take_number(0, tag);
    }

    /// `take_element` for the part `part` bytes after the one at `x2`.
    pub(super) fn take_number(&mut self, part: u32, tag: u8) {
        self.read(TAG, Place::Part, part as usize);
        self.cmp_imm(TAG, tag.into());
        self.exit_if(NE);
        self.read(A, Place::Part, part as usize + 8);
    }

    /// Compares the length in the header at `x2` with `k`.
    pub(super) fn test_length(&mut self, shape: exe::Shape, k: u32) {
        self.read_header(TAG, VECTOR, shape.len);
        self.number(SECOND, k.into());
        self.cmp(TAG, SECOND);
    }

    /// `x2` goes `part` bytes on.
    pub(super) fn forward(&mut self, part: u32) {
        self.number(SECOND, part.into());
        // add VECTOR, VECTOR, SECOND
        self.word(0x8B00_0000 | SECOND << 16 | VECTOR << 5 | VECTOR);
    }

    /// Whether the variant in `a`, which goes to `by`, is variant `want`.
    pub(super) fn test_variant(&mut self, by: Temp, a: Reg, want: u32) {
        self.load(Size::Word, by, a);
        self.number(SECOND, want.into());
        self.cmp(by, SECOND);
    }

    /// `mov w0, pc; mov w1, #0; ret`.
    pub(super) fn leave(&mut self, pc: u32) {
        self.number(A, pc.into());
        self.word(0x5280_0000 | STOP);
        self.word(0xD65F_03C0);
    }

    /// A call of the code that writes a record, which is behind this
    /// place. `None` when it is too far.
    fn record(&mut self) -> Option<()> {
        let place = self.bytes.len();
        self.word(0);
        link(&mut self.bytes, place, RECORD)
    }

    /// Where a call that did not return a value goes. The callee
    /// stopped at an instruction (`w1` is 0, the instruction is in
    /// `w0`) or with its own calls recorded (`w1` is 2). Writes a
    /// record for the callee in the first case, then one for this
    /// function, and returns 2 in `w1`.
    pub(super) fn unwind(&mut self, pc: u32, callee: u32, d: Reg) -> Option<()> {
        // mov x17, x30: a call of the code that writes a record
        // changes `x30`.
        self.word(0xAA1E_03F1);
        // cbnz w1, over the callee's record
        let over = self.bytes.len();
        self.word(0);
        // mov w11, callee; mov w12, #0
        self.number(FUNC, callee.into());
        self.word(0x5280_0000 | DST);
        self.record()?;
        let skipped = ((self.bytes.len() - over) / 4) as u32;
        self.bytes[over..over + 4]
            .copy_from_slice(&(0x3500_0000 | skipped << 5 | STOP).to_le_bytes());
        // mov w11, this function; mov w0, the next instruction; mov
        // w12, d
        self.number(FUNC, self.func.into());
        self.number(A, (u64::from(pc)) + 1);
        self.number(DST, d.into());
        self.record()?;
        // mov x30, x17; mov w1, #2; ret
        self.word(0xAA11_03FE);
        self.word(0x5280_0040 | STOP);
        self.word(0xD65F_03C0);
        Some(())
    }

    /// Has the branch at `place` go to `target`. `None` when it is too far.
    pub(super) fn reaches(&mut self, place: usize, target: usize) -> Option<()> {
        let bytes: [u8; 4] = self.bytes.get(place..place + 4)?.try_into().ok()?;
        let jump = u32::from_le_bytes(bytes);
        // b.cond has 19 bits of distance, b has 26
        let set = if jump >> 24 == 0x54 {
            jump | far(place, target, 19)? << 5
        } else {
            jump | far(place, target, 26)?
        };
        self.bytes[place..place + 4].copy_from_slice(&set.to_le_bytes());
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::link;

    #[test]
    fn a_call_that_is_too_far_is_not_made() {
        let mut bytes = [0u8; 12];
        assert_eq!(link(&mut bytes, 8, 0), Some(()));
        assert_eq!(bytes[8..], 0x97FF_FFFEu32.to_le_bytes());
        // 26 bits of distance, one of them the sign.
        let most = 1 << 27;
        assert_eq!(link(&mut bytes, 4, most), Some(()));
        assert_eq!(bytes[4..8], 0x95FF_FFFFu32.to_le_bytes());
        assert_eq!(link(&mut bytes, 0, most), None);
        assert_eq!(bytes[..4], [0; 4]);
    }
}
