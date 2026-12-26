//! Writes a Ruchy definition as Rust that builds a kernel for an NVIDIA
//! GPU, with the PTX builder of `aprender-gpu`.
//!
//! The last parameter is a `Nat`: thread `i` stores what the definition
//! gives for `i` as element `i` of the output. Whole numbers are 32 bits
//! wide there. Where the interpreter faults, or a number does not fit, the
//! kernel sets a flag instead of storing a result: it never gives another
//! result than the interpreter.

use crate::ast::{BinOp, UnOp};
use crate::ir::{Const, Func, Op, Reg};
use crate::ordered::Map;
use crate::regs::{RegMap, RegSet};
use crate::types::Ty;
use std::collections::{HashMap, HashSet};
use std::fmt::{Arguments, Display, Write as _};

/// The style in the mark.
pub(super) const STYLE: &str = "ptx";

/// The body of a function that returns the kernel of `f`.
pub(super) fn body(f: &Func) -> Result<String, String> {
    if !f.ensures.is_empty() {
        return Err("`ensures` cannot be written for a GPU yet".into());
    }
    let index = f.params.last().filter(|r| f.regs[**r as usize] == Ty::Nat);
    let index = *index.ok_or("the last parameter must be a `Nat`: the element to compute")?;
    if f.ret != Ty::F32 {
        return Err(format!("a kernel gives an `f32`, not `{}`", f.ret));
    }
    let mut w = Writer::new(f);
    let mut declared = String::new();
    let mut loads = Vec::new();
    for (n, reg) in f.params.iter().enumerate().filter(|(_, r)| **r != index) {
        for (part, ty) in w.param(n, *reg)? {
            declared += &format!(".param(PtxType::{}, {part:?})\n", ty.to_uppercase());
            loads.push((format!("p_{part}"), ty, part));
        }
    }
    w.names.insert(index, "i".into());
    for cond in &f.requires {
        w.list(&cond.ops)?;
        let holds = w.name(cond.holds)?;
        w.line(format_args!("k.branch_if_not({holds}, \"fault\");"));
    }
    w.list(&f.body)?;
    let mut out = format!("PtxKernel::new({:?})\n{declared}", f.name);
    out += ".param(PtxType::U64, \"out\")\n.param(PtxType::U32, \"out_len\")\n";
    out += ".param(PtxType::U64, \"flag\")\n.build(|k| {\n";
    out += "let group = k.special_reg(PtxReg::CtaIdX);\n";
    out += "let size = k.special_reg(PtxReg::NtidX);\n";
    out += "let thread = k.special_reg(PtxReg::TidX);\n";
    out += "let i = k.mad_lo_u32(group, size, thread);\n";
    out += "let out_len = k.load_param_u32(\"out_len\");\n";
    out += "let extra = k.setp_ge_u32(i, out_len);\nk.branch_if(extra, \"done\");\n";
    for (name, ty, part) in loads {
        if w.used.contains(&name) {
            out += &format!("let {name} = k.load_param_{ty}({part:?});\n");
        }
    }
    out += &w.out;
    out += "k.label(\"done\");\nk.ret();\nk.label(\"fault\");\n";
    out += "let flag = k.load_param_u64(\"flag\");\nlet one = k.mov_u32_imm(1);\n";
    out += "k.st_global_u32(flag, one);\nk.ret();\n})\n";
    Ok(out)
}

/// A loop `while at < stop` that adds `step` to `at` at the end of each
/// turn and reads elements `at`.
struct Stride {
    at: Reg,
    stop: Reg,
    step: u32,
    slices: Vec<Reg>,
    /// The register with the next `at`.
    next: Option<Reg>,
    /// Where the test `at < stop` and the way out are in the body, which a
    /// `for` does not have.
    test: Option<usize>,
}

/// How many turns of a loop stand in one: a GPU then reads that many
/// elements at once, where each read alone would wait for the one before.
const WIDE: u32 = 8;

/// A body with more operations than this stands once.
const LONG: u32 = 32;

struct Writer<'a> {
    f: &'a Func,
    writes: Vec<u32>,
    /// The registers that always hold this number.
    known: Map<Reg, Const>,
    /// The registers that are another name for a slice of the parameters.
    slices: RegMap<String>,
    names: RegMap<String>,
    /// The names of parameters that the kernel reads.
    used: HashSet<String>,
    /// A slice and a register that is less than its length.
    inside: Vec<(String, Reg)>,
    /// The sums that fit.
    fits: RegSet,
    /// An element that was read on every way to here, and the kernel register
    /// with it: NVIDIA's compiler reads it again when a branch is between.
    read: Map<(String, Reg), String>,
    /// Where a `Break` goes, for each block and loop around.
    ends: Vec<String>,
    count: u32,
    labels: u32,
    out: String,
}

/// Every operation of `ops`, also within others.
fn each<'o>(ops: &'o [Op], see: &mut impl FnMut(&'o Op)) {
    for op in ops {
        see(op);
        for ops in crate::rust::inner(op) {
            each(ops, see);
        }
    }
}

impl<'a> Writer<'a> {
    fn new(f: &'a Func) -> Self {
        let mut w = Writer {
            f,
            writes: vec![0; f.regs.len()],
            known: Map::new(),
            slices: HashMap::default(),
            names: HashMap::default(),
            used: HashSet::default(),
            inside: Vec::new(),
            fits: HashSet::default(),
            read: Map::new(),
            ends: Vec::new(),
            count: 0,
            labels: 0,
            out: String::new(),
        };
        let lists = f.requires.iter().map(|c| &c.ops).chain([&f.body]);
        for ops in lists.clone() {
            each(ops, &mut |op| {
                let dst = crate::verify::parts(op).0;
                dst.into_iter().for_each(|r| w.writes[r as usize] += 1);
            });
        }
        for ops in lists {
            each(ops, &mut |op| w.learn(op));
        }
        w
    }

    /// Notes a register that is written once, as a constant.
    fn learn(&mut self, op: &Op) {
        let (reg, value) = match op {
            Op::Const(reg, value) => (*reg, value.clone()),
            Op::Prim(reg, name, args) if name == "f64_to_f32" => {
                match args.first().and_then(|a| self.known.get(a)) {
                    Some(Const::F64(x)) => (*reg, Const::F32(*x as f32)),
                    _ => return,
                }
            }
            _ => return,
        };
        if self.writes[reg as usize] == 1 {
            self.known.insert(reg, value);
        }
    }

    /// The kernel parameters for one parameter: name and type.
    fn param(&mut self, n: usize, reg: Reg) -> Result<Vec<(String, &'static str)>, String> {
        let ty = &self.f.regs[reg as usize];
        let name = format!("x{n}");
        Ok(match ty {
            Ty::Vec(item, _) if **item == Ty::F32 => {
                self.slices.insert(reg, name.clone());
                vec![(name.clone(), "u64"), (format!("{name}_len"), "u32")]
            }
            Ty::Nat | Ty::F32 => {
                self.names.insert(reg, format!("p_{name}"));
                vec![(name, if *ty == Ty::Nat { "u32" } else { "f32" })]
            }
            ty => return Err(cannot(&format!("a parameter of type `{ty}`"))),
        })
    }

    fn line(&mut self, text: Arguments) {
        let _ = writeln!(self.out, "{text}");
    }

    fn label(&mut self) -> u32 {
        self.labels += 1;
        self.labels
    }

    /// `let vN = k.…;`, and its name.
    fn bind(&mut self, call: &str) -> String {
        self.count += 1;
        let name = format!("v{}", self.count);
        self.line(format_args!("let {name} = k.{call};"));
        name
    }

    /// `let vN = k.op(args);`, and its name.
    fn set(&mut self, op: &str, args: &[&dyn Display]) -> String {
        let mut call = format!("{op}(");
        for (n, arg) in args.iter().enumerate() {
            let _ = write!(call, "{}{arg}", if n == 0 { "" } else { ", " });
        }
        call.push(')');
        self.bind(&call)
    }

    fn fault_if(&mut self, op: &str, args: &[&dyn Display]) {
        let p = self.set(op, args);
        self.line(format_args!("k.branch_if({p}, \"fault\");"));
    }

    fn nat(&self, reg: Reg) -> Result<Option<u32>, String> {
        match self.known.get(&reg) {
            Some(Const::Nat(n)) => narrow(*n).map(Some),
            _ => Ok(None),
        }
    }

    /// A new kernel register with a constant.
    fn constant(&mut self, value: &Const) -> Result<String, String> {
        let call = match value {
            Const::Nat(n) => format!("mov_u32_imm({})", narrow(*n)?),
            Const::F32(x) if x.is_finite() => format!("mov_f32_imm({x:?})"),
            Const::F32(x) => format!("mov_f32_imm(f32::from_bits({:#x}))", x.to_bits()),
            Const::Bool(b) => {
                let number = self.set("mov_u32_imm", &[&u32::from(*b)]);
                format!("setp_ge_u32_imm({number}, 1)")
            }
            _ => return Err(cannot("a constant of this type")),
        };
        Ok(self.bind(&call))
    }

    /// The Rust name of the kernel register for a register that is read.
    fn name(&mut self, reg: Reg) -> Result<String, String> {
        if let Some(value) = self.known.get(&reg).cloned() {
            return self.constant(&value);
        }
        let ty = &self.f.regs[reg as usize];
        let name = self.names.get(&reg).cloned();
        let name = name.ok_or_else(|| cannot(&format!("a value of type `{ty}` used like this")))?;
        self.used.insert(name.clone());
        if *ty == Ty::Bool && self.writes[reg as usize] > 1 {
            return Ok(self.set("setp_ge_u32_imm", &[&name, &"1"]));
        }
        Ok(name)
    }

    fn slice(&self, reg: Reg) -> Result<String, String> {
        let name = self.slices.get(&reg).cloned();
        name.ok_or_else(|| cannot("a slice that is not a parameter"))
    }

    fn length(&mut self, slice: &str) -> String {
        let name = format!("p_{slice}_len");
        self.used.insert(name.clone());
        name
    }

    /// Gives `dst` the value of the kernel register `from`.
    fn give(&mut self, dst: Reg, from: &str) -> Result<(), String> {
        if self.writes[dst as usize] == 1 {
            self.names.insert(dst, from.to_string());
            return Ok(());
        }
        let mut from = from.to_string();
        let ty = match &self.f.regs[dst as usize] {
            Ty::Nat => "u32",
            Ty::F32 => "f32",
            Ty::Bool => {
                // A changing truth value is a whole number, 1 or 0.
                let (one, zero) = (self.bind("mov_u32_imm(1)"), self.bind("mov_u32_imm(0)"));
                from = self.set("selp_u32", &[&from, &one, &zero]);
                "u32"
            }
            ty => return Err(cannot(&format!("a changing value of type `{ty}`"))),
        };
        if let Some(name) = self.names.get(&dst).cloned() {
            self.line(format_args!("k.mov_{ty}_reg({name}, {from});"));
        } else {
            let name = self.bind(&format!("mov_reg({from}, PtxType::{})", ty.to_uppercase()));
            self.names.insert(dst, name);
        }
        Ok(())
    }

    fn list(&mut self, ops: &[Op]) -> Result<(), String> {
        ops.iter().try_for_each(|op| self.op(op))
    }

    /// Operations that may be left out or left early: what they read is not
    /// known to be read after them.
    fn part(&mut self, ops: &[Op]) -> Result<(), String> {
        let before = self.read.clone();
        self.list(ops)?;
        self.read = before;
        self.forget(ops);
        Ok(())
    }

    /// Drops the elements at registers that `ops` change.
    fn forget(&mut self, ops: &[Op]) {
        each(ops, &mut |op| {
            if let Some(dst) = crate::verify::parts(op).0 {
                self.read.retain(|(_, at), _| *at != dst);
            }
        });
    }

    fn op(&mut self, op: &Op) -> Result<(), String> {
        if crate::verify::parts(op)
            .0
            .is_some_and(|d| self.known.contains_key(&d))
        {
            return Ok(());
        }
        if crate::rust::inner(op).is_empty() {
            self.forget(std::slice::from_ref(op));
        }
        match op {
            Op::Const(dst, value) => {
                let value = self.constant(value)?;
                self.give(*dst, &value)
            }
            Op::Move(dst, from) => self.copy(*dst, *from),
            Op::Un(dst, UnOp::Not, a) => {
                let a = self.name(*a)?;
                let (one, zero) = (self.bind("mov_u32_imm(1)"), self.bind("mov_u32_imm(0)"));
                let number = self.set("selp_u32", &[&a, &zero, &one]);
                let value = self.set("setp_ge_u32_imm", &[&number, &"1"]);
                self.give(*dst, &value)
            }
            Op::Bin(dst, op, a, b) => {
                let value = match self.f.regs[*a as usize] {
                    Ty::Nat => self.whole(*dst, *op, *a, *b)?,
                    Ty::F32 => self.float(*op, *a, *b)?,
                    ref ty => return Err(cannot(&format!("`{op:?}` on `{ty}`"))),
                };
                self.give(*dst, &value)
            }
            Op::Un(dst, UnOp::Neg, a) if self.f.regs[*a as usize] == Ty::F32 => {
                let a = self.name(*a)?;
                let value = self.set("neg_f32", &[&a]);
                self.give(*dst, &value)
            }
            Op::Prim(dst, name, args) => {
                if !["fma_f32", "sqrt_f32", "abs_f32"].contains(&name.as_str()) {
                    return Err(cannot(&format!("`{name}`")));
                }
                let args: Result<Vec<String>, String> =
                    args.iter().map(|a| self.name(*a)).collect();
                let value = self.bind(&format!("{name}({})", args?.join(", ")));
                self.give(*dst, &value)
            }
            Op::Len(dst, slice) => {
                let slice = self.slice(*slice)?;
                let length = self.length(&slice);
                self.give(*dst, &length)
            }
            Op::Index(dst, slice, at) => self.element(*dst, *slice, *at),
            Op::Tuple(_, parts) if parts.is_empty() => Ok(()),
            Op::If(on, then, other) => self.branch(*on, then, other),
            Op::Block(ops) => {
                let end = format!("end{}", self.label());
                self.ends.push(end.clone());
                self.part(ops)?;
                self.ends.pop();
                self.line(format_args!("k.label({end:?});"));
                Ok(())
            }
            Op::Loop(ops) => {
                let stride = self.stride(ops);
                self.turns(ops, stride, None)
            }
            Op::For(k, from, to, ops) => self.count(*k, *from, *to, ops),
            Op::Break(n) => {
                let end = self.end(*n);
                self.line(format_args!("k.branch({end:?});"));
                Ok(())
            }
            Op::Ret(reg) => {
                let value = self.name(*reg)?;
                let out = self.bind("load_param_u64(\"out\")");
                let place = self.place(&out, "i");
                self.line(format_args!("k.st_global_f32({place}, {value});"));
                self.line(format_args!("k.branch(\"done\");"));
                Ok(())
            }
            other => Err(cannot(&format!("`{}`", kind(other)))),
        }
    }

    fn end(&self, n: u32) -> String {
        self.ends[self.ends.len() - 1 - n as usize].clone()
    }

    /// The address of an element.
    fn place(&mut self, base: &str, at: &str) -> String {
        let bytes = self.set("mul_wide_u32", &[&at, &"4"]);
        self.set("add_u64", &[&base, &bytes])
    }

    fn copy(&mut self, dst: Reg, from: Reg) -> Result<(), String> {
        if let Some(slice) = self.slices.get(&from).cloned() {
            if self.writes[dst as usize] > 1 {
                return Err(cannot("a slice that changes"));
            }
            self.slices.insert(dst, slice);
            return Ok(());
        }
        if self.f.regs[dst as usize] == Ty::unit() {
            return Ok(());
        }
        let name = self.name(from)?;
        if self.writes[dst as usize] == 1 && self.writes[from as usize] > 1 {
            // The other register may change while this one is in use.
            let ty = match self.f.regs[dst as usize] {
                Ty::Nat => "U32",
                Ty::F32 => "F32",
                // `name` has made a new one.
                Ty::Bool => return self.give(dst, &name),
                ref ty => return Err(cannot(&format!("a changing value of type `{ty}`"))),
            };
            let name = self.bind(&format!("mov_reg({name}, PtxType::{ty})"));
            return self.give(dst, &name);
        }
        self.give(dst, &name)
    }

    /// Whole numbers: 32 bits, with a fault where they would not do.
    fn whole(&mut self, dst: Reg, op: BinOp, a: Reg, b: Reg) -> Result<String, String> {
        let known = self.nat(b)?;
        let x = self.name(a)?;
        // These need no register for a constant.
        match (op, known) {
            // NVIDIA's compiler of PTX makes no shift of a division: that is
            // left to the compiler before it, which is this one.
            (BinOp::Div, Some(n)) if n.is_power_of_two() => {
                return Ok(self.set("shr_u32_imm", &[&x, &n.trailing_zeros()]));
            }
            (BinOp::Rem, Some(n)) if n.is_power_of_two() => {
                return Ok(self.set("and_u32_imm", &[&x, &(n - 1)]));
            }
            (BinOp::Div, Some(n)) if n > 0 => return Ok(self.set("div_u32", &[&x, &n])),
            (BinOp::Rem, Some(n)) if n > 0 => return Ok(self.set("rem_u32", &[&x, &n])),
            (BinOp::Mul, Some(n)) if n > 0 => {
                let most = self.set("mov_u32_imm", &[&(u32::MAX / n)]);
                self.fault_if("setp_gt_u32", &[&x, &most]);
                return Ok(self.set("mul_u32", &[&x, &n]));
            }
            _ => {}
        }
        let y = self.name(b)?;
        Ok(match op {
            BinOp::Add => {
                let sum = self.set("add_u32_reg", &[&x, &y]);
                if !self.fits.contains(&dst) {
                    self.fault_if("setp_lt_u32", &[&sum, &x]);
                }
                sum
            }
            BinOp::Sub => {
                self.fault_if("setp_lt_u32", &[&x, &y]);
                self.set("sub_u32_reg", &[&x, &y])
            }
            BinOp::Mul => {
                // `x` is over the most that fits, or `y` is 0.
                let zero = self.bind("mov_u32_imm(0)");
                let one = self.bind("mov_u32_imm(1)");
                let none = self.set("setp_eq_u32", &[&y, &zero]);
                let by = self.set("selp_u32", &[&none, &one, &y]);
                let all = self.set("mov_u32_imm", &[&u32::MAX]);
                let most = self.set("div_u32_reg", &[&all, &by]);
                self.fault_if("setp_gt_u32", &[&x, &most]);
                self.set("mul_u32_reg", &[&x, &y])
            }
            BinOp::Div | BinOp::Rem => {
                let zero = self.bind("mov_u32_imm(0)");
                self.fault_if("setp_eq_u32", &[&y, &zero]);
                let name = if op == BinOp::Div { "div" } else { "rem" };
                self.bind(&format!("{name}_u32_reg({x}, {y})"))
            }
            BinOp::Lt => self.set("setp_lt_u32", &[&x, &y]),
            BinOp::Le => self.set("setp_le_u32", &[&x, &y]),
            BinOp::Gt => self.set("setp_gt_u32", &[&x, &y]),
            BinOp::Ge => self.set("setp_ge_u32", &[&x, &y]),
            BinOp::Eq => self.set("setp_eq_u32", &[&x, &y]),
            BinOp::Ne => self.set("setp_ne_u32", &[&x, &y]),
            _ => return Err(cannot(&format!("`{op:?}` on `Nat`"))),
        })
    }

    /// The builder writes `add`, `sub` and `mul` without a rounding, and
    /// NVIDIA's compiler may then fuse a product with the sum after it.
    /// `fma` is rounded once, always, and so is each of these:
    /// `x * 1 + y`, `y * -1 + x` and `x * y + -0`.
    fn float(&mut self, op: BinOp, a: Reg, b: Reg) -> Result<String, String> {
        let (x, y) = (self.name(a)?, self.name(b)?);
        let number = match op {
            BinOp::Add => "1.0",
            BinOp::Sub => "-1.0",
            BinOp::Mul => "-0.0",
            _ => "",
        };
        if !number.is_empty() {
            let n = self.set("mov_f32_imm", &[&number]);
            let (x, y, z) = match op {
                BinOp::Add => (x, n, y),
                BinOp::Sub => (y, n, x),
                _ => (x, y, n),
            };
            return Ok(self.set("fma_f32", &[&x, &y, &z]));
        }
        let mut call = |name: &str| self.bind(&format!("{name}_f32({x}, {y})"));
        Ok(match op {
            BinOp::Div => call("div"),
            BinOp::Lt => call("setp_lt"),
            BinOp::Gt => call("setp_gt"),
            BinOp::Eq => call("setp_eq"),
            BinOp::Le | BinOp::Ge => {
                let equal = call("setp_eq");
                let other = call(if op == BinOp::Le {
                    "setp_lt"
                } else {
                    "setp_gt"
                });
                self.set("or_pred", &[&equal, &other])
            }
            _ => return Err(cannot(&format!("`{op:?}` on `f32`"))),
        })
    }

    fn element(&mut self, dst: Reg, slice: Reg, at: Reg) -> Result<(), String> {
        let slice = self.slice(slice)?;
        if let Some(value) = self.read.get(&(slice.clone(), at)).cloned() {
            return self.give(dst, &value);
        }
        let index = self.name(at)?;
        if !self.inside.contains(&(slice.clone(), at)) {
            let length = self.length(&slice);
            self.fault_if("setp_ge_u32", &[&index, &length]);
        }
        let base = format!("p_{slice}");
        self.used.insert(base.clone());
        let place = self.place(&base, &index);
        let value = self.set("ld_global_f32", &[&place]);
        self.read.insert((slice, at), value.clone());
        self.give(dst, &value)
    }

    fn branch(&mut self, on: Reg, then: &[Op], other: &[Op]) -> Result<(), String> {
        let on = self.name(on)?;
        if let ([], [Op::Break(n)]) = (then, other) {
            let end = self.end(*n);
            self.line(format_args!("k.branch_if_not({on}, {end:?});"));
            return Ok(());
        }
        let n = self.label();
        self.line(format_args!("k.branch_if_not({on}, \"else{n}\");"));
        self.part(then)?;
        if !other.is_empty() {
            self.line(format_args!("k.branch(\"end{n}\");"));
        }
        self.line(format_args!("k.label(\"else{n}\");"));
        self.part(other)?;
        if !other.is_empty() {
            self.line(format_args!("k.label(\"end{n}\");"));
        }
        Ok(())
    }

    fn count(&mut self, k: Reg, from: Reg, to: Reg, ops: &[Op]) -> Result<(), String> {
        let from = self.name(from)?;
        let mut stop = self.name(to)?;
        if self.writes[to as usize] > 1 {
            stop = self.set("mov_reg", &[&stop, &"PtxType::U32"]);
        }
        let at = self.set("mov_reg", &[&from, &"PtxType::U32"]);
        self.names.insert(k, at);
        let slices = self.read_at(ops, k);
        let stride = (!leaves(ops)).then_some(Stride {
            at: k,
            stop: to,
            step: 1,
            slices,
            next: None,
            test: None,
        });
        self.turns(ops, stride, Some((k, stop)))
    }

    /// The slices read at `at`, always and in no inner list.
    fn read_at(&self, ops: &[Op], at: Reg) -> Vec<Reg> {
        let direct = ops.iter().filter_map(|op| match op {
            Op::Index(_, slice, i) if *i == at && self.slices.contains_key(slice) => Some(*slice),
            _ => None,
        });
        direct.collect()
    }

    /// A loop: `counter` is the register and the end of a `for`.
    fn turns(
        &mut self,
        ops: &[Op],
        stride: Option<Stride>,
        counter: Option<(Reg, String)>,
    ) -> Result<(), String> {
        let n = self.label();
        let known = self.inside.len();
        self.forget(ops);
        if let Some((k, _)) = &counter {
            self.read.retain(|(_, at), _| at != k);
        }
        if let Some(stride) = stride.filter(|s| !s.slices.is_empty()) {
            self.check_once(n, &stride)?;
            self.wide(n, ops, &stride)?;
        }
        self.line(format_args!("k.label(\"loop{n}\");"));
        let end = format!("end{n}");
        if let Some((k, stop)) = &counter {
            let at = self.name(*k)?;
            let more = self.set("setp_lt_u32", &[&at, &stop]);
            self.line(format_args!("k.branch_if_not({more}, {end:?});"));
        }
        self.ends.push(end.clone());
        self.part(ops)?;
        self.ends.pop();
        self.inside.truncate(known);
        if let Some((k, _)) = &counter {
            let at = self.name(*k)?;
            self.line(format_args!("k.add_u32_inplace({at}, 1);"));
        }
        self.line(format_args!("k.branch(\"loop{n}\");"));
        self.line(format_args!("k.label({end:?});"));
        Ok(())
    }

    /// Checks the last element a loop reads, before it: the others come
    /// before that one. A loop of no turns reads none.
    fn check_once(&mut self, n: u32, s: &Stride) -> Result<(), String> {
        let (at, stop) = (self.name(s.at)?, self.name(s.stop)?);
        let any = self.set("setp_lt_u32", &[&at, &stop]);
        self.line(format_args!("k.branch_if_not({any}, \"checked{n}\");"));
        let one = self.bind("mov_u32_imm(1)");
        let far = self.set("sub_u32_reg", &[&stop, &at]);
        let mut far = self.set("sub_u32_reg", &[&far, &one]);
        if s.step > 1 && s.step.is_power_of_two() {
            // `far - far % step`
            far = self.set("and_u32_imm", &[&far, &!(s.step - 1)]);
        } else if s.step > 1 {
            far = self.set("div_u32", &[&far, &s.step]);
            far = self.set("mul_u32", &[&far, &s.step]);
        }
        let last = self.set("add_u32_reg", &[&at, &far]);
        for slice in &s.slices {
            let slice = self.slice(*slice)?;
            if !self.inside.contains(&(slice.clone(), s.at)) {
                let length = self.length(&slice);
                self.fault_if("setp_ge_u32", &[&last, &length]);
                self.inside.push((slice, s.at));
            }
        }
        if let Some(next) = s.next {
            let most = self.set("mov_u32_imm", &[&(u32::MAX - s.step)]);
            self.fault_if("setp_gt_u32", &[&last, &most]);
            self.fits.insert(next);
        }
        self.line(format_args!("k.label(\"checked{n}\");"));
        Ok(())
    }

    /// The first turns of a loop that `check_once` has checked, `WIDE` at a
    /// time and in the same order; the loop after it does the others.
    ///
    /// The reads of all these turns come first, from one address for each
    /// slice: `check_once` knows that `at` does not wrap, which NVIDIA's
    /// compiler does not, so it would work out each address from `at`.
    fn wide(&mut self, n: u32, ops: &[Op], s: &Stride) -> Result<(), String> {
        let mut body: Vec<&Op> = ops.iter().collect();
        if let Some(test) = s.test {
            body.drain(test..test + 2);
        }
        let less = s.test.and_then(|test| crate::verify::parts(&ops[test]).0);
        let (mut plain, mut size) = (true, 0);
        each(ops, &mut |op| {
            size += 1;
            plain &= !matches!(op, Op::Loop(_) | Op::For(..) | Op::Block(_) | Op::Ret(_));
        });
        for op in &body {
            each(std::slice::from_ref(*op), &mut |op| {
                let read = crate::verify::parts(op).1;
                plain &= less.is_none_or(|less| !read.contains(&less));
            });
        }
        let more = s.step.checked_mul(WIDE - 1);
        let Some(more) = more.filter(|_| plain && size <= LONG) else {
            return Ok(());
        };
        let before = self.read.clone();
        // `at + more < stop`, with no sum that may not fit.
        let (at, stop) = (self.name(s.at)?, self.name(s.stop)?);
        let more = self.set("mov_u32_imm", &[&more]);
        let few = self.set("setp_le_u32", &[&stop, &more]);
        self.line(format_args!("k.branch_if({few}, \"loop{n}\");"));
        let last = self.set("sub_u32_reg", &[&stop, &more]);
        self.line(format_args!("k.label(\"wide{n}\");"));
        let all = self.set("setp_lt_u32", &[&at, &last]);
        self.line(format_args!("k.branch_if_not({all}, \"loop{n}\");"));
        let mut reads: Vec<(String, Vec<String>)> = Vec::new();
        for slice in &s.slices {
            let slice = self.slice(*slice)?;
            if reads.iter().all(|(old, _)| *old != slice) {
                let base = format!("p_{slice}");
                self.used.insert(base.clone());
                let first = self.place(&base, &at);
                reads.push((slice, vec![first]));
            }
        }
        for turn in 0..WIDE {
            for (_, all) in &mut reads {
                let mut place = all[0].clone();
                if turn > 0 {
                    let far = u64::from(turn) * u64::from(s.step) * 4;
                    let far = self.set("mov_u64_imm", &[&far]);
                    place = self.set("add_u64", &[&place, &far]);
                }
                all.push(self.set("ld_global_f32", &[&place]));
            }
        }
        for turn in 1..=WIDE as usize {
            for (slice, all) in &reads {
                self.read.insert((slice.clone(), s.at), all[turn].clone());
            }
            for op in &body {
                self.op(op)?;
            }
            if s.test.is_none() {
                self.line(format_args!("k.add_u32_inplace({at}, 1);"));
            }
        }
        self.line(format_args!("k.branch(\"wide{n}\");"));
        self.read = before;
        Ok(())
    }

    /// What a loop is, if one check before it is enough.
    fn stride(&self, ops: &[Op]) -> Option<Stride> {
        let head = ops.iter().position(|op| !matches!(op, Op::Const(..)))?;
        let [Op::Bin(less, BinOp::Lt, at, stop), Op::If(on, then, other), rest @ ..] = &ops[head..]
        else {
            return None;
        };
        let out = matches!(other[..], [Op::Break(0)]);
        if on != less || !then.is_empty() || !out || leaves(rest) {
            return None;
        }
        let (mut writes, mut stops) = (0, 0);
        each(ops, &mut |op| {
            let dst = crate::verify::parts(op).0;
            writes += u32::from(dst == Some(*at));
            stops += u32::from(dst == Some(*stop));
        });
        let end = rest
            .iter()
            .position(|op| matches!(op, Op::Move(d, _) if d == at))?;
        let Op::Move(_, next) = rest[end] else {
            return None;
        };
        let step = rest[..end].iter().find_map(|op| match op {
            Op::Bin(d, BinOp::Add, a, b) if *d == next && a == at => self.nat(*b).ok()?,
            _ => None,
        })?;
        // A read after the step would be of the next element.
        let mut later = false;
        each(&rest[end + 1..], &mut |op| {
            later |= crate::verify::parts(op).1.contains(at);
        });
        let once = self.writes[next as usize] == 1;
        (writes == 1 && stops == 0 && once && !later && step > 0).then(|| Stride {
            at: *at,
            stop: *stop,
            step,
            slices: self.read_at(&rest[..end], *at),
            next: Some(next),
            test: Some(head),
        })
    }
}

/// Whether a loop with this body may end before its last turn. An inner
/// loop that ends itself counts too.
fn leaves(ops: &[Op]) -> bool {
    let mut out = false;
    each(ops, &mut |op| {
        out |= matches!(op, Op::Break(_) | Op::Ret(_))
    });
    out
}

fn narrow(n: u64) -> Result<u32, String> {
    u32::try_from(n).map_err(|_| cannot(&format!("`{n}`, which is over 32 bits,")))
}

fn cannot(what: &str) -> String {
    format!("{what} cannot be written for a GPU yet")
}

fn kind(op: &Op) -> &'static str {
    match op {
        Op::Call(..) | Op::CallReg(..) => "a call of a function",
        Op::List(..) | Op::SetIndex(..) => "a vector",
        Op::Un(..) => "this operator",
        _ => "this kind of value",
    }
}
