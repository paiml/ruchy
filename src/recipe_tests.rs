//! The rewrites against the interpreter, and against Lean, which must
//! also refuse a version that a recipe did not make.

use super::{apply, parse, proof, Step};
use crate::ast::BinOp;
use crate::ir::{Const, Module, Op};

/// `rows` has a loop in a loop, with a count of its own for each run.
const ROWS: &str = "\
def rows (a : Vec f64 ?) (x : Vec f64 ?) (o : Vec f64 n) : Vec f64 n requires o.len * x.len <= a.len :=
  let mut y := o
  let mut sofar := 0.0
  for i in 0..o.len do
    let mut s := 0.0
    for j in 0..x.len do
      s := s + a[i * x.len + j] * x[j]
    sofar := sofar * 0.5 + s
    y[i] := s + sofar
  y

def main : f64 :=
  let ⟨na, za⟩ := zeros 400
  let mut a := za
  for i in 0..400 do
    a[i] := nat_to_f64 (i * 7 % 11) * 0.3
  let ⟨nx, zx⟩ := zeros 5
  let mut x := zx
  for i in 0..5 do
    x[i] := nat_to_f64 i - 1.7
  let ⟨no, zo⟩ := zeros LENGTH
  sum (rows a x zo)
";

fn module(src: &str) -> Module {
    let ast = crate::parse::parse(src).unwrap_or_else(|e| panic!("{e}\n{src}"));
    let typed = crate::check::check(&ast).unwrap_or_else(|e| panic!("{e}\n{src}"));
    crate::lower::lower(&typed)
}

fn step(func: &str, which: usize, turns: u32) -> Step {
    Step {
        func: func.to_string(),
        which,
        turns,
    }
}

#[test]
fn a_recipe_is_read_line_by_line() {
    let text = "-- a note\njam rows 0 8 -- and why\n\n  jam cols 12 2\n";
    assert_eq!(
        parse(text),
        Ok(vec![step("rows", 0, 8), step("cols", 12, 2)])
    );
    for (text, line) in [
        ("jam rows 0 1", 1),
        ("\njam rows 0 65", 2),
        ("jam rows x 4", 1),
        ("unroll f 0 4", 1),
        ("jam f 0", 1),
    ] {
        let wanted =
            format!("line {line}: a step is `jam <function> <loop> <turns>`, with 2 to 64 turns");
        assert_eq!(parse(text), Err(wanted), "{text}");
    }
}

/// Every count of turns from none to more than two rounds.
#[test]
fn several_turns_at_once_give_what_the_turns_give() {
    for length in 0..18 {
        let plain = module(&ROWS.replace("LENGTH", &length.to_string()));
        let wanted = crate::vm::run(&plain).expect("a value");
        for turns in [2, 3, 8] {
            let (fast, _) = apply(&plain, &[step("rows", 0, turns)]).expect("a version");
            fast.verify().expect("a program");
            assert_eq!(
                crate::vm::run(&fast).expect("a value"),
                wanted,
                "{length} by {turns}"
            );
        }
    }
}

#[test]
fn a_loop_that_cannot_be_done_so_says_why() {
    let why = |src: &str, s: Step| apply(&module(src), &[s]).expect_err("no version");
    let src = "\
def f (n : Nat) (m : Nat) : Nat :=
  let mut s := 0
  for i in 0..n do
    for j in 0..m do
      s := s + i * j
  for i in 0..n do
    for j in 0..i do
      let t := j
      s := s + 0 * t
  for i in 0..n do
    s := s + 1
  s
def main : Nat := f 3 4
";
    assert_eq!(
        why(src, step("f", 0, 4)),
        "jam f 0 4: a turn uses what an earlier turn wrote"
    );
    assert_eq!(
        why(src, step("f", 1, 4)),
        "jam f 1 4: no `for` directly inside the loop"
    );
    assert_eq!(
        why(src, step("f", 5, 4)),
        "jam f 5 4: the function has 5 loops"
    );
    assert_eq!(why(src, step("g", 0, 4)), "no function `g`");
    let rows = "\
def f (n : Nat) (o : Vec Nat k) : Vec Nat k :=
  let mut y := o
  for i in 0..o.len do
    let mut s := 0
    for j in 0..i do
      s := s + j * n
    y[i] := s
  y
def main : Nat :=
  let ⟨n, v⟩ := fill 9 1
  let y := f 3 v
  y[8]
";
    let wanted = "jam f 0 4: the inner loop does not run over the same numbers in each turn";
    assert_eq!(why(rows, step("f", 0, 4)), wanted);
}

/// Loops that no program here can say in Ruchy, and one that counts `Int`s.
#[test]
fn a_loop_of_another_kind_is_kept_as_it_is() {
    let src = "\
def f (k : Nat) : Nat :=
  let mut s := 0
  for turn in 0..4 do
    for j in 0..k do
      s := s + j
  s
def main : Nat := f 5
";
    let error = |m: &Module, f: &str| apply(m, &[step(f, 0, 4)]).expect_err("no version");
    let wanted = "jam f 0 4: the loop does not count `Nat`s";
    assert_eq!(error(&module(src), "f"), wanted);
    for leaves in [Op::Break(0), Op::Ret(0)] {
        let mut m = module(&ROWS.replace("LENGTH", "4"));
        edit(&mut m, &mut |op| match op {
            Op::For(_, _, _, body) => {
                body.push(leaves.clone());
                true
            }
            _ => false,
        });
        assert_eq!(error(&m, "rows"), "jam rows 0 4: a turn can leave the loop");
    }
}

/// Whether Lean says that `fast` gives what `plain` gives.
fn accepted(plain: &Module, fast: &Module, done: &[super::Done]) -> bool {
    let lean = std::env::var_os("RUCHY_LEAN").expect("RUCHY_LEAN names a Lean binary");
    let lib = crate::lean_lib::library(&lean).expect("the library compiles");
    let file = proof(plain, fast, done, "main").expect("a file");
    let printed = crate::lean::check_with(&lean, &file, crate::lean::BUDGET, &lib.path);
    crate::vc::rests_on_logic("same", &printed.expect("Lean runs"))
}

#[test]
#[ignore = "needs RUCHY_LEAN to name the binary of the pinned Lean"]
fn lean_accepts_what_a_recipe_makes_and_nothing_else() {
    let plain = module(&ROWS.replace("LENGTH", "11"));
    let (fast, done) = apply(&plain, &[step("rows", 0, 4)]).expect("a version");
    let mut versions = vec![(fast.clone(), true), (plain.clone(), false)];
    // One thing wrong in each: a sum that is a difference, a turn left out,
    // the turns after the rounds, a register, and another function.
    let mut wrong = |change: &dyn Fn(&mut Module)| {
        let mut version = fast.clone();
        change(&mut version);
        assert_ne!(version, fast);
        versions.push((version, false));
    };
    wrong(&|m| {
        edit(m, &mut |op| match op {
            Op::Bin(_, op @ BinOp::Add, ..) => {
                *op = BinOp::Sub;
                true
            }
            _ => false,
        })
    });
    wrong(&|m| {
        edit(m, &mut |op| match op {
            Op::Const(_, Const::Nat(n @ 3)) => {
                *n = 2;
                true
            }
            _ => false,
        })
    });
    wrong(&|m| {
        edit(m, &mut |op| match op {
            Op::If(_, rounds, _) => {
                rounds.pop();
                true
            }
            _ => false,
        })
    });
    wrong(&|m| {
        edit(m, &mut |op| match op {
            Op::Index(_, _, i) => {
                *i += 1;
                true
            }
            _ => false,
        })
    });
    wrong(&|m| {
        m.fns.iter_mut().filter(|f| f.name == "main").for_each(|f| {
            f.body.remove(0);
        })
    });
    std::thread::scope(|s| {
        for (n, (version, right)) in versions.iter().enumerate() {
            let (plain, done) = (&plain, &done);
            s.spawn(move || assert_eq!(accepted(plain, version, done), *right, "version {n}"));
        }
    });
}

/// Changes the first operation of `rows` that `f` changes.
fn edit(m: &mut Module, f: &mut dyn FnMut(&mut Op) -> bool) {
    fn go(ops: &mut [Op], f: &mut dyn FnMut(&mut Op) -> bool) -> bool {
        ops.iter_mut().any(|op| {
            f(op)
                || match op {
                    Op::If(_, a, b) => go(a, f) || go(b, f),
                    Op::Block(b) | Op::Loop(b) | Op::For(_, _, _, b) => go(b, f),
                    _ => false,
                }
        })
    }
    let rows = m.fns.iter_mut().find(|f| f.name == "rows").expect("rows");
    assert!(go(&mut rows.body, f), "nothing to change");
}

/// How many loops there are in the loop that does the rounds of `jam f 0`.
fn loops_in_rounds(m: &Module) -> usize {
    fn all(ops: &[Op]) -> usize {
        let inside = |op: &Op| crate::rust::inner(op).into_iter().map(all).sum::<usize>();
        let this = |op: &Op| usize::from(matches!(op, Op::For(..))) + inside(op);
        ops.iter().map(this).sum()
    }
    let f = m.fns.iter().find(|f| f.name == "f").expect("f");
    let some = f.body.iter().find_map(|op| match op {
        Op::If(_, rounds, _) => rounds.iter().find(|op| matches!(op, Op::For(..))),
        _ => None,
    });
    all(crate::rust::inner(some.expect("rounds"))[0])
}

/// Two loops one after the other in a turn, and loops three deep: each of
/// them is one with that of the next turn, so none is there twice.
#[test]
#[ignore = "needs RUCHY_LEAN to name the binary of the pinned Lean"]
fn every_loop_of_a_turn_is_one_with_that_of_the_next() {
    let two = "\
def f (a : Vec f64 k) (cols : Nat) (o : Vec f64 n) : Vec f64 n requires o.len * cols <= a.len :=
  let mut y := o
  for i in 0..o.len do
    let mut s := 0.0
    for j in 0..cols do
      s := s + a[i * cols + j]
    let mean := s * 0.25
    let mut v := 0.0
    for h in 0..cols do
      v := v + (a[i * cols + h] - mean) * (a[i * cols + h] - mean)
    y[i] := v / (mean + 1.0)
  y
def main : f64 :=
  let ⟨na, za⟩ := zeros 40
  let mut a := za
  for i in 0..40 do
    a[i] := nat_to_f64 (i * 7 % 11) * 0.3
  let ⟨no, zo⟩ := zeros 10
  let y := f a 4 zo
  y[0] + y[3] * 3.0 + y[9] * 5.0
";
    let three = "\
def f (a : Vec f64 k) (c : Vec f64 l) (d : Nat) (q : Nat) (o : Vec f64 n) : Vec f64 n requires o.len * d <= a.len && q * d <= c.len :=
  let mut y := o
  for i in 0..o.len do
    let mut best := 100.0
    for g in 0..q do
      let mut s := 0.0
      for j in 0..d do
        s := s + (a[i * d + j] - c[g * d + j]) * (a[i * d + j] - c[g * d + j])
      if s < best then
        best := s
    y[i] := best
  y
def main : f64 :=
  let ⟨n, z⟩ := zeros 30
  let mut a := z
  for i in 0..30 do
    a[i] := nat_to_f64 (i % 13) * 0.7 - 3.0
  let ⟨no, zo⟩ := zeros 10
  let y := f a a 3 4 zo
  y[0] + 2.0 * y[5] - y[9]
";
    for (src, loops) in [(two, 2), (three, 2)] {
        let plain = module(src);
        for turns in [2, 3] {
            let (fast, done) = apply(&plain, &[step("f", 0, turns)]).expect("a version");
            fast.verify().expect("a program");
            assert_eq!(
                crate::vm::run(&fast).expect("a value"),
                crate::vm::run(&plain).expect("a value")
            );
            assert_eq!(loops_in_rounds(&fast), loops, "{turns} turns of\n{src}");
            assert!(accepted(&plain, &fast, &done), "{turns} turns of\n{src}");
        }
    }
}

/// A step after a step, and a loop inside another.
#[test]
#[ignore = "needs RUCHY_LEAN to name the binary of the pinned Lean"]
fn steps_follow_each_other() {
    let src = "\
def product (a : Vec f64 k) (b : Vec f64 l) (n : Nat) (o : Vec f64 m) : Vec f64 m requires n * n <= a.len && n * n <= b.len && n * n <= o.len && n < 1000 :=
  let mut c := o
  for i in 0..n do
    for j in 0..n do
      let mut s := 0.0
      for k in 0..n do
        s := s + a[i * n + k] * b[k * n + j]
      c[i * n + j] := s
  c

def main : f64 :=
  let ⟨n, z⟩ := zeros 49
  let mut a := z
  for i in 0..49 do
    a[i] := nat_to_f64 (i % 13) * 0.7 - 3.0
  let c := product a a 7 z
  c[0] + 2.0 * c[13] - c[48]
";
    let plain = module(src);
    let steps = [step("product", 1, 4), step("product", 2, 2)];
    let (fast, done) = apply(&plain, &steps[..1]).expect("a version");
    fast.verify().expect("a program");
    assert_eq!(
        crate::vm::run(&fast).expect("a value"),
        crate::vm::run(&plain).expect("a value")
    );
    assert!(accepted(&plain, &fast, &done));
    // The turns left over are a loop in a loop again.
    let all = crate::recipe::nests(&fast);
    let which = *all
        .iter()
        .filter(|(f, _)| f == "product")
        .map(|(_, k)| k)
        .max()
        .expect("a loop");
    let (more, done) =
        apply(&plain, &[steps[0].clone(), step("product", which, 2)]).expect("a version");
    more.verify().expect("a program");
    assert_eq!(
        crate::vm::run(&more).expect("a value"),
        crate::vm::run(&plain).expect("a value")
    );
    assert!(accepted(&plain, &more, &done));
}
