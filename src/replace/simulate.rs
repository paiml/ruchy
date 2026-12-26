//! Runs the PTX text of a kernel, for tests: the instructions that
//! `ruchy replace --ptx` uses, one thread after another.
//!
//! What a GPU leaves open is an error here: a read outside a slice, a
//! division by zero, a register that was not set, and `add`, `sub` and
//! `mul` of floats, which may be fused.

use std::collections::{HashMap, HashSet};

pub(super) enum Arg<'a> {
    Floats(&'a [f32]),
    Whole(u32),
    Float(f32),
}

enum Word {
    Reg(usize),
    Number(u64),
    /// The place of a parameter.
    Param(usize),
    Id,
    Group,
    Size,
}

struct Line {
    /// The register that must be this for the line to run.
    on: Option<(usize, u64)>,
    op: String,
    /// The label of a branch.
    to: String,
    /// The register written comes first, or the address of a store.
    words: Vec<Word>,
}

pub(super) struct Kernel {
    params: Vec<String>,
    lines: Vec<Line>,
    labels: HashMap<String, usize>,
    regs: usize,
}

/// The kernel `name` in a PTX text.
pub(super) fn kernel(text: &str, name: &str) -> Kernel {
    let start = text.find(&format!(".entry {name}(")).expect(name);
    let text = &text[start..];
    let (head, body) = text.split_once(") {").expect("a body");
    let body = &body[..body.find("\n}").expect("an end")];
    let params = head.lines().filter(|l| l.contains(".param"));
    let params = params.map(|l| l.split_whitespace().last().expect("a name"));
    let params = params.map(|p| p.trim_matches(',').to_string()).collect();
    let mut out = Kernel {
        params,
        lines: Vec::new(),
        labels: HashMap::new(),
        regs: 0,
    };
    let mut regs = HashMap::new();
    for line in body.lines().map(str::trim) {
        if let Some(label) = line.strip_suffix(':') {
            let old = out.labels.insert(label.to_string(), out.lines.len());
            assert!(old.is_none(), "{label} stands twice");
        } else if !line.is_empty() && !line.starts_with(".reg") {
            let line = out.line(line, &mut regs);
            out.lines.push(line);
        }
    }
    out.regs = regs.len();
    out
}

/// Where slice `n` begins: far from the others.
fn base(n: usize) -> u64 {
    (n as u64 + 1) << 40
}

const OUT: u64 = 1 << 60;
const FLAG: u64 = 1 << 61;

/// What some threads that start together did: counts of instructions of the
/// PTX text, which is not what a GPU runs, but what the writer decides.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Cost {
    /// Everything but `mov`, which NVIDIA's compiler takes out.
    pub(super) all: u64,
    /// Divisions and remainders of whole numbers: about 14 instructions each.
    pub(super) divisions: u64,
    /// What works out an address with a product.
    pub(super) products: u64,
    pub(super) branches: u64,
    pub(super) reads: u64,
    /// Reads of an address that the thread has read before.
    pub(super) again: u64,
    /// Pieces of 128 bytes that the threads read together, one read after
    /// another: `reads / lines` is how many threads share one.
    pub(super) lines: u64,
}

struct Thread<'a> {
    /// The places read, in order, and the instructions that ran.
    read: Vec<u64>,
    cost: Cost,
    id: u32,
    slices: &'a [&'a [f32]],
    params: &'a [u64],
    regs: Vec<Option<u64>>,
}

impl Kernel {
    fn line<'t>(&self, line: &'t str, regs: &mut HashMap<&'t str, usize>) -> Line {
        let mut words = line.trim_end_matches(';').split([' ', ',']);
        let mut reg = |name: &'t str| {
            let new = regs.len();
            *regs.entry(name).or_insert(new)
        };
        let mut op = words.next().expect(line);
        let mut on = None;
        if let Some(name) = op.strip_prefix('@') {
            let (want, name) = name.strip_prefix('!').map_or((1, name), |n| (0, n));
            on = Some((reg(name), want));
            op = words.next().expect(line);
        }
        let mut to = String::new();
        let mut all = Vec::new();
        for word in words.filter(|w| !w.is_empty()) {
            let word = word.trim_matches(['[', ']']);
            let param = self.params.iter().position(|p| p == word);
            all.push(match word {
                "%ctaid.x" => Word::Group,
                "%ntid.x" => Word::Size,
                "%tid.x" => Word::Id,
                _ if op == "bra" => {
                    to = word.to_string();
                    continue;
                }
                _ if word.starts_with('%') => Word::Reg(reg(word)),
                _ => param.map_or_else(|| Word::Number(number(word)), Word::Param),
            });
        }
        let op = op.to_string();
        Line {
            on,
            op,
            to,
            words: all,
        }
    }

    /// What each thread stores, or `None` when it sets the flag.
    pub(super) fn run(&self, args: &[Arg], ids: impl Iterator<Item = u32>) -> Vec<Option<f32>> {
        self.threads(args, ids).into_iter().map(|t| t.0).collect()
    }

    /// What the 32 threads from `first` on cost. A GPU runs them together.
    // `bench/gpu` has this file too and asks for no cost.
    #[allow(dead_code)]
    pub(super) fn cost(&self, args: &[Arg], first: u32) -> Cost {
        let all = self.threads(args, first..first + 32);
        let mut sum = Cost::default();
        for (_, cost, read) in &all {
            sum.all += cost.all;
            sum.divisions += cost.divisions;
            sum.products += cost.products;
            sum.branches += cost.branches;
            sum.reads += read.len() as u64;
            sum.again += (read.len() - read.iter().collect::<HashSet<_>>().len()) as u64;
        }
        let nth = |n| {
            all.iter()
                .filter_map(move |t| t.2.get(n).map(|at| at / 128))
        };
        let most = all.iter().map(|t| t.2.len()).max().unwrap_or(0);
        sum.lines = (0..most)
            .map(|n| nth(n).collect::<HashSet<_>>().len() as u64)
            .sum();
        sum
    }

    fn threads(
        &self,
        args: &[Arg],
        ids: impl Iterator<Item = u32>,
    ) -> Vec<(Option<f32>, Cost, Vec<u64>)> {
        let (mut slices, mut values) = (Vec::new(), Vec::new());
        for arg in args {
            match arg {
                Arg::Floats(all) => {
                    values.extend([base(slices.len()), all.len() as u64]);
                    slices.push(*all);
                }
                Arg::Whole(n) => values.push(u64::from(*n)),
                Arg::Float(x) => values.push(u64::from(x.to_bits())),
            }
        }
        values.extend([OUT, u64::from(u32::MAX), FLAG]);
        assert_eq!(values.len(), self.params.len());
        let one = |id| {
            let mut thread = Thread {
                read: Vec::new(),
                cost: Cost::default(),
                id,
                slices: &slices,
                params: &values,
                regs: vec![None; self.regs],
            };
            let stored = self.thread(&mut thread);
            (stored, thread.cost, thread.read)
        };
        ids.map(one).collect()
    }

    fn thread(&self, t: &mut Thread) -> Option<f32> {
        let (mut at, mut stored) = (0, None);
        loop {
            let line = &self.lines[at];
            at += 1;
            t.cost.count(&line.op);
            if line
                .on
                .is_some_and(|(reg, want)| t.regs[reg].expect("a predicate that was set") != want)
            {
                continue;
            }
            match (line.op.as_str(), &line.words[..]) {
                ("ret", []) => return stored.expect("a thread stores a result"),
                ("bra", []) => at = self.labels[&line.to],
                ("st.global.f32", [to, from]) => {
                    assert_eq!(t.get(to), OUT + 4 * u64::from(t.id));
                    stored = Some(Some(f32::from_bits(t.get(from) as u32)));
                }
                ("st.global.u32", [to, from]) => {
                    assert_eq!((t.get(to), t.get(from)), (FLAG, 1));
                    assert_eq!(stored, None, "a fault after a result was stored");
                    stored = Some(None);
                }
                ("ld.global.f32", [Word::Reg(dst), from]) => {
                    let place = t.get(from);
                    t.read.push(place);
                    t.regs[*dst] = Some(t.load(place));
                }
                (op, [Word::Reg(dst), from @ ..]) => t.regs[*dst] = Some(t.value(op, from)),
                (op, _) => panic!("{op}"),
            }
        }
    }
}

impl Cost {
    fn count(&mut self, op: &str) {
        self.all += u64::from(!op.starts_with("mov."));
        self.divisions += u64::from(op.starts_with("div.u") || op.starts_with("rem.u"));
        self.products += u64::from(op == "mul.wide.u32");
        self.branches += u64::from(op == "bra");
    }
}

fn number(word: &str) -> u64 {
    let bits = word.strip_prefix("0F").map(|b| u64::from_str_radix(b, 16));
    bits.unwrap_or_else(|| word.parse()).expect(word)
}

impl Thread<'_> {
    fn get(&self, word: &Word) -> u64 {
        match word {
            Word::Reg(n) => self.regs[*n].expect("a register that was set"),
            Word::Number(n) => *n,
            Word::Param(n) => self.params[*n],
            Word::Group => u64::from(self.id / 256),
            Word::Size => 256,
            Word::Id => u64::from(self.id % 256),
        }
    }

    fn load(&self, place: u64) -> u64 {
        let slice = (place >> 40) as usize - 1;
        let at = (place & ((1 << 40) - 1)) as usize;
        assert_eq!(at % 4, 0);
        u64::from(self.slices[slice][at / 4].to_bits())
    }

    fn value(&self, op: &str, from: &[Word]) -> u64 {
        let mut v = [0; 3];
        for (v, word) in v.iter_mut().zip(from) {
            *v = self.get(word);
        }
        let n = v.map(|v| v as u32);
        let x = n.map(f32::from_bits);
        let float = |x: f32| u64::from(x.to_bits());
        match op {
            "ld.param.u64" | "ld.param.u32" | "ld.param.f32" => v[0],
            "mov.u32" | "mov.f32" | "mov.u64" => v[0],
            "shr.b32" => u64::from(n[0].checked_shr(n[1]).unwrap_or(0)),
            "and.b32" => u64::from(n[0] & n[1]),
            "add.u64" => v[0] + v[1],
            "mul.wide.u32" => v[0] * v[1],
            "mad.lo.u32" => u64::from(n[0].wrapping_mul(n[1]).wrapping_add(n[2])),
            "add.u32" => u64::from(n[0].wrapping_add(n[1])),
            "sub.u32" => u64::from(n[0].wrapping_sub(n[1])),
            "mul.lo.u32" => u64::from(n[0].wrapping_mul(n[1])),
            "div.u32" => u64::from(n[0] / n[1]),
            "rem.u32" => u64::from(n[0] % n[1]),
            "selp.u32" => v[if v[2] == 1 { 0 } else { 1 }],
            "or.pred" => v[0] | v[1],
            "setp.lt.u32" => u64::from(n[0] < n[1]),
            "setp.le.u32" => u64::from(n[0] <= n[1]),
            "setp.gt.u32" => u64::from(n[0] > n[1]),
            "setp.ge.u32" => u64::from(n[0] >= n[1]),
            "setp.eq.u32" => u64::from(n[0] == n[1]),
            "setp.ne.u32" => u64::from(n[0] != n[1]),
            "setp.lt.f32" => u64::from(x[0] < x[1]),
            "setp.gt.f32" => u64::from(x[0] > x[1]),
            "setp.eq.f32" => u64::from(x[0] == x[1]),
            "fma.rn.f32" => float(x[0].mul_add(x[1], x[2])),
            "div.rn.f32" => float(x[0] / x[1]),
            "sqrt.rn.f32" => float(x[0].sqrt()),
            "neg.f32" => float(-x[0]),
            "abs.f32" => float(x[0].abs()),
            _ => panic!("{op}"),
        }
    }
}
