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

use super::exe;
use super::{Kind, Pass, To, LAST_PLAIN, MAX_CLEARED, SLOT};
use crate::ast::{BinOp, UnOp};
use crate::code::{Args, Code, Ins, Prim, Program};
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
const MAX_CODE: usize = 1 << 27;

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
const EQ: u32 = 0x0;
const NE: u32 = 0x1;
const HS: u32 = 0x2;
const LO: u32 = 0x3;
const MI: u32 = 0x4;
const VS: u32 = 0x6;
const HI: u32 = 0x8;
const LS: u32 = 0x9;
const GE: u32 = 0xA;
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

/// The machine code of one function as it is assembled.
pub(super) struct Asm<'c> {
    pub prog: &'c Program,
    /// What the registers of each function hold.
    pub kinds: &'c [Vec<Kind>],
    /// What each function returns.
    pub rets: &'c [Kind],
    /// Where the parts of a vector are, when they are where the
    /// templates can use them.
    pub shape: Option<exe::Shape>,
    /// The function being assembled.
    pub func: u32,
    pub code: &'c Code,
    pub bytes: Vec<u8>,
    /// The instruction at each place is a jump whose distance is yet
    /// to be set.
    pub fixups: Vec<(usize, To)>,
    /// The instruction being assembled.
    pub pc: u32,
    /// The registers this instruction has seen the tag of.
    pub seen: Vec<(Reg, Option<u8>)>,
    /// The instruction at each place is a call of the code of that
    /// function, whose distance is yet to be set.
    pub calls: Vec<(usize, u32)>,
    /// Where the helpers are.
    pub helpers: exe::Helpers,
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

impl Asm<'_> {
    fn kind(&self, r: Reg) -> Kind {
        let mine = self.kinds.get(self.func as usize);
        let kind = mine.and_then(|kinds| kinds.get(r as usize));
        kind.copied().unwrap_or(Kind::Other)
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

    /// A jump, when the condition holds or always.
    fn jump(&mut self, cond: Option<u32>, to: To) {
        self.fixups.push((self.bytes.len(), to));
        // b.cond or b
        self.word(cond.map_or(0x1400_0000, |cond| 0x5400_0000 | cond));
    }

    /// Leaves for the interpreter when the condition holds.
    fn exit_if(&mut self, cond: u32) {
        self.jump(Some(cond), To::Exit(self.pc));
    }

    /// Leaves unless `r` holds a value with this tag.
    fn guard(&mut self, r: Reg, tag: u8) {
        if self.seen.contains(&(r, Some(tag))) {
            return;
        }
        self.slot(false, Size::Quad, TAG, r as usize, 0);
        self.cmp_imm(TAG, tag.into());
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
        self.slot(false, Size::Quad, TAG, r as usize, 0);
        self.cmp_imm(TAG, LAST_PLAIN.into());
        self.exit_if(HI);
        self.seen.push((r, None));
    }

    /// Stores `x0` as the value of `d` with this tag. `d` was guarded.
    fn store(&mut self, d: Reg, tag: u8) {
        self.slot(true, Size::Quad, A, d as usize, 8);
        self.set_tag(d, tag);
    }

    fn set_tag(&mut self, d: Reg, tag: u8) {
        if self.seen.contains(&(d, Some(tag))) {
            return;
        }
        self.number(TAG, tag.into());
        self.slot(true, Size::Quad, TAG, d as usize, 0);
        self.seen.retain(|(r, _)| *r != d);
        self.seen.push((d, Some(tag)));
    }

    /// Stores the condition as the `Bool` in `d`.
    fn store_cond(&mut self, d: Reg, cond: u32) {
        // cset w0, cond
        self.word(0x1A9F_07E0 | (cond ^ 1) << 12 | A);
        self.store(d, Value::TAG_BOOL);
    }

    /// `Int` or `Nat` arithmetic. `false` when there is no template.
    fn whole(&mut self, op: BinOp, a: Reg, b: Reg, signed: bool, const_div: Option<i64>) -> bool {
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
    fn float(&mut self, kind: Kind, d: Reg, op: BinOp, a: Reg, b: Reg) -> bool {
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
    fn compare(&mut self, kind: Kind, op: BinOp, a: Reg, b: Reg) -> u32 {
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
            self.load(Size::Byte, A, a);
            self.load(Size::Byte, SECOND, b);
            self.cmp(A, SECOND);
            self.store_cond(d, if op == BinOp::Eq { EQ } else { NE });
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
                self.load(Size::Quad, A, a);
                // negs x0, x0
                self.word(0xEB00_03E0 | A << 16 | A);
                self.exit_if(VS);
                self.store(d, Value::TAG_INT);
                true
            }
            (UnOp::Neg, kind @ (Kind::F64 | Kind::F32)) => {
                let tag = if kind == Kind::F64 {
                    Value::TAG_F64
                } else {
                    Value::TAG_F32
                };
                self.guard(a, tag);
                self.guard_plain(d);
                self.load_float(kind, 0, a);
                self.compare_float(kind, 0, 0);
                self.exit_if(VS);
                // fneg d0, d0 (or s0, s0)
                self.word(0x1E21_4000 | Self::double(kind));
                self.slot_float(true, kind, 0, d);
                self.set_tag(d, tag);
                true
            }
            (UnOp::Not, Kind::Bool) => {
                self.guard(a, Value::TAG_BOOL);
                self.guard_plain(d);
                self.load(Size::Byte, A, a);
                // eor w0, w0, #1
                self.word(0x5200_0000 | A << 5 | A);
                self.store(d, Value::TAG_BOOL);
                true
            }
            _ => false,
        }
    }

    /// `wrapping_add`, `wrapping_sub` or `wrapping_mul`: arithmetic on two
    /// `Nat`s without the check that the result fits.
    fn wrapping(&mut self, d: Reg, p: Prim, a: Reg, b: Reg) -> bool {
        // add, sub or mul x0, x0, x14
        let code = match p {
            Prim::WrappingAdd => 0x8B00_0000,
            Prim::WrappingSub => 0xCB00_0000,
            Prim::WrappingMul => 0x9B00_7C00,
            _ => return false,
        };
        self.guard(a, Value::TAG_NAT);
        self.guard(b, Value::TAG_NAT);
        self.guard_plain(d);
        self.load(Size::Quad, A, a);
        self.load(Size::Quad, SECOND, b);
        self.word(code | SECOND << 16 | A << 5 | A);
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
            self.load(Size::Quad, VECTOR, a);
            self.access(false, Size::Quad, TAG, VECTOR, shape.len.into());
            self.load(Size::Quad, A, i);
            self.cmp(A, TAG);
            self.exit_if(HS);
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
                self.load(Size::Quad, VECTOR, a);
                self.access(false, Size::Quad, SECOND, VECTOR, shape.len.into());
                self.access(false, Size::Quad, VECTOR, VECTOR, shape.ptr.into());
                // fmov d0, xzr (0.0)
                self.word(0x9E67_03E0);
                // cbz SECOND, done
                let cbz_done_at = self.bytes.len();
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
                // done: patch cbz
                let done_words = ((self.bytes.len() - cbz_done_at) / 4) as u32;
                let cbz_word = 0xB400_0000 | (done_words << 5) | SECOND;
                self.bytes[cbz_done_at..cbz_done_at + 4].copy_from_slice(&cbz_word.to_le_bytes());
                // Canonical NaN guard + store f64
                self.compare_float(Kind::F64, 0, 0);
                self.exit_if(VS);
                self.slot_float(true, Kind::F64, 0, d);
                self.set_tag(d, Value::TAG_F64);
                true
            }
            Prim::IntToF64 => {
                self.guard(a, Value::TAG_INT);
                self.guard_plain(d);
                self.load(Size::Quad, A, a);
                // scvtf d0, x0
                self.word(0x9E62_0000 | A << 5);
                self.slot_float(true, Kind::F64, 0, d);
                self.set_tag(d, Value::TAG_F64);
                true
            }
            Prim::F64ToF32 => {
                self.guard(a, Value::TAG_F64);
                self.guard_plain(d);
                self.load_float(Kind::F64, 0, a);
                self.compare_float(Kind::F64, 0, 0);
                self.exit_if(VS);
                // fcvt s0, d0
                self.word(0x1E62_4000);
                self.slot_float(true, Kind::F32, 0, d);
                self.set_tag(d, Value::TAG_F32);
                true
            }
            Prim::F32ToF64 => {
                self.guard(a, Value::TAG_F32);
                self.guard_plain(d);
                self.load_float(Kind::F32, 0, a);
                self.compare_float(Kind::F32, 0, 0);
                self.exit_if(VS);
                // fcvt d0, s0
                self.word(0x1E22_C000);
                self.slot_float(true, Kind::F64, 0, d);
                self.set_tag(d, Value::TAG_F64);
                true
            }
            Prim::Nat => {
                self.guard(a, Value::TAG_NAT);
                self.guard_plain(d);
                self.load(Size::Quad, A, a);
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
        self.number(A, bits);
        self.store(d, tag);
        true
    }

    fn moved(&mut self, d: Reg, a: Reg) -> bool {
        if d == a {
            return true;
        }
        let kind = self.kind(a);
        let Some(tag) = kind.tag() else {
            let Some(shape) = self.shape else {
                return false;
            };
            self.seen.clear();
            self.slot(false, Size::Quad, TAG, a as usize, 0);
            self.cmp_imm(TAG, Value::TAG_AGG.into());
            let beq_agg_at = self.bytes.len();
            self.word(0x5400_0000 | EQ);
            self.cmp_imm(TAG, Value::TAG_VARIANT.into());
            self.exit_if(NE);
            // Variant path: check a.strong != usize::MAX before touching d
            self.slot(false, Size::Quad, VECTOR, a as usize, 16);
            self.access(false, Size::Quad, TAG, VECTOR, shape.strong.into());
            self.word(0xB100_0400 | TAG << 5 | TAG);
            self.exit_if(EQ);
            // Release d (either plain or shared TAG_AGG with strong > 1)
            self.release_shared_agg_or_plain(d, shape);
            // Commit a.strong += 1
            self.slot(false, Size::Quad, VECTOR, a as usize, 16);
            self.access(false, Size::Quad, TAG, VECTOR, shape.strong.into());
            self.word(0x9100_0400 | TAG << 5 | TAG);
            self.access(true, Size::Quad, TAG, VECTOR, shape.strong.into());
            // Copy vtag ([a + 8] -> [d + 8]), AggRc ptr (VECTOR -> [d + 16]), tag = TAG_VARIANT
            self.load(Size::Quad, A, a);
            self.slot(true, Size::Quad, A, d as usize, 8);
            self.slot(true, Size::Quad, VECTOR, d as usize, 16);
            self.number(TAG, Value::TAG_VARIANT.into());
            self.slot(true, Size::Quad, TAG, d as usize, 0);
            let b_done_at = self.bytes.len();
            self.word(0x1400_0000);
            // agg_path:
            let agg_words = ((self.bytes.len() - beq_agg_at) / 4) as u32;
            let beq_word = 0x5400_0000 | (agg_words << 5) | EQ;
            self.bytes[beq_agg_at..beq_agg_at + 4].copy_from_slice(&beq_word.to_le_bytes());
            // Check a.strong != usize::MAX before touching d
            self.load(Size::Quad, A, a);
            self.access(false, Size::Quad, TAG, A, shape.strong.into());
            self.word(0xB100_0400 | TAG << 5 | TAG);
            self.exit_if(EQ);
            // Release d (either plain or shared TAG_AGG with strong > 1)
            self.release_shared_agg_or_plain(d, shape);
            // Commit a.strong += 1
            self.load(Size::Quad, A, a);
            self.access(false, Size::Quad, TAG, A, shape.strong.into());
            self.word(0x9100_0400 | TAG << 5 | TAG);
            self.access(true, Size::Quad, TAG, A, shape.strong.into());
            self.slot(true, Size::Quad, A, d as usize, 8);
            self.number(TAG, Value::TAG_AGG.into());
            self.slot(true, Size::Quad, TAG, d as usize, 0);
            // done:
            let done_words = ((self.bytes.len() - b_done_at) / 4) as u32;
            let b_word = 0x1400_0000 | done_words;
            self.bytes[b_done_at..b_done_at + 4].copy_from_slice(&b_word.to_le_bytes());
            self.seen.clear();
            return true;
        };
        self.guard(a, tag);
        if let Some(shape) = self.shape {
            self.release_shared_agg_or_plain(d, shape);
        } else {
            self.guard_plain(d);
        }
        if matches!(kind, Kind::F64 | Kind::F32) {
            self.slot_float(false, kind, 0, a);
            self.slot_float(true, kind, 0, d);
            self.set_tag(d, tag);
        } else {
            self.load(Size::Quad, A, a);
            self.store(d, tag);
        }
        true
    }

    /// Ensures register `d` can be overwritten without calling Rust `Drop`:
    /// either `[d] <= LAST_PLAIN`, or `[d] == TAG_AGG` with `strong > 1` (decremented inline).
    fn release_shared_agg_or_plain(&mut self, d: Reg, shape: super::exe::Shape) {
        if self
            .seen
            .iter()
            .any(|(r, t)| *r == d && t.is_some_and(|t| t <= LAST_PLAIN))
        {
            return;
        }
        self.seen.clear();
        self.slot(false, Size::Quad, TAG, d as usize, 0);
        self.cmp_imm(TAG, LAST_PLAIN.into());
        let bls_done = self.bytes.len();
        self.word(0x5400_0000 | LS);
        self.cmp_imm(TAG, Value::TAG_AGG.into());
        let beq_agg = self.bytes.len();
        self.word(0x5400_0000 | EQ);
        self.cmp_imm(TAG, Value::TAG_VARIANT.into());
        self.exit_if(NE);
        // Variant: load AggRc ptr from [d + 16] into VECTOR
        self.slot(false, Size::Quad, VECTOR, d as usize, 16);
        let b_dec = self.bytes.len();
        self.word(0x1400_0000);
        // agg_ptr:
        let agg_words = ((self.bytes.len() - beq_agg) / 4) as u32;
        let beq_word = 0x5400_0000 | (agg_words << 5) | EQ;
        self.bytes[beq_agg..beq_agg + 4].copy_from_slice(&beq_word.to_le_bytes());
        self.load(Size::Quad, VECTOR, d);
        // dec_strong:
        let dec_words = ((self.bytes.len() - b_dec) / 4) as u32;
        let b_word = 0x1400_0000 | dec_words;
        self.bytes[b_dec..b_dec + 4].copy_from_slice(&b_word.to_le_bytes());
        self.access(false, Size::Quad, TAG, VECTOR, shape.strong.into());
        self.cmp_imm(TAG, 1);
        self.exit_if(LS);
        // sub TAG, TAG, #1
        self.word(0xD100_0400 | TAG << 5 | TAG);
        self.access(true, Size::Quad, TAG, VECTOR, shape.strong.into());
        let done_words = ((self.bytes.len() - bls_done) / 4) as u32;
        let bls_word = 0x5400_0000 | (done_words << 5) | LS;
        self.bytes[bls_done..bls_done + 4].copy_from_slice(&bls_word.to_le_bytes());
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
            Ins::Jump(to) => self.jump(None, To::Pc(to)),
            Ins::JumpIf(c, want, to) if self.kind(c) == Kind::Bool => {
                self.guard(c, Value::TAG_BOOL);
                self.load(Size::Byte, A, c);
                // cmp w0, #want
                self.word(0x7100_001F | u32::from(want) << 10 | A << 5);
                self.jump(Some(EQ), To::Pc(to));
            }
            Ins::ForTest(i, hi, to) if self.kind(i) == self.kind(hi) => {
                let Some((tag, signed)) = self.counter(i) else {
                    return false;
                };
                self.guard(i, tag);
                self.guard(hi, tag);
                self.load(Size::Quad, A, i);
                self.load(Size::Quad, SECOND, hi);
                self.cmp(A, SECOND);
                self.jump(Some(if signed { GE } else { HS }), To::Pc(to));
            }
            Ins::ForNext(i, to) => {
                let Some((tag, _)) = self.counter(i) else {
                    return false;
                };
                self.guard(i, tag);
                // add x0, x0, #1: the counter is below the bound.
                self.load(Size::Quad, A, i);
                self.word(0x9100_0400 | A << 5 | A);
                self.slot(true, Size::Quad, A, i as usize, 8);
                self.jump(None, To::Pc(to));
            }
            _ => return false,
        }
        true
    }

    /// The template of the instruction. `false` when it has none; what
    /// was assembled of it is then taken away.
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
                self.load(Size::Byte, A, c);
                self.cmp_imm(A, 1);
                self.exit_if(NE);
                true
            }
            _ => self.branch(ins),
        }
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
    fn helper(&mut self, at: u64) {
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
        let (shift, reach) = (shift as u64, reach as u64);
        // Every check comes before the first write.
        for (arg, _, tag) in passed.iter().flatten() {
            if let Some(tag) = tag {
                self.guard(*arg, *tag);
            }
        }
        if ret != Kind::Other {
            self.guard_plain(d);
        }
        // ldr x13, [x8, #8]; cmp x13, #0: no call is left to make here.
        self.access(false, Size::Quad, TAG, CTX, 8);
        self.cmp_imm(TAG, 0);
        self.exit_if(EQ);
        // add x14, x10, reach; ldr x13, [x8]; cmp x14, x13: the new
        // frame has to end inside the room.
        self.number(FAR, reach);
        self.word(0x8B00_0000 | FAR << 16 | FRAME << 5 | SECOND);
        self.access(false, Size::Quad, TAG, CTX, 0);
        self.cmp(SECOND, TAG);
        self.exit_if(HI);
        match passed {
            Some(passed) => self.pass(&passed, d, mine),
            None => _ = self.helped(),
        }
        self.calls_left(false);
        // add x10, x10, shift; str x30, [sp, #-16]!; bl; ldr x30,
        // [sp], #16
        self.number(FAR, shift);
        self.word(0x8B00_0000 | FAR << 16 | FRAME << 5 | FRAME);
        self.word(0xF81F_0FFE);
        self.calls.push((self.bytes.len(), callee));
        self.word(0x9400_0000);
        self.word(0xF841_07FE);
        // sub x10, x10, shift; cmp w1, #1
        self.number(FAR, shift);
        self.word(0xCB00_0000 | FAR << 16 | FRAME << 5 | FRAME);
        self.word(0x7100_001F | 1 << 10 | STOP << 5);
        self.jump(Some(NE), To::Unwind(self.pc, callee, d));
        // `calls_left` keeps `x0`.
        self.calls_left(true);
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
            // cmn x13, #1: a count that has no number after it.
            self.word(0xB100_041F | TAG << 5);
            held.push(self.bytes.len());
            self.word(0x5400_0000 | EQ);
        }
        for (arg, param, tag) in passed {
            let (arg, to) = (*arg, mine + param);
            if let Some(tag) = tag {
                self.load(Size::Quad, A, arg);
                self.slot(true, Size::Quad, A, to, 8);
                self.number(TAG, (*tag).into());
                self.slot(true, Size::Quad, TAG, to, 0);
                continue;
            }
            if arg != d {
                self.counted(arg, &mut held);
                // add x13, x13, #1
                self.word(0x9100_0400 | TAG << 5 | TAG);
                self.strong(true);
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

    /// Reads the count of references to the value in `r` into `x13`,
    /// and where its header is into `x2`. Jumps, from the places it
    /// adds to `held`, when that is not a value with parts in a list.
    fn counted(&mut self, r: Reg, held: &mut Vec<usize>) {
        const { assert!(Value::TAG_VARIANT == Value::TAG_AGG + 1) };
        self.slot(false, Size::Quad, TAG, r as usize, 0);
        // sub x14, x13, #6; cmp x14, #1; b.hi held
        self.word(0xD100_0000 | u32::from(Value::TAG_AGG) << 10 | TAG << 5 | SECOND);
        self.cmp_imm(SECOND, 1);
        held.push(self.bytes.len());
        self.word(0x5400_0000 | HI);
        // The header of a variant is a word further than that of a
        // tuple: add x2, x10, x14, lsl #3
        self.word(0x8B00_0C00 | SECOND << 16 | FRAME << 5 | VECTOR);
        self.access(false, Size::Quad, VECTOR, VECTOR, r as usize * SLOT + 8);
        self.strong(false);
    }

    /// Reads into `x13`, or writes from it, the count of the header `x2`
    /// is at.
    fn strong(&mut self, store: bool) {
        if let Some(shape) = self.shape {
            self.access(store, Size::Quad, TAG, VECTOR, shape.strong.into());
        }
    }

    /// Copies a value from a register to another. Neither counts it.
    fn copied(&mut self, from: usize, to: usize) {
        for word in [0, 8, 16] {
            self.slot(false, Size::Quad, A, from, word);
            self.slot(true, Size::Quad, A, to, word);
        }
    }

    /// Has the helper do this instruction for the jumps at `held`, and
    /// not for the code before.
    fn or_helped(&mut self, held: &[usize]) {
        if held.is_empty() {
            return;
        }
        let done = self.bytes.len();
        self.word(0x1400_0000);
        for at in held {
            self.goes_here(*at, 5);
        }
        self.helped();
        self.goes_here(done, 0);
    }

    /// `r` holds an unwritten value; what it held was not counted.
    fn unwritten(&mut self, r: Reg) {
        self.number(TAG, Value::TAG_BOOL.into());
        self.slot(true, Size::Quad, TAG, r as usize, 0);
        self.slot(true, Size::Quad, ZERO, r as usize, 8);
    }

    /// Takes the value of `r` from the count of its references. Jumps,
    /// from the places it adds to `held`, when it is the last or not one
    /// this code counts.
    fn uncounted(&mut self, r: Reg, held: &mut Vec<usize>) {
        self.slot(false, Size::Quad, TAG, r as usize, 0);
        self.cmp_imm(TAG, LAST_PLAIN.into());
        let plain = self.bytes.len();
        self.word(0x5400_0000 | LS);
        self.counted(r, held);
        self.cmp_imm(TAG, 1);
        held.push(self.bytes.len());
        self.word(0x5400_0000 | LS);
        // sub x13, x13, #1
        self.word(0xD100_0400 | TAG << 5 | TAG);
        self.strong(true);
        self.goes_here(plain, 5);
    }

    /// Takes the value a call left in the first register past the frame,
    /// `mine`, to `d`. The helper does it when `d` holds a value that
    /// has to be let go.
    fn land(&mut self, d: Reg, mine: usize) {
        self.slot(false, Size::Quad, TAG, d as usize, 0);
        self.cmp_imm(TAG, LAST_PLAIN.into());
        let held = self.bytes.len();
        self.word(0x5400_0000 | HI);
        self.copied(mine, d as usize);
        self.unwritten(mine as Reg);
        let done = self.bytes.len();
        self.word(0x1400_0000);
        self.goes_here(held, 5);
        self.helper(self.helpers.landed);
        self.goes_here(done, 0);
    }

    /// Has the branch at `at`, whose distance starts at bit `bit`, go to
    /// the next instruction written. It is a few words on.
    fn goes_here(&mut self, at: usize, bit: u32) {
        let words = ((self.bytes.len() - at) / 4) as u32;
        assert!(words < 1 << 18, "a jump over more code than it can");
        for (byte, more) in self.bytes[at..at + 4]
            .iter_mut()
            .zip((words << bit).to_le_bytes())
        {
            *byte |= more;
        }
    }

    /// Returns with 1 in `w1` and every register of the frame an
    /// unwritten one. A number or a `Bool` is returned in `x0`; any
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
            self.load(Size::Quad, A, r);
            self.unwritten(r);
        } else if r != 0 {
            self.copied(r as usize, 0);
            self.unwritten(r);
        }
        self.returned();
        if !held.is_empty() {
            for at in held {
                self.goes_here(at, 5);
            }
            self.cleared_by_helper(kind);
            self.returned();
        }
        true
    }

    /// Has the helper clear the frame. It leaves the value in the first
    /// register, and from there a number or a `Bool` goes to `x0`.
    fn cleared_by_helper(&mut self, kind: Kind) {
        self.helped();
        if kind != Kind::Other {
            self.load(Size::Quad, A, 0);
            self.unwritten(0);
        }
    }

    /// `mov w1, #1; ret`
    fn returned(&mut self) {
        self.word(0x5280_0020 | STOP);
        self.word(0xD65F_03C0);
    }

    /// The start of a template on the element of the vector in `a` at
    /// the index in `i`: `x2` is then where the element is. Leaves for
    /// the interpreter when `a` holds no vector or the index is outside
    /// it, and with `unshared`, when anything else refers to the
    /// vector.
    fn element(&mut self, shape: exe::Shape, a: Reg, i: Reg, unshared: bool) -> bool {
        let Some((tag, _)) = self.counter(i) else {
            return false;
        };
        self.guard(i, tag);
        self.guard(a, Value::TAG_AGG);
        self.load(Size::Quad, VECTOR, a);
        if unshared {
            for count in [shape.strong, shape.weak] {
                self.access(false, Size::Quad, TAG, VECTOR, count.into());
                self.cmp_imm(TAG, 1);
                self.exit_if(NE);
            }
        }
        // As unsigned numbers, so an index below zero is outside too.
        self.load(Size::Quad, INDEX, i);
        self.access(false, Size::Quad, TAG, VECTOR, shape.len.into());
        self.cmp(INDEX, TAG);
        self.exit_if(HS);
        self.access(false, Size::Quad, VECTOR, VECTOR, shape.ptr.into());
        // add x3, x3, x3, lsl #1; add x2, x2, x3, lsl #3: an element
        // is three words.
        self.word(0x8B00_0400 | INDEX << 16 | INDEX << 5 | INDEX);
        self.word(0x8B00_0C00 | INDEX << 16 | VECTOR << 5 | VECTOR);
        true
    }

    /// Reads a `Value::TAG_AGG` or `Value::TAG_VARIANT` from `[VECTOR]` into register `d`
    /// (which may be plain or hold a shared `Value::TAG_AGG` with `strong > 1`),
    /// atomically checking source overflow and releasing `d` before committing.
    fn read_other_from_vector(&mut self, shape: super::exe::Shape, d: Reg) {
        self.seen.clear();
        // mov THIRD, VECTOR (orr THIRD, xzr, VECTOR)
        self.word(0xAA00_03E0 | VECTOR << 16 | THIRD);
        self.access(false, Size::Quad, TAG, THIRD, 0);
        self.cmp_imm(TAG, Value::TAG_AGG.into());
        let beq_agg = self.bytes.len();
        self.word(0x5400_0000 | EQ);
        self.cmp_imm(TAG, Value::TAG_VARIANT.into());
        self.exit_if(NE);
        // Variant: check source strong != usize::MAX before touching d
        self.access(false, Size::Quad, A, THIRD, 16);
        self.access(false, Size::Quad, TAG, A, shape.strong.into());
        self.word(0xB100_0400 | TAG << 5 | TAG);
        self.exit_if(EQ);
        // Release d (plain or shared TAG_AGG)
        self.release_shared_agg_or_plain(d, shape);
        // Commit source strong += 1 and store Variant into d
        self.access(false, Size::Quad, A, THIRD, 16);
        self.access(false, Size::Quad, TAG, A, shape.strong.into());
        self.word(0x9100_0400 | TAG << 5 | TAG);
        self.access(true, Size::Quad, TAG, A, shape.strong.into());
        self.access(false, Size::Quad, SECOND, THIRD, 8);
        self.slot(true, Size::Quad, SECOND, d as usize, 8);
        self.slot(true, Size::Quad, A, d as usize, 16);
        self.number(TAG, Value::TAG_VARIANT.into());
        self.slot(true, Size::Quad, TAG, d as usize, 0);
        let b_done = self.bytes.len();
        self.word(0x1400_0000);
        // agg_path:
        let agg_words = ((self.bytes.len() - beq_agg) / 4) as u32;
        let beq_word = 0x5400_0000 | (agg_words << 5) | EQ;
        self.bytes[beq_agg..beq_agg + 4].copy_from_slice(&beq_word.to_le_bytes());
        // Check source strong != usize::MAX before touching d
        self.access(false, Size::Quad, A, THIRD, 8);
        self.access(false, Size::Quad, TAG, A, shape.strong.into());
        self.word(0xB100_0400 | TAG << 5 | TAG);
        self.exit_if(EQ);
        // Release d (plain or shared TAG_AGG)
        self.release_shared_agg_or_plain(d, shape);
        // Commit source strong += 1 and store Agg into d
        self.access(false, Size::Quad, A, THIRD, 8);
        self.access(false, Size::Quad, TAG, A, shape.strong.into());
        self.word(0x9100_0400 | TAG << 5 | TAG);
        self.access(true, Size::Quad, TAG, A, shape.strong.into());
        self.slot(true, Size::Quad, A, d as usize, 8);
        self.number(TAG, Value::TAG_AGG.into());
        self.slot(true, Size::Quad, TAG, d as usize, 0);
        // done:
        let done_words = ((self.bytes.len() - b_done) / 4) as u32;
        let b_word = 0x1400_0000 | done_words;
        self.bytes[b_done..b_done + 4].copy_from_slice(&b_word.to_le_bytes());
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
            self.access(false, Size::Quad, TAG, VECTOR, 0);
            self.cmp_imm(TAG, tag.into());
            self.exit_if(NE);
            self.access(false, Size::Quad, A, VECTOR, 8);
            self.store(d, tag);
        } else {
            self.read_other_from_vector(shape, d);
        }
        true
    }

    /// The element at the index in `i` of the vector in `a` becomes the
    /// value of `v`, in place: only when the vector goes back to the
    /// register it came from.
    /// Writes a `Value::TAG_AGG` or `Value::TAG_VARIANT` from register `v` into the
    /// plain destination slot at `[VECTOR]`, incrementing `v`'s `AggRc` strong count inline.
    /// Releases a plain or shared (`strong > 1`) `Value::TAG_AGG` / `Value::TAG_VARIANT`
    /// in the destination slot at `[VECTOR]` without clobbering `A` or `VECTOR`.
    fn release_shared_at_vector(&mut self, shape: super::exe::Shape) {
        self.seen.clear();
        self.access(false, Size::Quad, TAG, VECTOR, 0);
        self.cmp_imm(TAG, LAST_PLAIN.into());
        let bls_done = self.bytes.len();
        self.word(0x5400_0000 | LS);
        self.cmp_imm(TAG, Value::TAG_AGG.into());
        let beq_agg = self.bytes.len();
        self.word(0x5400_0000 | EQ);
        self.cmp_imm(TAG, Value::TAG_VARIANT.into());
        self.exit_if(NE);
        // Variant: load AggRc ptr from [VECTOR + 16] into SECOND
        self.access(false, Size::Quad, SECOND, VECTOR, 16);
        let b_dec = self.bytes.len();
        self.word(0x1400_0000);
        // agg_ptr:
        let agg_words = ((self.bytes.len() - beq_agg) / 4) as u32;
        let beq_word = 0x5400_0000 | (agg_words << 5) | EQ;
        self.bytes[beq_agg..beq_agg + 4].copy_from_slice(&beq_word.to_le_bytes());
        self.access(false, Size::Quad, SECOND, VECTOR, 8);
        // dec_strong:
        let dec_words = ((self.bytes.len() - b_dec) / 4) as u32;
        let b_word = 0x1400_0000 | dec_words;
        self.bytes[b_dec..b_dec + 4].copy_from_slice(&b_word.to_le_bytes());
        self.access(false, Size::Quad, TAG, SECOND, shape.strong.into());
        self.cmp_imm(TAG, 1);
        self.exit_if(LS);
        // sub TAG, TAG, #1
        self.word(0xD100_0400 | TAG << 5 | TAG);
        self.access(true, Size::Quad, TAG, SECOND, shape.strong.into());
        let done_words = ((self.bytes.len() - bls_done) / 4) as u32;
        let bls_word = 0x5400_0000 | (done_words << 5) | LS;
        self.bytes[bls_done..bls_done + 4].copy_from_slice(&bls_word.to_le_bytes());
    }

    fn write_other_to_vector(&mut self, shape: super::exe::Shape, v: Reg) {
        self.seen.clear();
        self.slot(false, Size::Quad, TAG, v as usize, 0);
        self.cmp_imm(TAG, Value::TAG_AGG.into());
        let beq_agg = self.bytes.len();
        self.word(0x5400_0000 | EQ);
        self.cmp_imm(TAG, Value::TAG_VARIANT.into());
        self.exit_if(NE);
        // Variant: load ptr -> A; check strong != usize::MAX before mutating [VECTOR]
        self.slot(false, Size::Quad, A, v as usize, 16);
        self.access(false, Size::Quad, TAG, A, shape.strong.into());
        self.word(0xB100_0400 | TAG << 5 | TAG);
        self.exit_if(EQ);
        self.release_shared_at_vector(shape);
        // Commit atomically: inc strong, copy vtag + ptr + tag
        self.access(false, Size::Quad, TAG, A, shape.strong.into());
        self.word(0x9100_0400 | TAG << 5 | TAG);
        self.access(true, Size::Quad, TAG, A, shape.strong.into());
        self.load(Size::Quad, SECOND, v);
        self.access(true, Size::Quad, SECOND, VECTOR, 8);
        self.access(true, Size::Quad, A, VECTOR, 16);
        self.number(TAG, Value::TAG_VARIANT.into());
        self.access(true, Size::Quad, TAG, VECTOR, 0);
        let b_done = self.bytes.len();
        self.word(0x1400_0000);
        // agg_path:
        let agg_words = ((self.bytes.len() - beq_agg) / 4) as u32;
        let beq_word = 0x5400_0000 | (agg_words << 5) | EQ;
        self.bytes[beq_agg..beq_agg + 4].copy_from_slice(&beq_word.to_le_bytes());
        self.load(Size::Quad, A, v);
        self.access(false, Size::Quad, TAG, A, shape.strong.into());
        self.word(0xB100_0400 | TAG << 5 | TAG);
        self.exit_if(EQ);
        self.release_shared_at_vector(shape);
        self.access(false, Size::Quad, TAG, A, shape.strong.into());
        self.word(0x9100_0400 | TAG << 5 | TAG);
        self.access(true, Size::Quad, TAG, A, shape.strong.into());
        self.access(true, Size::Quad, A, VECTOR, 8);
        self.number(TAG, Value::TAG_AGG.into());
        self.access(true, Size::Quad, TAG, VECTOR, 0);
        // done:
        let done_words = ((self.bytes.len() - b_done) / 4) as u32;
        let b_word = 0x1400_0000 | done_words;
        self.bytes[b_done..b_done + 4].copy_from_slice(&b_word.to_le_bytes());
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
            self.release_shared_at_vector(shape);
            self.load(Size::Quad, A, v);
            self.access(true, Size::Quad, A, VECTOR, 8);
            self.number(TAG, tag.into());
            self.access(true, Size::Quad, TAG, VECTOR, 0);
        } else {
            if !self.element(shape, a, i, true) {
                return false;
            }
            self.write_other_to_vector(shape, v);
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
        self.load(Size::Quad, VECTOR, a);
        for count in [shape.strong, shape.weak] {
            self.access(false, Size::Quad, TAG, VECTOR, count.into());
            self.cmp_imm(TAG, 1);
            self.exit_if(NE);
        }
        self.access(false, Size::Quad, TAG, VECTOR, shape.len.into());
        self.number(SECOND, k.into());
        self.cmp(TAG, SECOND);
        self.exit_if(LS);
        self.access(false, Size::Quad, VECTOR, VECTOR, shape.ptr.into());
        if part > 0 {
            self.number(SECOND, part.into());
            self.word(0x8B00_0000 | SECOND << 16 | VECTOR << 5 | VECTOR);
        }
        if let Some(tag) = v_tag {
            self.release_shared_at_vector(shape);
            self.load(Size::Quad, A, v);
            self.access(true, Size::Quad, A, VECTOR, 8);
            self.number(TAG, tag.into());
            self.access(true, Size::Quad, TAG, VECTOR, 0);
        } else {
            self.write_other_to_vector(shape, v);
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
        self.load(Size::Quad, VECTOR, a);
        self.access(false, Size::Quad, A, VECTOR, shape.len.into());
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
        // Leaves when the value has `k` parts or fewer.
        self.load(Size::Quad, VECTOR, a);
        self.access(false, Size::Quad, TAG, VECTOR, shape.len.into());
        self.number(SECOND, k.into());
        self.cmp(TAG, SECOND);
        self.exit_if(LS);
        self.access(false, Size::Quad, VECTOR, VECTOR, shape.ptr.into());
        if !is_agg {
            self.access(false, Size::Quad, TAG, VECTOR, part as usize);
            self.cmp_imm(TAG, tag.into());
            self.exit_if(NE);
            self.access(false, Size::Quad, A, VECTOR, part as usize + 8);
            self.store(d, tag);
        } else {
            if part > 0 {
                self.number(SECOND, part.into());
                // add VECTOR, VECTOR, SECOND
                self.word(0x8B00_0000 | SECOND << 16 | VECTOR << 5 | VECTOR);
            }
            self.read_other_from_vector(shape, d);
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
        self.load(Size::Word, A, a);
        self.number(SECOND, want.into());
        self.cmp(A, SECOND);
        self.store_cond(d, EQ);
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
        self.load(Size::Word, TAG, a);
        self.number(SECOND, want.into());
        self.cmp(TAG, SECOND);
        self.exit_if(NE);
        self.access(false, Size::Quad, VECTOR, FRAME, a as usize * SLOT + 16);
        self.access(false, Size::Quad, TAG, VECTOR, shape.len.into());
        self.number(SECOND, k.into());
        self.cmp(TAG, SECOND);
        self.exit_if(LS);
        self.access(false, Size::Quad, VECTOR, VECTOR, shape.ptr.into());
        if !is_agg {
            self.access(false, Size::Quad, TAG, VECTOR, part as usize);
            self.cmp_imm(TAG, tag.into());
            self.exit_if(NE);
            self.access(false, Size::Quad, A, VECTOR, part as usize + 8);
            self.store(d, tag);
        } else {
            if part > 0 {
                self.number(SECOND, part.into());
                // add VECTOR, VECTOR, SECOND
                self.word(0x8B00_0000 | SECOND << 16 | VECTOR << 5 | VECTOR);
            }
            self.read_other_from_vector(shape, d);
        }
        true
    }

    /// `mov w0, pc; mov w1, #0; ret`.
    fn leave(&mut self, pc: u32) {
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
    fn unwind(&mut self, pc: u32, callee: u32, d: Reg) -> Option<()> {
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
    /// code starts and whether it has a template. `None` when a jump
    /// would be too long.
    pub(super) fn assembled(&mut self) -> Option<Vec<(u32, bool)>> {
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
                    self.unwind(pc, callee, d)?;
                    stub
                }
            };
            let bytes: [u8; 4] = self.bytes.get(place..place + 4)?.try_into().ok()?;
            let jump = u32::from_le_bytes(bytes);
            // b.cond has 19 bits of distance, b has 26
            let set = if jump >> 24 == 0x54 {
                jump | far(place, target as usize, 19)? << 5
            } else {
                jump | far(place, target as usize, 26)?
            };
            self.bytes[place..place + 4].copy_from_slice(&set.to_le_bytes());
        }
        (self.bytes.len() <= MAX_CODE).then_some(at)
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
