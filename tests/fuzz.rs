//! Generated programs on every engine: the interpreter is the reference,
//! and the JIT, the Rust of `transpile` and both WASM modules must give
//! what it gives, the same value or the same fault.
//!
//! A program is made from a seed alone, so a failure names the seed
//! that shows it again. The programs are well typed by construction:
//! one the checker refuses is a fault of the generator and fails the
//! test. They hold integers, naturals, floats and truth values, vectors
//! of a stated length read at a literal, at a `fin` and at a natural
//! that may be past the end, one record type and one variant type,
//! `match` on a variant, on an integer and on a natural, `let`,
//! `let mut`, `for`, `while`, `if`, calls of earlier functions, `fold`,
//! `sum`, `len`, `int_to_f64` and the arithmetic on naturals that wraps.
//! They do not hold text, function values passed about, `print`, records
//! or variants as parameters or results, vectors of an unknown length, or
//! a `Fin` kept in a name: those are checked only by the tests written by
//! hand.
//!
//! The run against the JIT is always made, and that of `wasm --direct`
//! where `RUCHY_WASMTIME` names a wasmtime. The runs as Rust and in the
//! module that holds the interpreter are ignored unless asked for: the first
//! needs `rustc`, the second what `tests/wasm.rs` needs.

use ruchy::check::check;
use ruchy::ir::Module;
use ruchy::lower::lower;
use ruchy::parse::parse;
use ruchy::vm::{run_with, Engine, Fault};
use std::process::Command;

/// xorshift64*: the same numbers from the same seed on every host.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        // A seed of 0 would stay 0.
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 16
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn pick<'a>(&mut self, of: &[&'a str]) -> &'a str {
        of[self.below(of.len())]
    }
}

/// The types every program declares.
const TYPES: &str = "type Pt := {x : Int, y : f64}\ntype Sh := | Dot | Circle f64 | Rect Int Nat\n";

#[derive(Clone, Copy, PartialEq)]
enum T {
    Int,
    Nat,
    F64,
    Bool,
}

impl T {
    fn name(self) -> &'static str {
        match self {
            T::Int => "Int",
            T::Nat => "Nat",
            T::F64 => "f64",
            T::Bool => "Bool",
        }
    }

    fn any(rng: &mut Rng) -> T {
        [T::Int, T::Nat, T::F64, T::Bool][rng.below(4)]
    }
}

/// What a body can name.
#[derive(Default, Clone)]
struct Scope {
    vars: Vec<(String, T)>,
    /// Vectors of 3: the name and the type of an element.
    vecs: Vec<(String, T)>,
    /// The names that hold a `Pt` and those that hold a `Sh`.
    points: Vec<String>,
    shapes: Vec<String>,
}

impl Scope {
    fn of(&self, t: T) -> Vec<&str> {
        let named = self.vars.iter().filter(|(_, ty)| *ty == t);
        named.map(|(name, _)| name.as_str()).collect()
    }

    fn vecs_of(&self, t: T) -> Vec<&str> {
        let named = self.vecs.iter().filter(|(_, ty)| *ty == t);
        named.map(|(name, _)| name.as_str()).collect()
    }
}

struct Gen {
    rng: Rng,
    /// The functions written so far: name, parameters, result.
    fns: Vec<(String, Vec<T>, T)>,
    /// How many names `match` arms have bound: each is new.
    bound: usize,
}

impl Gen {
    fn literal(&mut self, t: T) -> String {
        let rng = &mut self.rng;
        match t {
            // Mostly small, so that most programs end with a value;
            // sometimes near a limit, so that some fault.
            T::Int if rng.below(12) == 0 => rng
                .pick(&[
                    "9223372036854775807",
                    "(-9223372036854775807)",
                    "4611686018427387904",
                    "3037000500",
                    "(-1)",
                    "0",
                ])
                .to_string(),
            T::Int => format!("{}", rng.below(9)),
            // Each fits an `Int` too: where nothing says the type a
            // literal is read as an `Int`, and one only a `Nat` holds
            // would be refused there. 4294967296 times itself is past
            // the top of a `Nat`.
            T::Nat if rng.below(12) == 0 => rng.pick(&["4294967296", "0", "1"]).to_string(),
            T::Nat => format!("{}", rng.below(9)),
            T::F64 => rng
                .pick(&["0.0", "1.0", "0.5", "2.5", "0.1", "1e300", "3.0", "1e-320"])
                .to_string(),
            T::Bool => rng.pick(&["true", "false"]).to_string(),
        }
    }

    /// A call of an earlier function that gives a `t`, if there is one.
    fn call(&mut self, t: T, scope: &Scope, depth: usize) -> Option<String> {
        let fits: Vec<usize> = (0..self.fns.len())
            .filter(|i| self.fns[*i].2 == t)
            .collect();
        if fits.is_empty() {
            return None;
        }
        let (name, params, _) = self.fns[fits[self.rng.below(fits.len())]].clone();
        let mut text = format!("({name}");
        for param in params {
            text.push(' ');
            text.push_str(&self.expr(param, scope, depth));
        }
        text.push(')');
        Some(text)
    }

    /// A leaf: a name in scope when there is one, more often than not.
    fn leaf(&mut self, t: T, scope: &Scope) -> String {
        let names = scope.of(t);
        if !names.is_empty() && self.rng.below(3) > 0 {
            return self.rng.pick(&names).to_string();
        }
        let vecs = scope.vecs_of(t);
        if !vecs.is_empty() && self.rng.below(3) == 0 {
            let v = self.rng.pick(&vecs).to_string();
            return match self.rng.below(4) {
                // A place made by `fin`: 3 is past the end.
                0 => format!(
                    "{v}[fin {v} {}]",
                    self.rng.pick(&["0", "1", "2", "2", "1", "3"])
                ),
                // A natural no one has bounded, and one bounded too far.
                1 => format!("{v}[{}]", self.leaf(T::Nat, scope)),
                2 => format!("{v}[({} % 4)]", self.leaf(T::Nat, scope)),
                _ => format!("{v}[{}]", self.rng.below(3)),
            };
        }
        let field = match t {
            T::Int => "x",
            T::F64 => "y",
            _ => "",
        };
        if !field.is_empty() && !scope.points.is_empty() && self.rng.below(3) == 0 {
            let at = self.rng.below(scope.points.len());
            return format!("{}.{field}", scope.points[at]);
        }
        self.literal(t)
    }

    fn expr(&mut self, t: T, scope: &Scope, depth: usize) -> String {
        if depth == 0 {
            return self.leaf(t, scope);
        }
        let d = depth - 1;
        let choice = self.rng.below(10);
        if choice < 2 {
            return self.leaf(t, scope);
        }
        if choice == 2 {
            let c = self.expr(T::Bool, scope, d);
            let (a, b) = (self.expr(t, scope, d), self.expr(t, scope, d));
            return format!("(if {c} then {a} else {b})");
        }
        if choice == 3 {
            if let Some(call) = self.call(t, scope, d) {
                return call;
            }
            return self.matched(t, scope, d);
        }
        match t {
            T::Int => self.int(scope, d, choice),
            T::Nat => self.nat(scope, d, choice),
            T::F64 => self.float(scope, d, choice),
            T::Bool => self.truth(scope, d, choice),
        }
    }

    fn int(&mut self, scope: &Scope, d: usize, choice: usize) -> String {
        let vecs = scope.vecs_of(T::Int);
        if choice == 4 && !vecs.is_empty() {
            let v = self.rng.pick(&vecs);
            return format!("(fold (fun acc x => acc + x) 0 {v})");
        }
        if choice == 5 {
            return format!("(-{})", self.expr(T::Int, scope, d));
        }
        // `/` and `%` less often: half their right sides would be 0.
        let op = self.rng.pick(&["+", "+", "-", "-", "*", "*", "/", "%"]);
        let (a, b) = (self.expr(T::Int, scope, d), self.expr(T::Int, scope, d));
        format!("({a} {op} {b})")
    }

    fn nat(&mut self, scope: &Scope, d: usize, choice: usize) -> String {
        if choice == 4 && !scope.vecs.is_empty() {
            let at = self.rng.below(scope.vecs.len());
            return format!("{}.len", scope.vecs[at].0);
        }
        if choice == 5 {
            let name = self
                .rng
                .pick(&["wrapping_add", "wrapping_sub", "wrapping_mul"]);
            let (a, b) = (self.expr(T::Nat, scope, d), self.expr(T::Nat, scope, d));
            return format!("({name} {a} {b})");
        }
        // `-` goes below 0 half the time, so less of it.
        let op = self.rng.pick(&["+", "+", "+", "*", "*", "-", "/", "%"]);
        let (a, b) = (self.expr(T::Nat, scope, d), self.expr(T::Nat, scope, d));
        format!("({a} {op} {b})")
    }

    /// A new name for a `match` arm to bind.
    fn binder(&mut self) -> String {
        self.bound += 1;
        format!("p{}", self.bound)
    }

    /// A `Sh`: a name that holds one, or one made here.
    fn shape(&mut self, scope: &Scope, d: usize) -> String {
        if !scope.shapes.is_empty() && self.rng.below(2) == 0 {
            return scope.shapes[self.rng.below(scope.shapes.len())].clone();
        }
        match self.rng.below(3) {
            0 => "Dot".to_string(),
            1 => format!("(Circle {})", self.expr(T::F64, scope, d)),
            _ => {
                let (w, h) = (self.expr(T::Int, scope, d), self.expr(T::Nat, scope, d));
                format!("(Rect {w} {h})")
            }
        }
    }

    /// A `match` that gives a `t`: on a variant, an integer or a natural.
    fn matched(&mut self, t: T, scope: &Scope, d: usize) -> String {
        match self.rng.below(3) {
            0 => {
                let on = self.shape(scope, d);
                let (r, w, h) = (self.binder(), self.binder(), self.binder());
                let dot = self.expr(t, scope, d);
                let mut inner = scope.clone();
                inner.vars.push((r.clone(), T::F64));
                let circle = self.expr(t, &inner, d);
                let mut inner = scope.clone();
                inner.vars.push((w.clone(), T::Int));
                inner.vars.push((h.clone(), T::Nat));
                let rect = self.expr(t, &inner, d);
                format!(
                    "(match {on} | Dot => {dot} | Circle {r} => {circle} | Rect {w} {h} => {rect})"
                )
            }
            1 => {
                let on = self.expr(T::Int, scope, d);
                let (a, b, c) = (
                    self.expr(t, scope, d),
                    self.expr(t, scope, d),
                    self.expr(t, scope, d),
                );
                format!("(match {on} | 0 => {a} | 1 => {b} | _ => {c})")
            }
            _ => {
                let on = self.expr(T::Nat, scope, d);
                let k = self.binder();
                let zero = self.expr(t, scope, d);
                let mut inner = scope.clone();
                inner.vars.push((k.clone(), T::Nat));
                let more = self.expr(t, &inner, d);
                format!("(match {on} | 0 => {zero} | {k} + 1 => {more})")
            }
        }
    }

    fn float(&mut self, scope: &Scope, d: usize, choice: usize) -> String {
        let vecs = scope.vecs_of(T::F64);
        if choice == 4 && !vecs.is_empty() {
            return format!("(sum {})", self.rng.pick(&vecs));
        }
        if choice == 5 {
            return format!("(int_to_f64 {})", self.expr(T::Int, scope, d));
        }
        if choice == 6 {
            return format!("(-{})", self.expr(T::F64, scope, d));
        }
        let op = self.rng.pick(&["+", "-", "*", "/", "%"]);
        let (a, b) = (self.expr(T::F64, scope, d), self.expr(T::F64, scope, d));
        format!("({a} {op} {b})")
    }

    fn truth(&mut self, scope: &Scope, d: usize, choice: usize) -> String {
        if choice == 4 {
            return format!("(!{})", self.expr(T::Bool, scope, d));
        }
        if choice < 7 {
            let op = self.rng.pick(&["&&", "||"]);
            let (a, b) = (self.expr(T::Bool, scope, d), self.expr(T::Bool, scope, d));
            return format!("({a} {op} {b})");
        }
        let of = [T::Int, T::F64, T::Nat][self.rng.below(3)];
        let op = self.rng.pick(&["<", "<=", ">", ">=", "==", "!="]);
        let (a, b) = (self.expr(of, scope, d), self.expr(of, scope, d));
        format!("({a} {op} {b})")
    }

    /// The statements of a body, then the expression it gives.
    fn body(&mut self, scope: &mut Scope, result: T, out: &mut String) {
        let mut muts: Vec<(String, T)> = Vec::new();
        for n in 0..self.rng.below(3) {
            let t = if self.rng.below(2) == 0 {
                T::Int
            } else {
                T::F64
            };
            let items: Vec<String> = (0..3).map(|_| self.expr(t, scope, 1)).collect();
            out.push_str(&format!("  let v{n} := [{}]\n", items.join(", ")));
            scope.vecs.push((format!("v{n}"), t));
        }
        if self.rng.below(3) == 0 {
            let (x, y) = (self.expr(T::Int, scope, 1), self.expr(T::F64, scope, 1));
            out.push_str(&format!("  let r0 : Pt := {{x := {x}, y := {y}}}\n"));
            scope.points.push("r0".to_string());
        }
        if self.rng.below(3) == 0 {
            let made = self.shape(scope, 1);
            out.push_str(&format!("  let s0 : Sh := {made}\n"));
            scope.shapes.push("s0".to_string());
        }
        for n in 0..self.rng.below(3) {
            let t = T::any(&mut self.rng);
            let e = self.expr(t, scope, 2);
            out.push_str(&format!("  let x{n} : {} := {e}\n", t.name()));
            scope.vars.push((format!("x{n}"), t));
        }
        for n in 0..1 + self.rng.below(2) {
            let t = T::any(&mut self.rng);
            let e = self.expr(t, scope, 1);
            out.push_str(&format!("  let mut m{n} : {} := {e}\n", t.name()));
            scope.vars.push((format!("m{n}"), t));
            muts.push((format!("m{n}"), t));
        }
        for n in 0..self.rng.below(3) {
            let (name, t) = muts[self.rng.below(muts.len())].clone();
            match self.rng.below(3) {
                0 => {
                    // The loop's own name is an integer in its body.
                    let lo: String = format!("lo{n}");
                    out.push_str(&format!("  let {lo} : Int := {}\n", self.rng.below(2)));
                    out.push_str(&format!("  for i{n} in {lo}..{} do\n", self.rng.below(5)));
                    scope.vars.push((format!("i{n}"), T::Int));
                    let e = self.expr(t, scope, 2);
                    scope.vars.pop();
                    out.push_str(&format!("    {name} := {e}\n"));
                }
                1 => {
                    out.push_str(&format!("  let mut w{n} : Int := 0\n"));
                    let top = self.rng.below(4);
                    out.push_str(&format!("  while w{n} < {top} do\n"));
                    scope.vars.push((format!("w{n}"), T::Int));
                    let e = self.expr(t, scope, 2);
                    out.push_str(&format!("    {name} := {e}\n"));
                    out.push_str(&format!("    w{n} := w{n} + 1\n"));
                }
                _ => {
                    let c = self.expr(T::Bool, scope, 2);
                    let e = self.expr(t, scope, 2);
                    out.push_str(&format!("  if {c} then\n    {name} := {e}\n"));
                }
            }
        }
        let e = self.expr(result, scope, 3);
        out.push_str(&format!("  {e}\n"));
    }

    fn program(seed: u64) -> String {
        let mut gen = Gen {
            rng: Rng::new(seed),
            fns: Vec::new(),
            bound: 0,
        };
        let mut out = String::from(TYPES);
        for n in 0..gen.rng.below(4) {
            let params: Vec<T> = (0..1 + gen.rng.below(3))
                .map(|_| T::any(&mut gen.rng))
                .collect();
            let result = T::any(&mut gen.rng);
            let mut scope = Scope::default();
            out.push_str(&format!("def f{n}"));
            for (i, param) in params.iter().enumerate() {
                out.push_str(&format!(" (a{i} : {})", param.name()));
                scope.vars.push((format!("a{i}"), *param));
            }
            out.push_str(&format!(" : {} :=\n", result.name()));
            gen.body(&mut scope, result, &mut out);
            gen.fns.push((format!("f{n}"), params, result));
        }
        // `main` gives one of each, so that each kind is printed.
        out.push_str("def main : (Int, f64, Bool, Nat) :=\n");
        let mut scope = Scope::default();
        let mut body = String::new();
        gen.body(&mut scope, T::Int, &mut body);
        let last = body.trim_end().rfind('\n').map_or(0, |at| at + 1);
        let int = body[last..].trim().to_string();
        out.push_str(&body[..last]);
        let (float, truth) = (gen.expr(T::F64, &scope, 3), gen.expr(T::Bool, &scope, 3));
        let nat = gen.expr(T::Nat, &scope, 3);
        out.push_str(&format!("  ({int}, {float}, {truth}, {nat})\n"));
        out
    }
}

fn module(seed: u64, src: &str) -> Module {
    let prog = parse(src).unwrap_or_else(|e| panic!("seed {seed}: parse: {e}\n{src}"));
    let checked = check(&prog).unwrap_or_else(|e| panic!("seed {seed}: check: {e}\n{src}"));
    let module = lower(&checked);
    if let Err(why) = module.verify() {
        panic!("seed {seed}: verify: {why}\n{src}");
    }
    module
}

fn on(module: &Module, engine: Engine) -> Result<String, Fault> {
    let mut printed = Vec::new();
    let value = run_with(module, &mut printed, engine);
    assert!(printed.is_empty(), "a generated program prints");
    value.map(|v| v.to_string())
}

/// How many seeds a run takes: `RUCHY_FUZZ_SEEDS`, or `default`.
fn seeds(default: u64) -> std::ops::Range<u64> {
    let first: u64 = std::env::var("RUCHY_FUZZ_FIRST").map_or(0, |n| n.parse().expect("a number"));
    let count = std::env::var("RUCHY_FUZZ_SEEDS").map_or(default, |n| n.parse().expect("a number"));
    first..first + count
}

#[test]
fn a_seed_gives_one_program() {
    assert_eq!(Gen::program(7), Gen::program(7));
    assert_ne!(Gen::program(7), Gen::program(8));
}

/// Over the seeds, each thing the generator can write is written, and
/// both a value and each fault it can reach are given: a generator that
/// had gone quiet would pass every other test here.
#[test]
fn the_programs_hold_what_the_generator_can_write() {
    let all: String = (0..300).map(Gen::program).collect();
    for part in [
        "for i",
        "while w",
        "if ",
        "fold ",
        "sum ",
        "int_to_f64",
        "(f0 ",
        "let v",
        "let x",
        "[2]",
        " % ",
        " / ",
        "&&",
        "||",
        "(!",
        "(-",
        "1e300",
        "<=",
        "!=",
        "[fin v",
        " % 4)]",
        ".len",
        "(wrapping_add ",
        "(wrapping_sub ",
        "(wrapping_mul ",
        "r0.x",
        "r0.y",
        "match s0 | Dot",
        "match (Circle",
        "match (Rect",
        "| 1 => ",
        " + 1 => ",
        ": Nat :=",
    ] {
        assert!(all.contains(part), "no program holds `{part}`");
    }
    // An index that is a name, a natural nothing has bounded.
    let named = ["[x0]", "[m0]", "[a0]"];
    assert!(
        named.iter().all(|index| all.contains(index)),
        "no program reads a vector at a name"
    );
    let (mut values, mut overflows, mut zeros, mut past) = (0, 0, 0, 0);
    for seed in 0..300 {
        match on(&module(seed, &Gen::program(seed)), Engine::Interpreter) {
            Ok(_) => values += 1,
            Err(Fault::Overflow) => overflows += 1,
            Err(Fault::DivideByZero) => zeros += 1,
            Err(Fault::Index { .. }) => past += 1,
            Err(other) => panic!("seed {seed}: {other}"),
        }
    }
    assert!(
        values >= 100 && overflows >= 10 && zeros >= 10 && past >= 10,
        "{values} values, {overflows} overflows, {zeros} divisions by zero, {past} indexes past the end"
    );
}

#[test]
fn the_jit_gives_what_the_interpreter_gives() {
    for seed in seeds(1500) {
        let src = Gen::program(seed);
        let module = module(seed, &src);
        let want = on(&module, Engine::Interpreter);
        let got = on(&module, Engine::Jit);
        assert_eq!(got, want, "seed {seed}:\n{src}");
    }
}

fn done(c: &mut Command) -> (Option<i32>, String, String) {
    let out = c.output().unwrap_or_else(|e| panic!("{e}"));
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap_or_default();
    (out.status.code(), text(out.stdout), text(out.stderr))
}

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
    dir
}

/// With `RUCHY_LEAN` set the Rust leaves out the checks Lean proves,
/// and this test then also checks that leaving them out changes nothing.
#[test]
#[ignore = "needs rustc, and takes a second a program"]
fn the_rust_gives_what_the_interpreter_gives() {
    let dir = scratch("fuzz-rust");
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    let mut unsafes = 0;
    for seed in seeds(60) {
        let src = Gen::program(seed);
        let module = module(seed, &src);
        let (want_out, want_err, status) = match on(&module, Engine::Interpreter) {
            Ok(value) => (format!("{value}\n"), String::new(), 0),
            Err(fault) => (String::new(), format!("program: fault: {fault}\n"), 3),
        };
        // By the command, which is what asks Lean; the name it is given
        // is the name in the text of a fault.
        std::fs::write(dir.join("program"), &src).unwrap_or_else(|e| panic!("{e}"));
        let wrote = done(
            Command::new(env!("CARGO_BIN_EXE_ruchy"))
                .args(["transpile", "program"])
                .current_dir(&dir),
        );
        assert_eq!(
            wrote.0,
            Some(0),
            "seed {seed}: transpile: {}\n{src}",
            wrote.2
        );
        unsafes += wrote.1.matches("unsafe {").count();
        std::fs::write(dir.join("main.rs"), &wrote.1).unwrap_or_else(|e| panic!("{e}"));
        let built = done(
            Command::new(&rustc)
                .args(["--edition", "2021", "-o", "built", "main.rs"])
                .current_dir(&dir),
        );
        assert_eq!(built.0, Some(0), "seed {seed}: rustc: {}\n{src}", built.2);
        let ran = done(&mut Command::new(dir.join("built")));
        assert_eq!(
            ran,
            (Some(status), want_out, want_err),
            "seed {seed}:\n{src}"
        );
    }
    // Shows only that Lean was in use or was not: with it some program
    // of a few dozen has a proven index, read in an `unsafe` block, and
    // without it none has. A run of very few seeds can fail here.
    let lean = std::env::var_os("RUCHY_LEAN").is_some();
    assert_eq!(unsafes > 0, lean, "{unsafes} `unsafe` blocks");
}

/// The module of `--direct` holds the program itself. `main` gives a tuple,
/// which is four places of 8 bytes in its memory.
#[test]
fn the_direct_wasm_gives_what_the_interpreter_gives() {
    let dir = scratch("fuzz-direct");
    let Ok(wasmtime) = std::env::var("RUCHY_WASMTIME") else {
        let needed = std::env::var_os("RUCHY_REQUIRE_WASMTIME");
        return assert_eq!(needed, None, "RUCHY_WASMTIME is not set");
    };
    let harness = dir.join("harness.wat");
    let wat = r#"(module
  (import "m" "main" (func $main (result i32)))
  (import "m" "memory" (memory 1))
  (import "m" "__ruchy_fault" (global $fault (mut i32)))
  (import "m" "__ruchy_depth" (global $depth (mut i32)))
  (func (export "check") (result i64 i64 i32 i64 i32 i32) (local $at i32)
    (local.set $at (call $main))
    (if (global.get $fault) (then (local.set $at (i32.const 0))))
    (i64.load (local.get $at)) (i64.load offset=8 (local.get $at))
    (i32.load offset=16 (local.get $at)) (i64.load offset=24 (local.get $at))
    (global.get $fault) (global.get $depth)))"#;
    std::fs::write(&harness, wat).unwrap_or_else(|e| panic!("{e}"));
    let file = dir.join("program.wasm");
    let (seeds, mut ran_all) = (seeds(300), 0);
    for seed in seeds.clone() {
        let src = Gen::program(seed);
        let module = module(seed, &src);
        let wasm = match ruchy::wasm::emit_direct(&module, &[]) {
            Ok(wasm) => wasm,
            // The one thing here that `--direct` refuses.
            Err(why) if why.ends_with("`%` on floats") => continue,
            Err(why) => panic!("seed {seed}: {why}\n{src}"),
        };
        ran_all += 1;
        std::fs::write(&file, wasm).unwrap_or_else(|e| panic!("{e}"));
        let ran = done(
            Command::new(&wasmtime)
                .args([
                    "run",
                    "-C",
                    "compiler=winch",
                    "-W",
                    "nan-canonicalization=n",
                ])
                .arg(format!("--preload=m={}", file.display()))
                .args(["--invoke", "check"])
                .arg(&harness),
        );
        assert_eq!(ran.0, Some(0), "seed {seed}: {}\n{src}", ran.2);
        let got: Vec<i64> = ran
            .1
            .lines()
            .map(|n| n.parse().expect("a number"))
            .collect();
        let fault = match on(&module, Engine::Interpreter) {
            Ok(tuple) => {
                let parts: Vec<&str> = tuple[1..tuple.len() - 1].split(", ").collect();
                let [int, float, truth, nat] = parts[..] else {
                    panic!("seed {seed}: {tuple}");
                };
                let want = [
                    int.parse().expect("an Int"),
                    float.parse::<f64>().expect("an f64").to_bits() as i64,
                    i64::from(truth == "true"),
                    nat.parse::<u64>().expect("a Nat") as i64,
                ];
                assert_eq!(got[..4], want, "seed {seed}:\n{src}");
                0
            }
            Err(Fault::Overflow) => 1,
            Err(Fault::DivideByZero) => 2,
            Err(Fault::Index { .. }) => 3,
            Err(other) => panic!("seed {seed}: {other}\n{src}"),
        };
        assert_eq!(got[4..], [fault, 0], "seed {seed}:\n{src}");
    }
    // Most hold no such remainder.
    let all = seeds.end - seeds.start;
    assert!(ran_all * 3 >= all, "only {ran_all} of {all} programs ran");
}

#[test]
#[ignore = "needs the runtime and the pinned wasmtime: see wasm/README.md"]
fn the_wasm_module_gives_what_the_interpreter_gives() {
    let dir = scratch("fuzz-wasm");
    let wasmtime = std::env::var("RUCHY_WASMTIME").expect("set RUCHY_WASMTIME");
    for seed in seeds(60) {
        let src = Gen::program(seed);
        let (want_out, want_err, status) = match on(&module(seed, &src), Engine::Interpreter) {
            Ok(value) => (format!("{value}\n"), String::new(), 0),
            Err(fault) => (String::new(), format!("program: fault: {fault}\n"), 3),
        };
        let file = dir.join("program.ruchy");
        std::fs::write(&file, &src).unwrap_or_else(|e| panic!("{e}"));
        let packed = done(
            Command::new(env!("CARGO_BIN_EXE_ruchy"))
                .arg("wasm")
                .arg(&file),
        );
        assert_eq!(packed.0, Some(0), "seed {seed}: {}\n{src}", packed.2);
        let ran = done(
            Command::new(&wasmtime)
                // The fast compiler: only the program in the module is new.
                .args(["run", "-C", "compiler=winch"])
                .args(["-W", "max-wasm-stack=4194304"])
                .arg(file.with_extension("wasm")),
        );
        assert_eq!(
            ran,
            (Some(status), want_out, want_err),
            "seed {seed}:\n{src}"
        );
    }
}
