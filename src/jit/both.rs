//! What the assembler does for x86-64 (`x64.rs`) as for ARM64 (`a64.rs`): which
//! template an instruction has and which checks come in which order. The
//! two files write the machine code for each step.

use super::arch::{Cond, COUNT, EQ, GE, HI, HS, INTO, LS, MAX_CODE, NE, NUMBER, OTHER, PART, TAGS};
use super::{exe, Kind, Pass, To, LAST_PLAIN, MAX_CLEARED, SLOT};
use crate::ast::{BinOp, UnOp};
use crate::code::{Args, Code, Ins, Prim, Program};
use crate::ir::Reg;
use crate::value::Value;

/// Where a template finds a value or puts one.
#[derive(Clone, Copy)]
pub(super) enum Place {
    /// A register of this frame or of the one after it.
    Frame(Reg),
    /// Where the register `PART` is.
    Part,
    /// Where `PART` was at `keep_part`.
    Kept,
}

/// The machine code of one function as it is assembled.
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
    /// The four bytes at each place are a jump whose distance is yet to be
    /// set.
    pub(super) fixups: Vec<(usize, To)>,
    /// The instruction being assembled.
    pub(super) pc: u32,
    /// The registers this instruction has seen the tag of.
    pub(super) seen: Vec<(Reg, Option<u8>)>,
    /// The four bytes at each place are a call of the code of that
    /// function, whose distance is yet to be set.
    pub(super) calls: Vec<(usize, u32)>,
    /// Where the helpers are.
    pub(super) helpers: exe::Helpers,
}

impl Asm<'_> {
    pub(super) fn kind(&self, r: Reg) -> Kind {
        let mine = self.kinds.get(self.func as usize);
        let kind = mine.and_then(|kinds| kinds.get(r as usize));
        kind.copied().unwrap_or(Kind::Other)
    }

    /// The tag of a `for` counter and whether it is signed.
    fn counter(&self, i: Reg) -> Option<(u8, bool)> {
        match self.kind(i) {
            Kind::Int => Some((Value::TAG_INT, true)),
            Kind::Nat => Some((Value::TAG_NAT, false)),
            _ => None,
        }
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
            Ins::Get(d, a, k) => self.part(d, a, None, k),
            Ins::IsVariant(d, a, v) => self.is_variant(d, a, v),
            Ins::Payload(d, a, v, k) => self.part(d, a, Some(v), k),
            Ins::Prim(d, p, args) => self.prim(d, p, args),
            Ins::Check(c, _) if self.kind(c) == Kind::Bool => {
                self.guard(c, Value::TAG_BOOL);
                self.exit_unless(c);
                true
            }
            _ => self.branch(ins),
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
            self.same_bools(d, a, b, op == BinOp::Eq);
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

    /// Returns with 1 in the second register for results and every register of the frame an
    /// unwritten one. A number or a `Bool` is returned in the first; any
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
            self.result_from(r);
            self.unwritten(r);
        } else if r != 0 {
            self.copied(r, 0);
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

    /// Leaves for the interpreter when the condition holds.
    pub(super) fn exit_if(&mut self, cond: Cond) {
        self.go_if(cond, To::Exit(self.pc));
    }

    /// Leaves unless `r` holds a value with this tag.
    fn guard(&mut self, r: Reg, tag: u8) {
        if self.seen.contains(&(r, Some(tag))) {
            return;
        }
        self.test_tag(r, tag);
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
        self.test_tag(r, LAST_PLAIN);
        self.exit_if(HI);
        self.seen.push((r, None));
    }

    /// Stores the number at work as the value of `d` with this tag. `d` was
    /// guarded.
    pub(super) fn store(&mut self, d: Reg, tag: u8) {
        self.write(NUMBER, Place::Frame(d), 8);
        self.set_tag(d, tag);
    }

    pub(super) fn set_tag(&mut self, d: Reg, tag: u8) {
        if self.seen.contains(&(d, Some(tag))) {
            return;
        }
        self.write_tag(tag, Place::Frame(d));
        self.seen.retain(|(r, _)| *r != d);
        self.seen.push((d, Some(tag)));
    }

    fn un(&mut self, d: Reg, op: UnOp, a: Reg) -> bool {
        let kind = self.kind(a);
        let made = match op {
            UnOp::Neg => matches!(kind, Kind::Int | Kind::F64 | Kind::F32),
            UnOp::Not => kind == Kind::Bool,
        };
        let (Some(tag), true) = (kind.tag(), made) else {
            return false;
        };
        self.guard(a, tag);
        self.guard_plain(d);
        match kind {
            Kind::F64 | Kind::F32 => {
                self.float_from(kind, a);
                self.exit_if_nan(kind);
                self.negated_float(kind, d, a, tag);
                return true;
            }
            Kind::Bool => self.inverted(a),
            _ => self.negated(a),
        }
        self.store(d, tag);
        true
    }

    /// Built-ins with a template: `int_to_f64`, `f64_to_f32`, `f32_to_f64`,
    /// `nat`, `fin`, the `sum` of `f64`s and the wrapping arithmetic.
    fn prim(&mut self, d: Reg, p: Prim, args: Args) -> bool {
        let from = args.0 as usize;
        let Some(args) = self.code.args.get(from..from + args.1 as usize) else {
            return false;
        };
        match (p, args) {
            (Prim::Fin, &[a, i]) => {
                let Some(shape) = self.shape else {
                    return false;
                };
                self.guard(a, Value::TAG_AGG);
                self.guard(i, Value::TAG_NAT);
                self.guard_plain(d);
                self.below_length(shape, a, i);
                self.store(d, Value::TAG_NAT);
            }
            (Prim::WrappingAdd | Prim::WrappingSub | Prim::WrappingMul, &[a, b]) => {
                self.guard(a, Value::TAG_NAT);
                self.guard(b, Value::TAG_NAT);
                self.guard_plain(d);
                self.wrapped(p, a, b);
                self.store(d, Value::TAG_NAT);
            }
            (Prim::Sum, &[a]) if self.kind(d) == Kind::F64 => {
                let Some(shape) = self.shape else {
                    return false;
                };
                self.guard(a, Value::TAG_AGG);
                self.guard_plain(d);
                self.sum(shape, a);
                self.exit_if_nan(Kind::F64);
                self.store_float(Kind::F64, d, Value::TAG_F64);
            }
            (Prim::IntToF64, &[a]) => {
                self.guard(a, Value::TAG_INT);
                self.guard_plain(d);
                self.whole_as_float(a);
                self.store_float(Kind::F64, d, Value::TAG_F64);
            }
            (Prim::F64ToF32, &[a]) => self.float_to(d, a, Kind::F64, Kind::F32),
            (Prim::F32ToF64, &[a]) => self.float_to(d, a, Kind::F32, Kind::F64),
            (Prim::Nat, &[a]) => {
                self.guard(a, Value::TAG_NAT);
                self.guard_plain(d);
                self.result_from(a);
                self.store(d, Value::TAG_NAT);
            }
            _ => return false,
        }
        true
    }

    /// `d` takes the float in `a` in the other precision.
    fn float_to(&mut self, d: Reg, a: Reg, from: Kind, to: Kind) {
        let tag = |kind| match kind {
            Kind::F32 => Value::TAG_F32,
            _ => Value::TAG_F64,
        };
        self.guard(a, tag(from));
        self.guard_plain(d);
        self.float_from(from, a);
        self.exit_if_nan(from);
        self.other_float(from);
        self.store_float(to, d, tag(to));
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
        self.fixed(bits);
        self.store(d, tag);
        true
    }

    fn branch(&mut self, ins: Ins) -> bool {
        match ins {
            Ins::Jump(to) => self.go(To::Pc(to)),
            Ins::JumpIf(c, want, to) if self.kind(c) == Kind::Bool => {
                self.guard(c, Value::TAG_BOOL);
                self.test_bool(c, want);
                self.go_if(EQ, To::Pc(to));
            }
            Ins::ForTest(i, hi, to) if self.kind(i) == self.kind(hi) => {
                let Some((tag, signed)) = self.counter(i) else {
                    return false;
                };
                self.guard(i, tag);
                self.guard(hi, tag);
                self.test_counter(i, hi);
                self.go_if(if signed { GE } else { HS }, To::Pc(to));
            }
            Ins::ForNext(i, to) => {
                let Some((tag, _)) = self.counter(i) else {
                    return false;
                };
                self.guard(i, tag);
                self.next(i);
                self.go(To::Pc(to));
            }
            _ => return false,
        }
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
            self.copy_counted(shape, Place::Frame(a), Place::Frame(d));
            return true;
        };
        self.guard(a, tag);
        if let Some(shape) = self.shape {
            self.let_go(shape, Place::Frame(d));
        } else {
            self.guard_plain(d);
        }
        self.moved_plain(d, a, kind, tag);
        true
    }

    /// Makes `to` free to be written over without calling Rust `Drop`:
    /// it holds a plain value, or one with parts in a list that something
    /// else refers to too, whose count goes down by one. Leaves for the
    /// interpreter before any change when it holds neither.
    fn let_go(&mut self, shape: exe::Shape, to: Place) {
        if let Place::Frame(d) = to {
            let plain = |tag: &Option<u8>| tag.is_some_and(|tag| tag <= LAST_PLAIN);
            if self.seen.iter().any(|(r, tag)| *r == d && plain(tag)) {
                return;
            }
        }
        self.seen.clear();
        let (tag, header) = Self::letting_go(to);
        self.read(tag, to, 0);
        self.test(tag, LAST_PLAIN);
        let plain = self.skip_if(LS);
        self.test(tag, Value::TAG_AGG);
        let agg = self.skip_near_if(EQ);
        self.test(tag, Value::TAG_VARIANT);
        self.exit_if(NE);
        self.read(header, to, 16);
        let found = self.skip_near();
        self.near_goes_here(agg);
        self.read(header, to, 8);
        self.near_goes_here(found);
        self.read_header(COUNT, header, shape.strong);
        self.test(COUNT, 1);
        self.exit_if(LS);
        self.one_less(COUNT);
        self.write_header(COUNT, header, shape.strong);
        self.goes_here(plain);
    }

    /// Copies a value with parts in a list and counts it once more. What
    /// `to` holds is let go. Leaves for the interpreter before any change
    /// when `from` holds no such value, its count has no number after it,
    /// or `to` cannot be let go.
    fn copy_counted(&mut self, shape: exe::Shape, from: Place, to: Place) {
        self.seen.clear();
        self.read(TAGS, from, 0);
        self.test(TAGS, Value::TAG_AGG);
        let agg = self.skip_if(EQ);
        self.test(TAGS, Value::TAG_VARIANT);
        self.exit_if(NE);
        self.copy_with_tag(shape, Value::TAG_VARIANT, from, to);
        let done = self.skip();
        self.goes_here(agg);
        self.copy_with_tag(shape, Value::TAG_AGG, from, to);
        self.goes_here(done);
        self.seen.clear();
    }

    /// `copy_counted` for a value that has this tag.
    fn copy_with_tag(&mut self, shape: exe::Shape, tag: u8, from: Place, to: Place) {
        let variant = tag == Value::TAG_VARIANT;
        // Where the address of the header is: a variant has its number first.
        let at = if variant { 16 } else { 8 };
        let (header, number) = match (from, to) {
            (Place::Frame(_), Place::Frame(_)) if variant => (PART, NUMBER),
            _ => (NUMBER, OTHER),
        };
        self.read(header, from, at);
        self.read_header(COUNT, header, shape.strong);
        self.one_more_or_zero(COUNT);
        self.exit_if(EQ);
        self.let_go(shape, to);
        // Nothing leaves from here on.
        if let Place::Part = to {
            self.count_in_place(header, shape.strong);
        } else {
            self.read(header, from, at);
            self.read_header(COUNT, header, shape.strong);
            self.one_more(COUNT);
            self.write_header(COUNT, header, shape.strong);
        }
        if variant {
            self.read(number, from, 8);
            self.write(number, to, 8);
        }
        self.write(header, to, at);
        self.write_tag(tag, to);
    }

    /// The value of `v`, which has this tag or is counted, goes to the
    /// place of a part.
    fn put(&mut self, shape: exe::Shape, v: Reg, tag: Option<u8>) {
        let Some(tag) = tag else {
            self.copy_counted(shape, Place::Frame(v), Place::Part);
            return;
        };
        self.let_go(shape, Place::Part);
        self.read(INTO, Place::Frame(v), 8);
        self.write(INTO, Place::Part, 8);
        self.write_tag(tag, Place::Part);
    }

    /// Leaves for the interpreter when anything else refers to the value
    /// whose header `PART` has.
    fn alone(&mut self, shape: exe::Shape) {
        for count in [shape.strong, shape.weak] {
            self.test_header_one(count);
            self.exit_if(NE);
        }
    }

    /// The start of a template on the element of the vector in `a` at
    /// the index in `i`. Leaves for the interpreter when `a` holds no
    /// vector or the index is outside it, and with `unshared`, when
    /// anything else refers to the vector.
    fn element(&mut self, shape: exe::Shape, a: Reg, i: Reg, unshared: bool) -> bool {
        let Some((tag, _)) = self.counter(i) else {
            return false;
        };
        self.guard(i, tag);
        self.guard(a, Value::TAG_AGG);
        self.read(PART, Place::Frame(a), 8);
        if unshared {
            self.alone(shape);
        }
        self.element_at(shape, i);
        true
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
            self.take_element(tag);
            self.store(d, tag);
        } else {
            self.point_at_element();
            self.keep_part();
            self.copy_counted(shape, Place::Kept, Place::Frame(d));
        }
        true
    }

    /// The element at the index in `i` of the vector in `a` becomes the
    /// value of `v`, in place: only when the vector goes back to the
    /// register it came from.
    fn set_index(&mut self, d: Reg, a: Reg, i: Reg, v: Reg) -> bool {
        let (Some(shape), true) = (self.shape, d == a) else {
            return false;
        };
        let tag = self.kind(v).tag();
        if let Some(tag) = tag {
            self.guard(v, tag);
        }
        if !self.element(shape, a, i, true) {
            return false;
        }
        self.point_at_element();
        self.put(shape, v, tag);
        true
    }

    /// Where part `k` is from the first, in bytes: three words each.
    fn part_at(k: u32) -> Option<u32> {
        k.checked_mul(SLOT as u32).filter(|part| *part < 1 << 30)
    }

    /// `PART` goes from the header of a value to its parts. Leaves for the
    /// interpreter when it has `k` parts or fewer.
    fn parts(&mut self, shape: exe::Shape, k: u32) {
        self.test_length(shape, k);
        self.exit_if(LS);
        self.read_header(PART, PART, shape.ptr);
    }

    /// Native in-place COW `Ins::SetField(d, a, k, v)` when uniquely owned (`strong == 1 && weak == 1`).
    fn set_field(&mut self, d: Reg, a: Reg, k: u32, v: Reg) -> bool {
        let (Some(shape), true) = (self.shape, d == a) else {
            return false;
        };
        let Some(part) = Self::part_at(k) else {
            return false;
        };
        let tag = self.kind(v).tag();
        if let Some(tag) = tag {
            self.guard(v, tag);
        }
        self.guard(a, Value::TAG_AGG);
        self.read(PART, Place::Frame(a), 8);
        self.alone(shape);
        self.parts(shape, k);
        if part > 0 {
            self.forward(part);
        }
        self.put(shape, v, tag);
        true
    }

    /// `d` takes part `k` of the record or tuple in `a`, or of the variant
    /// there, which has to be variant `want`.
    fn part(&mut self, d: Reg, a: Reg, want: Option<u32>, k: u32) -> bool {
        let (Some(shape), true) = (self.shape, d != a) else {
            return false;
        };
        let Some(part) = Self::part_at(k) else {
            return false;
        };
        let tag = self.kind(d).tag();
        let holds = want.map_or(Value::TAG_AGG, |_| Value::TAG_VARIANT);
        self.guard(a, holds);
        if tag.is_some() {
            self.guard_plain(d);
        }
        if let Some(want) = want {
            self.test_variant(TAGS, a, want);
            self.exit_if(NE);
            self.read(PART, Place::Frame(a), 16);
        } else {
            self.read(PART, Place::Frame(a), 8);
        }
        self.parts(shape, k);
        if let Some(tag) = tag {
            self.take_number(part, tag);
            self.store(d, tag);
            return true;
        }
        if part > 0 {
            self.forward(part);
        }
        self.keep_part();
        self.copy_counted(shape, Place::Kept, Place::Frame(d));
        true
    }

    /// `d` takes the length of the vector in `a`.
    fn len(&mut self, d: Reg, a: Reg) -> bool {
        let (Some(shape), true) = (self.shape, d != a && self.kind(d) == Kind::Nat) else {
            return false;
        };
        self.guard(a, Value::TAG_AGG);
        self.guard_plain(d);
        self.read(PART, Place::Frame(a), 8);
        self.read_header(NUMBER, PART, shape.len);
        self.store(d, Value::TAG_NAT);
        true
    }

    /// Native `Ins::IsVariant(d, a, want)` on `#[repr(C, u64)] Value::Variant`.
    fn is_variant(&mut self, d: Reg, a: Reg, want: u32) -> bool {
        if self.kind(d) != Kind::Bool || d == a {
            return false;
        }
        self.guard(a, Value::TAG_VARIANT);
        self.guard_plain(d);
        self.test_variant(NUMBER, a, want);
        self.store_cond(d, EQ);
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
        self.room_or_exit(reach);
        match passed {
            Some(passed) => self.pass(&passed, d, mine),
            None => _ = self.helped(),
        }
        self.call_code(shift, callee, d);
        match ret.tag() {
            Some(result) => self.store(d, result),
            None => self.land(d, mine as Reg),
        }
        true
    }

    /// Puts the arguments of a call in the frame past this one, whose
    /// registers hold no reference.
    fn pass(&mut self, passed: &[Pass], d: Reg, mine: usize) {
        let mut held = Vec::new();
        for (arg, _, _) in passed.iter().filter(|(_, _, tag)| tag.is_none()) {
            self.counted(*arg, &mut held);
            self.test_full();
            held.push(self.skip_if(EQ));
        }
        for (arg, param, tag) in passed {
            let (arg, to) = (*arg, (mine + param) as Reg);
            if let Some(tag) = tag {
                self.read(NUMBER, Place::Frame(arg), 8);
                self.write(NUMBER, Place::Frame(to), 8);
                self.write_tag(*tag, Place::Frame(to));
                continue;
            }
            if arg != d {
                self.counted(arg, &mut held);
                self.count(true);
            }
            self.copied(arg, to);
            if arg == d {
                // `d` is written over with the result: its value is
                // given away and not counted twice.
                self.unwritten(arg);
            }
        }
        self.or_helped(&held);
    }

    /// Copies a value from a register to another. Neither counts it.
    fn copied(&mut self, from: Reg, to: Reg) {
        for word in [0, 8, 16] {
            self.read(NUMBER, Place::Frame(from), word);
            self.write(NUMBER, Place::Frame(to), word);
        }
    }

    /// Has the helper do this instruction for the jumps at `held`, and
    /// not for the code before.
    fn or_helped(&mut self, held: &[usize]) {
        if held.is_empty() {
            return;
        }
        let done = self.skip();
        for at in held {
            self.goes_here(*at);
        }
        self.helped();
        self.goes_here(done);
    }

    /// `r` holds an unwritten value; what it held was not counted.
    fn unwritten(&mut self, r: Reg) {
        self.write_tag(Value::TAG_BOOL, Place::Frame(r));
        self.zero(r);
    }

    /// Takes the value of `r` from the count of its references. Jumps,
    /// from the places it adds to `held`, when it is the last or not one
    /// this code counts.
    fn uncounted(&mut self, r: Reg, held: &mut Vec<usize>) {
        self.test_tag(r, LAST_PLAIN);
        let plain = self.skip_if(LS);
        self.counted(r, held);
        self.test_last();
        held.push(self.skip_if(LS));
        self.count(false);
        self.goes_here(plain);
    }

    /// Takes the value a call left in the first register past the frame,
    /// `mine`, to `d`. The helper does it when `d` holds a value that
    /// has to be let go.
    fn land(&mut self, d: Reg, mine: Reg) {
        self.test_tag(d, LAST_PLAIN);
        let held = self.skip_if(HI);
        self.copied(mine, d);
        self.unwritten(mine);
        let done = self.skip();
        self.goes_here(held);
        self.helper(self.helpers.landed);
        self.goes_here(done);
    }

    /// Has the helper clear the frame. It leaves the value in the first
    /// register, and from there a number or a `Bool` is the result.
    fn cleared_by_helper(&mut self, kind: Kind) {
        self.helped();
        if kind != Kind::Other {
            self.result_from(0);
            self.unwritten(0);
        }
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
            self.reaches(place, target as usize)?;
        }
        (self.bytes.len() <= MAX_CODE).then_some(at)
    }
}
