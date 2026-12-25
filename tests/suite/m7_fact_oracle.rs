//! M7: does the prover say `proven` of a check that fails?
//!
//! `no_probe_that_lean_proved_is_ever_hit` asks Lean about programs made at
//! random and then runs them. Each has probes: reads far past the end of a
//! vector, behind conditions. The index of a probe names it, so a fault tells
//! which one was reached, and that one must not be proven.
//!
//! The 2,048 programs of `programs_give_what_rust_computes` have no part in
//! that: they say only that the interpreter counts right.

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn range(&mut self, lo: i64, hi: i64) -> i64 {
        lo + (self.next() % ((hi - lo + 1) as u64)) as i64
    }
}

fn run_vm(src: &str) -> Result<String, String> {
    let ast = ruchy::parse::parse(src).map_err(|e| format!("{e:?}"))?;
    let checked = ruchy::check::check(&ast).map_err(|e| format!("{e:?}"))?;
    let m = ruchy::lower::lower(&checked);
    m.verify_types()?;
    ruchy::vm::run(&m).map_err(|f| format!("{f}"))
}

#[test]
fn programs_give_what_rust_computes() {
    let mut rng = Rng(0x5EED_CAFE_BEEF_5400);
    let mut passed = 0usize;

    for seed in 0..2048usize {
        let kind = seed % 4;
        let (src, expected) = match kind {
            0 => {
                // Bounded addition/subtraction/multiplication within safe i64 range
                let a = rng.range(-100_000, 100_000);
                let b = rng.range(-100_000, 100_000);
                let c = rng.range(1, 100);
                let src = format!(
                    "def f (x : Int) (y : Int) (z : Int) : Int\n  requires x >= -100000\n  requires x <= 100000\n  requires y >= -100000\n  requires y <= 100000\n  requires z >= 1\n  requires z <= 100 :=\n  (x + y) * z / z\ndef main : Int := f ({a}) ({b}) ({c})\n"
                );
                (src, format!("{}", (a + b) * c / c))
            }
            1 => {
                // Bounded Vec indexing inside `for i in 0..n`
                let n = rng.range(1, 8) as usize;
                let vals: Vec<i64> = (0..n).map(|_| rng.range(-500, 500)).collect();
                let lit = vals
                    .iter()
                    .map(|v| v.to_string())
                    .collect::<Vec<_>>()
                    .join(", ");
                let sum: i64 = vals.iter().sum();
                let src = format!(
                    "def main : Int :=\n  let xs : Vec Int {n} := [{lit}]\n  let mut acc : Int := 0\n  for i in 0..{n} do\n    acc := acc + xs[i]\n  acc\n"
                );
                (src, format!("{sum}"))
            }
            2 => {
                // Bounded Nat arithmetic (no underflow)
                let hi = rng.range(10, 500) as u64;
                let lo = rng.range(0, hi as i64) as u64;
                let src = format!(
                    "def diff (a : Nat) (b : Nat) : Nat\n  requires a >= b :=\n  a - b\ndef main : Nat := diff {hi} {lo}\n"
                );
                (src, format!("{}", hi - lo))
            }
            _ => {
                // Bounded Str byte indexing
                let len = rng.range(1, 12) as usize;
                let bytes: Vec<u8> = (0..len).map(|_| b'a' + (rng.next() % 26) as u8).collect();
                let s = String::from_utf8(bytes.clone()).unwrap();
                let total: u64 = bytes.iter().map(|&b| b as u64).sum();
                let src = format!(
                    "def main : Nat :=\n  let s : Str := \"{s}\"\n  let mut acc : Nat := 0\n  for i in 0..s.len do\n    acc := acc + s[i]\n  acc\n"
                );
                (src, format!("{total}"))
            }
        };

        let got = run_vm(&src).unwrap_or_else(|e| panic!("seed {seed} failed: {e}\nsrc:\n{src}"));
        assert_eq!(got, expected, "seed {seed} mismatch");
        passed += 1;
    }

    assert_eq!(passed, 2048);
}

#[test]
fn assert_unchecked_only_emitted_with_lean_proof() {
    let src = "def f (xs : Vec Int 4) (i : Nat) : Int\n  requires i < 4 := xs[i]\ndef main : Int := f [10, 20, 30, 40] 2\n";
    let ast = ruchy::parse::parse(src).expect("parse");
    let checked = ruchy::check::check(&ast).expect("check");
    let m = ruchy::lower::lower(&checked);
    // Without Lean proofs: ZERO unsafe, ZERO assert_unchecked.
    let unproven_rs = ruchy::rust::emit(&m, "idx.ruchy").expect("emit");
    assert!(!unproven_rs.contains("assert_unchecked"));
    assert!(!unproven_rs.contains("unsafe {"));
    assert!(unproven_rs.contains("#![forbid(unsafe_code)]"));
}

/// Writes the body of a function, and keeps what may be named where.
struct Body {
    rng: Rng,
    text: String,
    probes: usize,
    /// The numbers there are, as they are written.
    names: Vec<String>,
    fresh: usize,
}

const VECTORS: [&str; 2] = ["v", "w"];

impl Body {
    fn pick(&mut self, n: usize) -> usize {
        (self.rng.next() >> 9) as usize % n
    }
    fn number(&mut self) -> String {
        match self.pick(6) {
            0 => self.pick(4).to_string(),
            1 => format!("{}.len", VECTORS[self.pick(2)]),
            _ => {
                let at = self.pick(self.names.len());
                self.names[at].clone()
            }
        }
    }
    fn condition(&mut self) -> String {
        let one = |b: &mut Body| {
            let op = ["==", "<", "<=", ">", ">=", "!="][b.pick(6)];
            format!("{} {op} {}", b.number(), b.number())
        };
        let first = match self.pick(3) {
            // Where the mistakes were: a vector without elements.
            0 => format!("{}.len == 0", VECTORS[self.pick(2)]),
            _ => one(self),
        };
        match self.pick(4) {
            0 => format!("{first} && {}", one(self)),
            _ => first,
        }
    }
    fn line(&mut self, deep: usize, text: &str) {
        self.text += &format!("{}{text}\n", "  ".repeat(deep));
    }
    fn name(&mut self, letter: char) -> String {
        self.fresh += 1;
        format!("{letter}{}", self.fresh)
    }
    fn probe(&mut self) -> String {
        self.probes += 1;
        format!("{}[{}]", VECTORS[self.pick(2)], 899 + self.probes)
    }
    fn block(&mut self, deep: usize, lines: usize) {
        let named = self.names.len();
        for _ in 0..lines {
            let nested = if deep < 4 { 9 } else { 6 };
            match self.pick(nested) {
                0..=2 => {
                    let (c, p) = (self.condition(), self.probe());
                    self.line(deep, &format!("s := if {c} then {p} else s"));
                }
                3 => {
                    let (to, from) = (["x", "y"][self.pick(2)], self.number());
                    self.line(deep, &format!("{to} := {from}"));
                }
                4 => {
                    let (k, v, i) = (self.name('k'), VECTORS[self.pick(2)], self.number());
                    // Often one that does not fault, so that more is reached.
                    if self.pick(3) > 0 && deep < 4 {
                        self.line(deep, &format!("if {i} < {v}.len then"));
                        self.line(deep + 1, &format!("let {k} := fin {v} {i}"));
                        self.line(deep + 1, &format!("s := {v}[{k}]"));
                        self.names.push(format!("(nat {k})"));
                        self.block(deep + 1, 2);
                        self.names.pop();
                    } else {
                        self.line(deep, &format!("let {k} := fin {v} {i}"));
                        self.names.push(format!("(nat {k})"));
                    }
                }
                5 => {
                    let (v, to) = (VECTORS[self.pick(2)], ["x", "y"][self.pick(2)]);
                    let call = ["size", "none"][self.pick(2)];
                    self.line(deep, &format!("{to} := {call} {v}"));
                }
                6 => {
                    let c = self.condition();
                    self.line(deep, &format!("if {c} then"));
                    self.block(deep + 1, 2);
                }
                _ => {
                    let (i, lo, hi) = (self.name('i'), self.number(), self.number());
                    self.line(deep, &format!("for {i} in {lo}..{hi} do"));
                    self.names.push(i);
                    self.block(deep + 1, 2);
                    self.names.pop();
                }
            }
            if self.names.len() > named + 6 {
                break;
            }
        }
        // A block ends in a statement, and what was made in it ends too.
        self.line(deep, "s := s + 0");
        self.names.truncate(named);
    }
}

const HELPERS: &str = "\
def size (u : Vec Int l) : Nat ensures result == u.len := u.len
def none (u : Vec Int l) : Nat ensures if u.len == 0 then result == 0 else result < u.len := 0
";

/// The text of the function `name`.
fn probed(name: &str, seed: u64) -> String {
    let mut b = Body {
        rng: Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1),
        text: String::new(),
        probes: 0,
        names: ["a", "b", "x", "y"].map(String::from).to_vec(),
        fresh: 0,
    };
    for _ in 0..4 {
        b.rng.next();
    }
    b.block(1, 5);
    let body = std::mem::take(&mut b.text);
    b.names.truncate(2);
    let (c, p) = (b.condition(), b.probe());
    format!(
        "def {name} (v : Vec Int n) (w : Vec Int m) (a b : Nat) : Int\n  \
         ensures if {c} then {p} == 0 else true :=\n  \
         let mut s := 0\n  let mut x := a\n  let mut y := b\n{body}  s\n"
    )
}

fn module(src: &str) -> ruchy::ir::Module {
    let ast = ruchy::parse::parse(src).unwrap_or_else(|e| panic!("{e}"));
    let checked = ruchy::check::check(&ast).unwrap_or_else(|e| panic!("{e}"));
    ruchy::lower::lower(&checked)
}

/// The index each read of a vector in `f` has, if it is written there, in the
/// order in which `oblige` lists them.
fn indexes(f: &ruchy::ir::Func) -> Vec<Option<u64>> {
    use ruchy::ir::{Const, Op};
    fn walk(ops: &[Op], known: &mut Vec<Option<u64>>, out: &mut Vec<Option<u64>>) {
        for op in ops {
            match op {
                Op::Const(d, Const::Nat(n)) => known[*d as usize] = Some(*n),
                Op::Index(_, _, i) => out.push(known[*i as usize]),
                Op::Prim(_, name, _) if name == "fin" => out.push(None),
                Op::If(_, t, e) => {
                    walk(t, known, out);
                    walk(e, known, out);
                }
                Op::Block(b) | Op::Loop(b) | Op::For(_, _, _, b) => walk(b, known, out),
                _ => {}
            }
        }
    }
    let (mut known, mut out) = (vec![None; f.regs.len()], Vec::new());
    walk(&f.body, &mut known, &mut out);
    for c in f.requires.iter().chain(&f.ensures) {
        walk(&c.ops, &mut known, &mut out);
    }
    out
}

/// `RUCHY_PROBE_FIRST` and `RUCHY_PROBE_SEEDS` ask for other programs.
#[test]
#[ignore = "needs RUCHY_LEAN to name the binary of the pinned Lean"]
fn no_probe_that_lean_proved_is_ever_hit() {
    use ruchy::oblige::{Kind, Status};
    use ruchy::vm::{run_with, Engine, Fault};
    let lean = std::env::var_os(ruchy::lean::LEAN_VAR).expect("RUCHY_LEAN names the Lean binary");
    let var = |name: &str, or: u64| {
        let set = std::env::var(name).ok();
        set.map_or(or, |n| n.parse().expect("a number"))
    };
    let first = var("RUCHY_PROBE_FIRST", 0);
    let seeds = first..first + var("RUCHY_PROBE_SEEDS", 120);
    let texts: Vec<String> = seeds.map(|n| probed(&format!("f{n}"), n)).collect();
    let program = module(&(HELPERS.to_string() + &texts.concat()));
    let mut found = ruchy::oblige::all(&program, &[]);
    let file = ruchy::vc::file(&program, &found);
    let printed = ruchy::lean::check(&lean, &file, 5 * ruchy::lean::BUDGET).expect("Lean runs");
    ruchy::vc::mark(&program, &mut found, &printed).expect("each theorem has its place");

    let (mut hit, mut proven, mut wrong) = (0, 0, Vec::new());
    for (text, f) in texts.iter().zip(&program.fns[2..]) {
        let all = found.iter().filter(|o| o.func == f.name);
        let whole = all.clone().all(|o| o.status == Status::Proven);
        let reads: Vec<bool> = all
            .filter(|o| o.kind == Kind::Index)
            .map(|o| o.status == Status::Proven)
            .collect();
        let at = indexes(f);
        assert_eq!(at.len(), reads.len(), "{text}");
        let of = |n: i128| at.iter().position(|i| i.map(i128::from) == Some(n));
        let probes = at.iter().zip(&reads).filter(|(i, _)| **i >= Some(900));
        proven += probes.filter(|(_, proven)| **proven).count();
        for given in [
            "[] [] 0 1",
            "[] [5] 1 0",
            "[7] [] 2 3",
            "[7, 8] [5] 0 2",
            "[1, 2, 3] [4, 5, 6, 7] 1 1",
        ] {
            let src = format!("{HELPERS}{text}def main : Int := {} {given}\n", f.name);
            let ran = run_with(&module(&src), &mut Vec::new(), Engine::Interpreter);
            let Err(fault) = ran else { continue };
            let site = match fault {
                Fault::Index { index, .. } if index >= 900 => of(index),
                _ => None,
            };
            hit += usize::from(site.is_some());
            if whole || site.is_some_and(|site| reads[site]) {
                wrong.push(format!("{fault}, which was proven not to be\n{src}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong[0]);
    println!("{proven} probes proven, {hit} hit");
    assert!(
        hit > texts.len() && proven > texts.len() / 4,
        "{proven} proven, {hit} hit"
    );
}
