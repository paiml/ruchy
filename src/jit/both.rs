//! What the assembler does for x86-64 (`x64.rs`) as for ARM64 (`a64.rs`): which
//! template an instruction has and which checks come in which order. The
//! two files write the machine code for each step.

use super::{exe, Kind, Pass, To, MAX_CLEARED, MAX_CODE, SLOT};
use crate::ast::BinOp;
use crate::code::{Code, Ins, Program};
use crate::ir::Reg;
use crate::value::Value;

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
    pub(super) fn counter(&self, i: Reg) -> Option<(u8, bool)> {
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
    pub(super) fn passes(&self, regs: &[Reg], params: &[Reg], kinds: &[Kind]) -> Option<Vec<Pass>> {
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

    /// `d` takes part `k` of the record or tuple in `a`, or of the variant
    /// there, which has to be variant `want`.
    fn part(&mut self, d: Reg, a: Reg, want: Option<u32>, k: u32) -> bool {
        let (Some(shape), true) = (self.shape, d != a) else {
            return false;
        };
        // Where the part is from the first: three words each.
        let Some(part) = k.checked_mul(SLOT as u32).filter(|p| *p < 1 << 30) else {
            return false;
        };
        let tag = self.kind(d).tag();
        let holds = want.map_or(Value::TAG_AGG, |_| Value::TAG_VARIANT);
        self.guard(a, holds);
        if tag.is_some() {
            self.guard_plain(d);
        }
        self.parts_of(a, want);
        self.take_part(shape, d, k, part, tag);
        true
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
