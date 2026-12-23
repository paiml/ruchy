//! What `lean/Ruchy/Ir.lean` says a program means, held to the interpreter.
//!
//! Every operation on numbers, on every pair of edge values; places at the
//! ends of a vector and of a string, and loops at the ends of the numbers;
//! and whole programs. Both sides write the value or the fault as text, bits
//! for floats, and the texts must be the same.

use super::{constant, program};
use crate::ast::{BinOp, UnOp};
use crate::effect::Effects;
use crate::ir::{Const, Func, Module, Op};
use crate::types::Ty;
use crate::value::Value;
use crate::vm::{Engine, Fault, Ready};
use std::collections::BTreeMap;

/// The text `Ruchy.Val.text` writes.
fn text(v: &Value) -> String {
    let all = |items: &[Value]| items.iter().map(text).collect::<Vec<_>>().join(", ");
    match v {
        Value::Nat(n) => format!("nat {n}"),
        Value::Int(i) => format!("int {i}"),
        Value::F64(x) => format!("f64 {}", x.to_bits()),
        Value::F32(x) => format!("f32 {}", x.to_bits()),
        Value::Bool(b) => format!("bool {b}"),
        Value::Str(s) => format!("str {:?}", s.as_bytes()),
        Value::Agg(items) => format!("({})", all(items)),
        Value::Variant(tag, items) => format!("{tag}({})", all(items.as_slice())),
        _ => "a function".to_string(),
    }
}

/// What the interpreter gives for `main`, as `Ruchy.Out.text` writes it.
/// Nothing for a fault that `Ir.lean` leaves out: calls too deep, or too
/// many registers.
fn interpreted(module: &Module) -> Option<String> {
    let ready = Ready::new(module, Engine::Interpreter).expect("a module that runs");
    Some(match ready.call("main", Vec::new(), &|_| Ok(())) {
        Ok(v) => text(&v),
        Err(Fault::Overflow) => "fault: overflow".to_string(),
        Err(Fault::DivideByZero) => "fault: divide by zero".to_string(),
        Err(Fault::Index { index, len }) => format!("fault: index {index} of {len}"),
        Err(Fault::Requires(f)) => format!("fault: requires of {f}"),
        Err(Fault::Ensures(f)) => format!("fault: ensures of {f}"),
        Err(Fault::Memory) => "fault: memory".to_string(),
        Err(_) => return None,
    })
}

/// A module whose `main` gives what `ops` leave in the register `out`.
fn module(regs: Vec<Ty>, mut body: Vec<Op>, out: u32) -> Module {
    let ret = regs[out as usize].clone();
    body.push(Op::Ret(out));
    let main = Func {
        name: "main".to_string(),
        total: false,
        tool: false,
        export: false,
        effects: Effects::PURE,
        params: Vec::new(),
        regs,
        ret,
        body,
        requires: Vec::new(),
        result: None,
        ensures: Vec::new(),
    };
    Module {
        types: BTreeMap::new(),
        fns: vec![main],
    }
}

fn values() -> Vec<(Ty, Vec<Const>)> {
    let floats = [
        0.0,
        -0.0,
        1.0,
        -1.5,
        0.1,
        3.0,
        1e-310,
        1e300,
        f64::MAX,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
    ];
    let singles = [
        0.0,
        -0.0,
        1.0,
        -1.5,
        0.1,
        1e-40,
        3e38,
        f32::MAX,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NAN,
    ];
    let strs = ["", "a", "b", "ab", "é"];
    vec![
        (
            Ty::Nat,
            [0, 1, 2, 7, 1 << 32, u64::MAX - 1, u64::MAX]
                .map(Const::Nat)
                .to_vec(),
        ),
        (
            Ty::Int,
            [0, 1, -1, 2, 7, -7, i64::MIN, i64::MIN + 1, i64::MAX]
                .map(Const::Int)
                .to_vec(),
        ),
        (Ty::F64, floats.map(Const::F64).to_vec()),
        (Ty::F32, singles.map(Const::F32).to_vec()),
        (Ty::Bool, [false, true].map(Const::Bool).to_vec()),
        (Ty::Str, strs.map(|s| Const::Str(s.to_string())).to_vec()),
    ]
}

/// Each operation on each pair of values it takes: the Lean term, and what
/// the interpreter gives.
fn table() -> Vec<(String, String)> {
    use BinOp::{Add, Div, Eq, Ge, Gt, Le, Lt, Mul, Ne, Rem, Sub};
    let mut all = Vec::new();
    for (ty, values) in values() {
        let ops: &[BinOp] = match ty {
            Ty::Bool | Ty::Str => &[Eq, Ne],
            Ty::F64 | Ty::F32 => &[Add, Sub, Mul, Div, Eq, Ne, Lt, Le, Gt, Ge],
            _ => &[Add, Sub, Mul, Div, Rem, Eq, Ne, Lt, Le, Gt, Ge],
        };
        for (op, a, b) in ops.iter().flat_map(|op| {
            let pairs = values
                .iter()
                .flat_map(|a| values.iter().map(move |b| (a, b)));
            pairs.map(move |(a, b)| (*op, a, b))
        }) {
            let ret = match op {
                Add | Sub | Mul | Div | Rem => ty.clone(),
                _ => Ty::Bool,
            };
            let body = vec![
                Op::Const(0, a.clone()),
                Op::Const(1, b.clone()),
                Op::Bin(2, op, 0, 1),
            ];
            let gives = interpreted(&module(vec![ty.clone(), ty.clone(), ret], body, 2));
            let name = super::bin(op).expect("an operation");
            all.push((
                format!("bin {name} ({}) ({})", constant(a), constant(b)),
                gives.expect("no calls"),
            ));
        }
        let (op, name) = match ty {
            Ty::Bool => (UnOp::Not, ".not"),
            Ty::Int | Ty::F64 | Ty::F32 => (UnOp::Neg, ".neg"),
            _ => continue,
        };
        for a in &values {
            let body = vec![Op::Const(0, a.clone()), Op::Un(1, op, 0)];
            let gives = interpreted(&module(vec![ty.clone(), ty.clone()], body, 1));
            all.push((
                format!("un {name} ({})", constant(a)),
                gives.expect("no calls"),
            ));
        }
    }
    all
}

/// Places in and outside a vector and a string, read and written, and loops
/// over the least and the greatest numbers.
fn places() -> Vec<Module> {
    let nats = |ns: &[u64]| ns.iter().map(|n| Const::Nat(*n)).collect::<Vec<_>>();
    let ints = |ns: &[i64]| ns.iter().map(|n| Const::Int(*n)).collect::<Vec<_>>();
    let vector = Ty::Vec(Box::new(Ty::Nat), crate::types::Size::Unknown);
    let mut all = Vec::new();
    for (ty, places) in [
        (Ty::Nat, nats(&[0, 1, 2, 3, 1 << 32, u64::MAX])),
        (Ty::Int, ints(&[0, 2, 3, -1, i64::MIN, i64::MAX])),
    ] {
        for at in places {
            let numbers = (0..3).map(|k| Op::Const(k, Const::Nat(5 + u64::from(k))));
            let mut body: Vec<Op> = numbers.collect();
            body.extend([Op::List(3, vec![0, 1, 2]), Op::Const(4, at.clone())]);
            let regs = |last: &Ty| {
                let (n, v) = (Ty::Nat, vector.clone());
                vec![n.clone(), n.clone(), n, v, ty.clone(), last.clone()]
            };
            for (last, ty) in [
                (Op::Index(5, 3, 4), &Ty::Nat),
                (Op::SetIndex(5, 3, 4, 0), &vector),
                (Op::Len(5, 3), &Ty::Nat),
            ] {
                let mut body = body.clone();
                body.push(last);
                all.push(module(regs(ty), body, 5));
            }
            for text in ["", "né"] {
                let body = vec![
                    Op::Const(0, Const::Str(text.to_string())),
                    Op::Const(1, at.clone()),
                    Op::Len(2, 0),
                    Op::Index(3, 0, 1),
                    Op::Bin(4, BinOp::Add, 2, 3),
                ];
                let regs = vec![Ty::Str, ty.clone(), Ty::Nat, Ty::Nat, Ty::Nat];
                all.push(module(regs, body, 4));
            }
        }
    }
    let (least, most) = (i64::MIN, i64::MAX);
    for (ty, from, to) in [
        (
            Ty::Nat,
            nats(&[0, 3, 3, 5, u64::MAX - 2]),
            nats(&[3, 0, 3, 6, u64::MAX]),
        ),
        (
            Ty::Int,
            ints(&[-2, 2, least, most - 1, most]),
            ints(&[2, -2, least + 2, most, least]),
        ),
    ] {
        for (lo, hi) in from.into_iter().zip(to) {
            // The last of them, and how many.
            let turn = vec![Op::Move(2, 3), Op::Bin(4, BinOp::Add, 4, 5)];
            let body = vec![
                Op::Const(0, lo.clone()),
                Op::Const(1, hi),
                Op::Const(2, lo),
                Op::Const(4, Const::Nat(0)),
                Op::Const(5, Const::Nat(1)),
                Op::For(3, 0, 1, turn),
                Op::Tuple(6, vec![2, 4]),
            ];
            let (t, n) = (ty.clone(), Ty::Nat);
            let both = Ty::Tuple(vec![t.clone(), n.clone()]);
            let regs = vec![t.clone(), t.clone(), t.clone(), t, n.clone(), n, both];
            all.push(module(regs, body, 6));
        }
    }
    all
}

/// Programs for what the tables do not reach: loops, `break`s, calls,
/// contracts, records, sum types, vectors and the built-ins of `Prims.lean`.
const PROGRAMS: &[&str] = &[
    // The end of a `for` is read once, and an empty one leaves things as they are.
    "def main : Nat :=\n  let mut n := 5\n  let mut s := 0\n  for i in 0..n do\n    n := n + 1\n    s := s + i\n  for i in 7..3 do\n    s := s + 1000\n  s * 100 + n\n",
    // Loops that end by a condition, in each other.
    "def main : Nat :=\n  let mut s := 0\n  let mut i := 0\n  while i < 10 && s < 900 do\n    let mut j := 0\n    while j < i || j == 0 do\n      j := j + 1\n      if j % 3 != 0 then\n        s := s + i * j\n    i := i + 1\n  s\n",
    // Vectors are values: a copy keeps what it had.
    "def main : Nat :=\n  let ⟨n, v⟩ := fill 5 1\n  let mut a := v\n  let mut b := a\n  for i in 0..5 do\n    a[i] := i * i\n  b[2] := 9\n  let mut s := 0\n  for i in 0..5 do\n    s := s * 10 + a[i] % 10 + b[i]\n  s\n",
    // Places outside a vector.
    "def main : Nat :=\n  let ⟨n, v⟩ := fill 5 1\n  let mut s := 0\n  for i in 0..6 do\n    s := s + v[i]\n  s\n",
    "def main : Nat :=\n  let ⟨n, v⟩ := fill 3 1\n  let mut a := v\n  a[3] := 1\n  a[0]\n",
    // Numbers that do not fit.
    "def main : Nat :=\n  let mut x := 1\n  for i in 0..70 do\n    x := x * 2\n  x\n",
    "def main : Nat :=\n  let mut x := 5\n  for i in 0..6 do\n    x := x - 1\n  x\n",
    "def main : Int :=\n  let mut x : Int := 100\n  for i in 0..9 do\n    x := (0 - x) * 7 / 3 % 1000\n  x\n",
    // Arithmetic modulo 2^64.
    "def edge (i : Nat) : Nat :=\n  if i < 3 then i else if i < 6 then 9223372036854775804 + i else 18446744073709551607 + i\ndef main : Nat :=\n  let mut s := 7\n  for i in 0..9 do\n    for j in 0..9 do\n      s := wrapping_mul (wrapping_add s (wrapping_mul (edge i) (edge j))) 1099511628211\n      s := wrapping_add (wrapping_mul s 31) (wrapping_add (edge i) (edge j))\n      s := wrapping_sub (wrapping_mul s 5) (wrapping_sub (edge i) (edge j))\n  s\n",
    // Calls in calls, and a contract that holds and one that does not.
    "def fib (n : Nat) : Nat := if n < 2 then n else fib (n - 1) + fib (n - 2)\ndef main : Nat := fib 12\n",
    "def half (n : Nat) : Nat requires n % 2 == 0 ensures result * 2 == n :=\n  n / 2\ndef main : Nat := half 10 + half 7\n",
    "def wrong (n : Nat) : Nat ensures result > n :=\n  n / 2\ndef main : Nat := wrong 3\n",
    // Records and sum types.
    "type P := {x : f64, y : f64}\ndef sq (p : P) : f64 := p.x * p.x + p.y * p.y\ndef main : f64 :=\n  let mut p := {x := 3.0, y := 4.0}\n  p := {x := p.y + 2.0, y := p.x}\n  sq p\n",
    "type S := | Dot | Circle f64 | Rect f64 f64\ndef area (s : S) : f64 := match s | Dot => 0.0 | Circle r => 3.0 * r * r | Rect w h => w * h\ndef main : f64 := area Dot + area (Circle 2.0) * area (Rect 1.5 4.0)\n",
    "type L := | Nil | Cons Int L\ndef build (n : Int) (l : L) : L := if n == 0 then l else build (n - 1) (Cons n l)\ndef total_of (l : L) (acc : Int) : Int := match l | Nil => acc | Cons x rest => total_of rest (acc + x)\ndef main : Int := total_of (build 50 Nil) 0\n",
    // Floats in loops, sums and the built-ins that convert.
    "def main : f64 :=\n  let ⟨n, z⟩ := zeros 40\n  let mut a := z\n  for i in 0..40 do\n    a[i] := sqrt_f64 (nat_to_f64 i) / 3.0\n  let mut s := 0.0\n  for i in 0..40 do\n    s := s * 0.5 + max_f64 a[i] (min_f64 2.0 (abs_f64 (1.0 - a[i])))\n  s + sum a\n",
    // Names and texts that are not ASCII.
    "def fois_é (n : Nat) (é : Str) : Nat := n * é.len\ndef main : Nat := fois_é 3 \"né\\n→\"\n",
    "def main : f32 :=\n  let mut s := f64_to_f32 0.1\n  for i in 0..30 do\n    s := s * f64_to_f32 1.5 - nat_to_f32 i\n  s\n",
];

fn compiled(src: &str) -> Result<Module, String> {
    let ast = crate::parse::parse(src).map_err(|e| e.to_string())?;
    let typed = crate::check::check(&ast).map_err(|e| e.to_string())?;
    Ok(crate::lower::lower(&typed))
}

/// Runs Lean on the cases, some at the same time, and names those whose
/// text is not the one the interpreter gives.
fn compare(head: &str, cases: &[(String, String)], part: usize) -> Vec<String> {
    let lean = std::env::var_os("RUCHY_LEAN").expect("RUCHY_LEAN names a Lean binary");
    let lib = crate::lean_lib::library(&lean).expect("the library compiles");
    let run = |cases: &[(String, String)]| {
        let mut file =
            format!("import Ruchy.Prims\nopen Ruchy\nset_option maxRecDepth 100000\n{head}\n");
        for (n, (term, _)) in cases.iter().enumerate() {
            file += &format!("#eval IO.println (\"@{n} \" ++ ({term}).text)\n");
        }
        let printed = crate::lean::check_with(&lean, &file, crate::lean::BUDGET, &lib.path);
        let printed = printed.expect("Lean runs");
        let said: BTreeMap<usize, &str> = printed
            .lines()
            .filter_map(|l| l.strip_prefix('@')?.split_once(' '))
            .filter_map(|(n, said)| Some((n.parse().ok()?, said)))
            .collect();
        let error = printed
            .lines()
            .find(|l| l.contains("error"))
            .unwrap_or("nothing");
        let mut wrong = Vec::new();
        for (n, (term, wanted)) in cases.iter().enumerate() {
            let got = said.get(&n).copied().unwrap_or(error);
            if got != wanted {
                let term: String = term.chars().take(400).collect();
                wrong.push(format!(
                    "{term}\n  the interpreter: {wanted}\n  Lean: {got}"
                ));
            }
        }
        wrong
    };
    std::thread::scope(|s| {
        let parts: Vec<_> = cases
            .chunks(part)
            .map(|c| s.spawn(move || run(c)))
            .collect();
        parts
            .into_iter()
            .flat_map(|p| p.join().expect("a part"))
            .collect()
    })
}

#[test]
#[ignore = "needs RUCHY_LEAN to name the binary of the pinned Lean"]
fn every_operation_gives_in_lean_what_the_interpreter_gives() {
    let cases = table();
    assert!(cases.len() > 4000, "{}", cases.len());
    let wrong = compare("", &cases, 800);
    assert!(
        wrong.is_empty(),
        "{} differ:\n{}",
        wrong.len(),
        wrong[..wrong.len().min(10)].join("\n")
    );
}

#[test]
#[ignore = "needs RUCHY_LEAN to name the binary of the pinned Lean"]
fn programs_give_in_lean_what_the_interpreter_gives() {
    let programs = PROGRAMS.iter().map(|src| {
        let module = compiled(src);
        module.unwrap_or_else(|e| panic!("{e}\n{src}"))
    });
    let mut cases = Vec::new();
    for module in programs.chain(places()) {
        module.verify().expect("a program");
        let gives = interpreted(&module).expect("few calls");
        let prog = program(&module, &mut vec!["main".to_string()]);
        let prog = prog.unwrap_or_else(|e| panic!("{e}\n{}", module.dump()));
        cases.push((format!("Prog.run {prog} prims 100000 \"main\" []"), gives));
    }
    let wrong = compare("", &cases, 12);
    assert!(
        wrong.is_empty(),
        "{} differ:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

const PRIMS: &str = include_str!("../lean/Ruchy/Prims.lean");

/// The built-ins that the functions of a module use.
fn builtins(module: &Module) -> Vec<String> {
    fn all(ops: &[Op], names: &mut Vec<String>) {
        for op in ops {
            if let Op::Prim(_, name, _) = op {
                names.push(name.clone());
            }
            let inner = crate::rust::inner(op);
            inner.into_iter().for_each(|ops| all(ops, names));
        }
    }
    let mut names = Vec::new();
    for f in &module.fns {
        all(&f.body, &mut names);
        let conds = f.requires.iter().chain(&f.ensures);
        conds.for_each(|c| all(&c.ops, &mut names));
    }
    names
}

/// The programs of the list that `RUCHY_PROGRAMS` names, one path a line:
/// those that take no time here, since Lean needs a thousand times longer.
#[test]
#[ignore = "needs RUCHY_LEAN, and RUCHY_PROGRAMS to name a list of programs"]
fn listed_programs_give_in_lean_what_the_interpreter_gives() {
    let Some(list) = std::env::var_os("RUCHY_PROGRAMS") else {
        return;
    };
    let list = std::fs::read_to_string(list).expect("a list");
    let (mut cases, mut paths) = (Vec::new(), Vec::new());
    let mut left: BTreeMap<String, usize> = BTreeMap::new();
    for path in list.lines() {
        let Ok(src) = std::fs::read_to_string(path) else {
            continue; // a folder with a program's name
        };
        let Ok(module) = compiled(&src) else {
            *left.entry("does not compile".to_string()).or_default() += 1;
            continue;
        };
        // The names that `Prims.lean` has a meaning for.
        let known = |name: &str| PRIMS.contains(&format!("  | \"{name}\", ["));
        if let Some(name) = builtins(&module).into_iter().find(|n| !known(n)) {
            *left.entry(format!("uses `{name}`")).or_default() += 1;
            continue;
        }
        let prog = match program(&module, &mut vec!["main".to_string()]) {
            Ok(prog) => prog,
            Err(e) => {
                let why = e.split_once(": ").map_or(e.as_str(), |(_, why)| why);
                *left.entry(why.to_string()).or_default() += 1;
                continue;
            }
        };
        let start = std::time::Instant::now();
        let gives = interpreted(&module);
        match gives {
            Some(gives) if start.elapsed().as_micros() < 1500 => {
                cases.push((format!("Prog.run {prog} prims 100000 \"main\" []"), gives));
                paths.push(path);
            }
            _ => *left.entry("takes long".to_string()).or_default() += 1,
        }
    }
    let wrong = compare("", &cases, cases.len().div_ceil(16).max(1));
    let same = cases.len() - wrong.len();
    println!("{same} the same, left out {left:?}");
    assert!(
        wrong.is_empty(),
        "{} differ:\n{}",
        wrong.len(),
        wrong[..wrong.len().min(8)].join("\n")
    );
}

#[test]
fn what_lean_has_no_meaning_for_is_refused() {
    let refused = |src: &str| {
        let module = compiled(src).unwrap_or_else(|e| panic!("{e}\n{src}"));
        program(&module, &mut vec!["main".to_string()]).expect_err("refused")
    };
    assert_eq!(
        refused("def main : f64 :=\n  let ⟨n, a⟩ := zeros 3\n  sum (a + a)\n"),
        "`main`: .add of two `Vec f64 ?`"
    );
    assert_eq!(
        refused("def twice (f : Nat -> Nat) : Nat := f (f 1)\ndef main : Nat := twice (fun x => x + 1)\n"),
        "`main`: a function as a value"
    );
}
