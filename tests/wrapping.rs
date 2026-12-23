//! `wrapping_add`, `wrapping_sub` and `wrapping_mul` give in every engine what
//! Rust's own methods of these names give for a `u64`, and leave nothing to
//! prove.

#[path = "common/emitted.rs"]
mod emitted;

use ruchy::ir::Module;
use ruchy::vm::{run_with, Engine, Fault};

/// Numbers next to a carry, a borrow or the sign bit, the bytes around the
/// digits, and the two numbers of a well-known hash (FNV-1a).
const EDGES: [u64; 24] = [
    0,
    1,
    2,
    3,
    10,
    47,
    48,
    57,
    58,
    0x7fff_ffff,
    0x8000_0000,
    0xffff_ffff,
    0x1_0000_0000,
    0x1_0000_0001,
    0x100_0000_01b3,
    0x7fff_ffff_ffff_ffff,
    0x8000_0000_0000_0000,
    0x8000_0000_0000_0001,
    0xcbf2_9ce4_8422_2325,
    u64::MAX - 48,
    u64::MAX - 47,
    u64::MAX - 2,
    u64::MAX - 1,
    u64::MAX,
];

/// Each edge value with each, and 300 pairs that look random.
fn pairs() -> Vec<(u64, u64)> {
    let mut state = 20_261_223_u64;
    let mut next = || {
        // SplitMix64.
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    };
    let mut all: Vec<(u64, u64)> = EDGES
        .iter()
        .flat_map(|a| EDGES.iter().map(|b| (*a, *b)))
        .collect();
    all.extend((0..300).map(|_| (next(), next())));
    all
}

type Op = fn(u64, u64) -> u64;

const OPS: [(&str, Op); 3] = [
    ("wrapping_add", u64::wrapping_add),
    ("wrapping_sub", u64::wrapping_sub),
    ("wrapping_mul", u64::wrapping_mul),
];

fn module(src: &str) -> Module {
    let parsed = ruchy::parse::parse(src).unwrap_or_else(|e| panic!("{e}\n{src}"));
    let checked = ruchy::check::check(&parsed).unwrap_or_else(|e| panic!("{e}\n{src}"));
    ruchy::lower::lower(&checked)
}

fn list(of: impl Iterator<Item = u64>) -> String {
    let all: Vec<String> = of.map(|n| n.to_string()).collect();
    format!("[{}]", all.join(", "))
}

/// The two operands of each pair as lists.
fn operands(pairs: &[(u64, u64)]) -> (String, String) {
    (
        list(pairs.iter().map(|p| p.0)),
        list(pairs.iter().map(|p| p.1)),
    )
}

/// Wrapping and checked arithmetic in turn. Each number of the loop is
/// written where one of its operands was: the first, the second, or both.
const MIX: &str = "\
def mix (a : Nat) (b : Nat) (n : Nat) : Nat :=
  let mut h := a
  let mut k := b
  let mut t := 0
  for i in 0..n do
    h := wrapping_mul h k
    h := wrapping_add i h
    k := wrapping_sub i k
    h := wrapping_sub h k
    h := wrapping_add h h
    t := (t * 3 + h % 1000) % 1000003 + i / 7
    if h % 5 == 0 then
      k := wrapping_mul 1099511628211 (wrapping_add k t)
  wrapping_add h t
";

/// What `mix` gives, by Rust's methods.
fn mixed(a: u64, b: u64, n: u64) -> u64 {
    let (mut h, mut k, mut t) = (a, b, 0u64);
    for i in 0..n {
        h = h.wrapping_mul(k);
        h = i.wrapping_add(h);
        k = i.wrapping_sub(k);
        h = h.wrapping_sub(k);
        h = h.wrapping_add(h);
        t = (t * 3 + h % 1000) % 1_000_003 + i / 7;
        if h.is_multiple_of(5) {
            k = 1_099_511_628_211_u64.wrapping_mul(k.wrapping_add(t));
        }
    }
    h.wrapping_add(t)
}

/// The interpreter, machine code and the emitted Rust, each with every
/// number it gives.
#[test]
fn they_give_what_rust_gives() {
    let pairs = pairs();
    let (xs, ys) = operands(&pairs);
    let src = format!(
        "{MIX}
def all (xs ys : Vec Nat n) : (Vec Nat ?, Vec Nat ?, Vec Nat ?) :=
  let mut a := fill xs.len 0
  let mut s := fill xs.len 0
  let mut m := fill xs.len 0
  for i in 0..xs.len do
    a[i] := wrapping_add xs[i] ys[i]
    s[i] := wrapping_sub xs[i] ys[i]
    m[i] := wrapping_mul xs[i] ys[i]
  (a, s, m)

def main : ((Vec Nat ?, Vec Nat ?, Vec Nat ?), Vec Nat 3, Vec Nat 3) :=
  let xs := {xs}
  let written := [wrapping_add 18446744073709551615 2, wrapping_sub 0 1, wrapping_mul 9223372036854775809 3]
  let values := [mix 14695981039346656037 3 100000, fold wrapping_add 7 xs, fold wrapping_mul 7 xs]
  (all xs {ys}, written, values)
"
    );
    let each = OPS.map(|(_, op)| list(pairs.iter().map(|(a, b)| op(*a, *b))));
    let folded = |op: Op| pairs.iter().map(|p| p.0).fold(7, op);
    let values = [
        mixed(0xcbf2_9ce4_8422_2325, 3, 100_000),
        folded(u64::wrapping_add),
        folded(u64::wrapping_mul),
    ];
    let written = [1, u64::MAX, 0x8000_0000_0000_0003];
    let want = format!(
        "(({}), {}, {})",
        each.join(", "),
        list(written.into_iter()),
        list(values.into_iter())
    );
    let module = module(&src);
    for engine in [Engine::Interpreter, Engine::Jit] {
        let got = run_with(&module, &mut Vec::new(), engine);
        assert_eq!(got.as_deref(), Ok(&*want), "{engine:?}");
    }
    let (rust, printed) = emitted::both("wrapping", &src, false);
    assert_eq!(printed, want + "\n");
    // In line, with no check and no helper.
    for (name, _) in OPS {
        assert!(rust.contains(&format!(".{name}(r")), "{name}:\n{rust}");
    }
    assert!(!rust.contains("fn wrapping_"));
}

/// No fault, so nothing to check: not in the list of `prove`, nor among the
/// theorems. The same function with `+`, `-` and `*` has a place for each.
#[test]
fn they_leave_no_obligation() {
    let program = |a: &str, s: &str, m: &str| {
        format!(
            "def f (a b : Nat) : Nat := {m} ({a} a b) ({s} a b)\n\
             def g : Nat -> Nat -> Nat := {s}\n\
             def main : Nat := f 1 (g 2 1)\n"
        )
    };
    let wrapping = module(&program("wrapping_add", "wrapping_sub", "wrapping_mul"));
    assert_eq!(ruchy::oblige::all(&wrapping, &[]), []);
    assert!(wrapping.fns.iter().all(|f| ruchy::vc::goals(f).is_empty()));
    let own = "def add (a b : Nat) : Nat := a + b\n\
               def sub (a b : Nat) : Nat := a - b\n\
               def mul (a b : Nat) : Nat := a * b\n";
    let checked = module(&format!("{own}{}", program("add", "sub", "mul")));
    assert_eq!(ruchy::oblige::all(&checked, &[]).len(), 3);
}

/// What `main` of the Direct WASM module gives, or `None` without wasmtime.
fn in_wasm(name: &str, src: &str) -> Option<String> {
    let wasm = ruchy::wasm::emit_direct(&module(src), &[]).expect("a module");
    let Some(wasmtime) = std::env::var_os("RUCHY_WASMTIME") else {
        let needed = std::env::var_os("RUCHY_REQUIRE_WASMTIME").is_some();
        assert!(!needed, "RUCHY_WASMTIME names no wasmtime");
        return None;
    };
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.wasm"));
    std::fs::write(&path, wasm).expect("write");
    let ran = std::process::Command::new(wasmtime)
        .args(["--invoke", "main"])
        .arg(&path)
        .output()
        .expect("wasmtime");
    assert!(ran.status.success(), "{ran:?}");
    Some(String::from_utf8_lossy(&ran.stdout).trim().to_string())
}

/// The program counts the numbers that are right, also those the emitter
/// works out itself.
#[test]
fn direct_wasm_gives_the_same() {
    let pairs = pairs();
    let (xs, ys) = operands(&pairs);
    let mut tests = String::new();
    let mut wanted = String::new();
    for (name, op) in OPS {
        tests +=
            &format!("    if {name} xs[i] ys[i] == {name}s[i] then\n      right := right + 1\n");
        let all = list(pairs.iter().map(|(a, b)| op(*a, *b)));
        wanted += &format!(" {all}");
    }
    let src = format!(
        "{MIX}
def count (xs ys wrapping_adds wrapping_subs wrapping_muls : Vec Nat n) : Nat :=
  let mut right := 0
  for i in 0..xs.len do
{tests}  right

def main : Nat :=
  let mut right := count {xs} {ys}{wanted}
  if wrapping_add 18446744073709551615 2 == 1 then
    right := right + 1
  if wrapping_sub 0 1 == 18446744073709551615 then
    right := right + 1
  if wrapping_mul 9223372036854775809 3 == 9223372036854775811 then
    right := right + 1
  if mix 14695981039346656037 3 1000 == {} then
    right := right + 1
  right
",
        mixed(0xcbf2_9ce4_8422_2325, 3, 1000)
    );
    let want = (3 * pairs.len() + 4).to_string();
    let spec = run_with(&module(&src), &mut Vec::new(), Engine::Interpreter);
    assert_eq!(spec.as_deref(), Ok(&*want));
    if let Some(got) = in_wasm("wrapping", &src) {
        assert_eq!(got, want);
    }
    // Two reads and one instruction, which needs no runtime to see.
    for ((name, _), code) in OPS.iter().zip([0x7c, 0x7d, 0x7e]) {
        let src = format!("def main : Nat := f 1 2\ndef f (a b : Nat) : Nat := {name} a b\n");
        let wasm = ruchy::wasm::emit_direct(&module(&src), &["f"]).expect("a module");
        let body = [0x20, 0, 0x20, 1, code];
        assert!(wasm.windows(5).any(|w| w == body), "{name}");
    }
}

/// `fold` calls its function by a place in a table, which no built-in has. The
/// module once called the first function instead, here `first`.
#[test]
fn direct_wasm_refuses_them_as_values() {
    for (name, _) in OPS {
        let src = format!(
            "def first (a b : Nat) : Nat := a\n\
             def main : Nat := first (fold {name} 7 [1, 2]) 0\n"
        );
        let why = ruchy::wasm::emit_direct(&module(&src), &[]).expect_err(name);
        assert_eq!(
            why,
            format!("direct WASM does not yet support built-in value `{name}`")
        );
        // In a function of its own it is a call as any other.
        let src = src.replace(name, &format!("(fun a b => {name} a b)"));
        let want = run_with(&module(&src), &mut Vec::new(), Engine::Interpreter);
        if let Some(got) = in_wasm(&format!("fold-{name}"), &src) {
            assert_eq!(want.as_deref(), Ok(&*got));
        }
    }
}

/// Nor does it take those built-ins it can write in line, once they are given
/// to a function or put in a value: that would call another function.
#[test]
fn direct_wasm_writes_a_built_in_in_line_or_refuses_it() {
    for (name, from, to, one) in [
        ("int_to_f64", "Int", "f64", "3"),
        ("f64_to_f32", "f64", "f32", "3.5"),
        ("f32_to_f64", "f32", "f64", "(f64_to_f32 3.5)"),
    ] {
        let ap = format!("def ap (g : {from} -> {to}) (x : {from}) : {to} := g x\n");
        let given = format!("{ap}def main : {to} := ap {name} {one}\n");
        let kept = format!("def main : {to} :=\n  let p := ({name}, 1)\n  p.1 {one}\n");
        let made = format!("def mk (n : Nat) : {from} -> {to} := {name}\n");
        let made = format!("{made}def main : {to} :=\n  let g := mk 0\n  g {one}\n");
        for src in [given, kept, made] {
            let Ok(ast) = ruchy::parse::parse(&src) else {
                panic!("{src}");
            };
            if ruchy::check::check(&ast).is_err() {
                continue; // a tuple may not hold a function
            }
            let why = ruchy::wasm::emit_direct(&module(&src), &[]).expect_err(&src);
            let wanted = format!("direct WASM does not yet support built-in value `{name}`");
            assert_eq!(why, wanted, "{src}");
        }
        let called = format!("def main : {to} :=\n  let g := {name}\n  g {one}\n");
        let mapped = format!("def main : {to} := (map {name} [{one}, {one}])[1]\n");
        for (n, src) in [called, mapped].iter().enumerate() {
            let want = run_with(&module(src), &mut Vec::new(), Engine::Interpreter);
            if let Some(got) = in_wasm(&format!("{name}-{n}"), src) {
                // A runtime writes `3` for `3.0`.
                let number = |text: &str| text.trim().parse::<f64>().expect(text);
                assert_eq!(number(&want.expect(src)), number(&got), "{src}");
            }
        }
    }
}

/// A place before the first, such as `c - 48` for a byte below `0`, is far
/// past the end of the vector once it has wrapped.
#[test]
fn a_place_that_wrapped_is_outside_the_vector() {
    let src = "def digit (v : Vec f64 n) (c : Nat) : Nat := nat (fin v (wrapping_sub c 48)) + 1\n\
               def main : Nat := digit [0.0, 1.0, 2.0] 40\n";
    let outside = Fault::Index {
        index: (u64::MAX - 7).into(),
        len: 3,
    };
    for engine in [Engine::Interpreter, Engine::Jit] {
        let got = run_with(&module(src), &mut Vec::new(), engine);
        assert_eq!(got, Err(outside.clone()));
    }
    // A module with a fault gives 0. Without one here it would give the place
    // and 1, which fits.
    if let Some(got) = in_wasm("wrapped-place", src) {
        assert_eq!(got, "0");
    }
}
