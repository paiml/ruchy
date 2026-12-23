//! The rewrites against the interpreter, and against Lean, which must
//! also refuse a version that a recipe did not make.

use super::{apply, parse, proof, text, Step, What};
use crate::ast::BinOp;
use crate::ir::{Const, Module, Op};
use crate::types::{Size, Ty};

#[path = "place_tests.rs"]
mod places;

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
    let func = func.to_string();
    let what = What::Jam(which, turns);
    Step { func, what }
}

fn fuse(func: &str, which: usize, other: usize) -> Step {
    let what = What::Fuse(which, other);
    Step {
        func: func.to_string(),
        what,
    }
}

fn inline(func: &str, called: &str) -> Step {
    let what = What::Inline(called.to_string());
    Step {
        func: func.to_string(),
        what,
    }
}

#[test]
fn a_recipe_is_read_line_by_line() {
    let note = "-- a note\njam rows 0 8 -- and why\n\n  jam cols 12 2\nfuse f 0 3\ninline f g\n";
    let wanted = vec![
        step("rows", 0, 8),
        step("cols", 12, 2),
        fuse("f", 0, 3),
        inline("f", "g"),
    ];
    assert_eq!(parse(note), Ok(wanted.clone()));
    let plain = "jam rows 0 8\njam cols 12 2\nfuse f 0 3\ninline f g\n";
    assert_eq!(text(&wanted), plain);
    for (text, line) in [
        ("jam rows 0 1", 1),
        ("\njam rows 0 65", 2),
        ("jam rows x 4", 1),
        ("unroll f 0 4", 1),
        ("jam f 0", 1),
        ("fuse f 0", 1),
        ("fuse f 0 -1", 1),
        ("inline f", 1),
        ("inline f g 2", 1),
    ] {
        let wanted = format!(
            "line {line}: a step is `jam <function> <loop> <turns>` with 2 to 64 turns, \
             `fuse <function> <loop> <loop>` or `inline <function> <called function>`"
        );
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
    assert_eq!(why(src, step("g", 0, 4)), "jam g 0 4: no function `g`");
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
    let all = crate::rewrite::nests(&fast);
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

/// A program of small functions: a mean, a length and an angle, for each row.
const HELPERS: &str = "\
def mean (x : Vec f64 n) : f64 requires 0 < x.len :=
  let mut s := 0.0
  for i in 0..x.len do
    s := s + x[i]
  s / nat_to_f64 x.len

def dot (a : Vec f64 n) (b : Vec f64 n) : f64 :=
  let mut s := 0.0
  for i in 0..a.len do
    s := s + a[i] * b[i]
  s

def cosine (a : Vec f64 k) (b : Vec f64 k) : f64 requires 0 < a.len :=
  let ab := dot a b
  let aa := dot a a
  let bb := dot b b
  let m := mean a
  ab / (aa * bb + 1.0) + m

def row (x : Vec f64 n) (at : Nat) (w : Vec f64 k) : f64 requires at * w.len + w.len <= x.len && w.len < 100 && at < 100 :=
  let mut s := 0.0
  for j in 0..w.len do
    s := s + x[at * w.len + j] * w[j]
  s

def rows (x : Vec f64 n) (w : Vec f64 k) (o : Vec f64 m) : Vec f64 m requires o.len * w.len <= x.len && w.len < 100 && o.len < 100 :=
  let mut y := o
  for i in 0..o.len do
    y[i] := row x i w
  y

def main : f64 :=
  let ⟨n, z⟩ := zeros LENGTH
  let mut a := z
  let mut b := z
  for i in 0..n do
    a[i] := nat_to_f64 (i % 13) * 0.7 - 3.0
    b[i] := nat_to_f64 (i % 5) * 0.3 - 0.5
  let ⟨no, zo⟩ := zeros 5
  let ⟨nw, w⟩ := fill 3 0.7
  let y := rows a w zo
  cosine a b + sum y
";

/// The four sums of `cosine` as one loop, and `rows` with a loop of its own
/// in place of a call, several turns at once.
fn helpers() -> Vec<Step> {
    let mut steps = vec![inline("cosine", "dot"); 3];
    steps.extend([inline("cosine", "mean"), fuse("cosine", 0, 1)]);
    steps.extend([fuse("cosine", 0, 2), fuse("cosine", 0, 1)]);
    steps.extend([inline("rows", "row"), step("rows", 0, 2)]);
    steps
}

fn func<'a>(m: &'a Module, name: &str) -> &'a crate::ir::Func {
    m.fns.iter().find(|f| f.name == name).expect(name)
}

/// The number of loops anywhere in `ops`.
fn all_loops(ops: &[Op]) -> usize {
    let inside = |op: &Op| {
        crate::rust::inner(op)
            .into_iter()
            .map(all_loops)
            .sum::<usize>()
    };
    let this = |op: &Op| usize::from(matches!(op, Op::For(..))) + inside(op);
    ops.iter().map(this).sum()
}

#[test]
fn functions_become_part_of_what_calls_them() {
    let plain = module(&HELPERS.replace("LENGTH", "30"));
    let (fast, _) = apply(&plain, &helpers()).expect("a version");
    fast.verify().expect("a program");
    // One loop, or two if `a` and `b` have not the same length: the types
    // say that they have, and the operations do not.
    assert_eq!(all_loops(&func(&fast, "cosine").body), 1 + 2 + 2);
    let calls = |f: &str| {
        let mut n = 0;
        fn all(ops: &[Op], n: &mut usize) {
            for op in ops {
                *n += usize::from(matches!(op, Op::Call(..)));
                crate::rust::inner(op).into_iter().for_each(|b| all(b, n));
            }
        }
        all(&func(&fast, f).body, &mut n);
        n
    };
    // What is left of a call is there to say that `requires` does not hold:
    // once for `mean`, and in `rows` for each turn and for those left over.
    assert_eq!((calls("cosine"), calls("rows")), (1, 3));
    assert_eq!(crate::vm::run(&fast), crate::vm::run(&plain));
    // The registers have the types they have where the function is called.
    let sizes = |f: &crate::ir::Func| {
        let ks = f.regs.iter().filter_map(|t| match t {
            Ty::Vec(_, Size::Param(name)) => Some(name.clone()),
            _ => None,
        });
        ks.collect::<std::collections::BTreeSet<_>>()
    };
    assert_eq!(sizes(func(&fast, "cosine")), sizes(func(&plain, "cosine")));
    // With nothing in `a` the call of `mean` says what does not hold.
    let empty = module(&HELPERS.replace("LENGTH", "0").replace("zeros 5", "zeros 0"));
    let (fast, _) = apply(&empty, &helpers()[..7]).expect("a version");
    let e = crate::vm::run(&empty).expect_err("a fault");
    assert_eq!(crate::vm::run(&fast).expect_err("a fault"), e);
}

#[test]
fn a_call_or_a_loop_that_has_to_stay_says_why() {
    let src = "\
def one (n : Nat) : Nat ensures result == n + 1 := n + 1
def opened (n : Nat) : Nat :=
  let ⟨k, v⟩ := fill n 2
  let mut w := v
  w.len + k
def f (n : Nat) (m : Nat) : Nat :=
  let a := one n
  let b := opened n
  let mut s := 0
  for i in 0..n do
    s := s + i + opened i
  let mut t := s
  for i in 0..n do
    t := t + i
  let mut u := 0
  for i in 0..m do
    u := u + i
  let mut w : Int := 0
  let to : Int := 4
  for i in 0..to do
    w := w + i
  for i in 0..n do
    for j in 0..n do
      u := u + 1
  s + t * 10 + a + b + u * 1000 + (if w == 6 then 1 else 0)
def main : Nat := f 3 4 + f 4 4
";
    let plain = module(src);
    let why = |s: Step| apply(&plain, &[s]).expect_err("no version");
    let same = "the second loop does not follow the first in the same list";
    for (step, wanted) in [
        (
            inline("f", "one"),
            "it has `ensures`, which a call checks too",
        ),
        (inline("f", "main"), "the function does not call it"),
        (fuse("f", 0, 1), "one of the two uses what the other wrote"),
        (fuse("f", 1, 3), "one counts `Nat`s and the other `Int`s"),
        (fuse("f", 1, 0), same),
        (fuse("f", 1, 5), same),
        (fuse("f", 1, 6), "the function has 6 loops"),
    ] {
        assert_eq!(why(step.clone()), format!("{step}: {wanted}"));
    }
    assert_eq!(why(inline("f", "g")), "inline f g: no function `g`");
    // Two loops over 3 and 4 numbers, and over 4 and 4.
    let (fast, _) = apply(&plain, &[fuse("f", 1, 2)]).expect("a version");
    fast.verify().expect("a program");
    assert_eq!(crate::vm::run(&fast), crate::vm::run(&plain));
    // The first call stands in no loop, and the second one does.
    let step = inline("f", "opened");
    let (fast, _) = apply(&plain, std::slice::from_ref(&step)).expect("a version");
    fast.verify().expect("a program");
    assert_eq!(crate::vm::run(&fast), crate::vm::run(&plain));
    let e = apply(&plain, &[step.clone(), step]).expect_err("no version");
    let wanted = "it opens a vector, and the call is in a loop or a branch";
    assert_eq!(e, format!("inline f opened: {wanted}"));
}

/// What a search is offered: `cosine` has no loop before it has those of
/// what it calls, and a function that calls itself stays a call.
#[test]
fn a_search_is_offered_what_can_be_done() {
    let plain = module(&HELPERS.replace("LENGTH", "30"));
    let offered = crate::rewrite::calls(&plain);
    let wanted = [("cosine", "mean"), ("cosine", "dot"), ("rows", "row")];
    assert_eq!(offered, wanted.map(|(f, g)| inline(f, g)));
    assert_eq!(crate::rewrite::pairs(&plain), []);
    let (whole, _) = apply(&plain, &helpers()[..4]).expect("a version");
    // Those over `a` first, and of the others the ones that have to ask.
    let pairs = [(0, 1), (0, 3), (1, 3), (0, 2), (1, 2), (2, 3)];
    let wanted = pairs.map(|(a, b)| fuse("cosine", a, b));
    assert_eq!(crate::rewrite::pairs(&whole), wanted);
    let (one, _) = apply(&plain, &helpers()[..7]).expect("a version");
    assert_eq!(crate::rewrite::pairs(&one), []);
    let again = "\
def f (n : Nat) : Nat :=
  let mut s := 0
  for i in 0..n do
    s := s + (if i > 2 then f (i - 1) else i)
  s
def g (n : Nat) : Nat := f n + 1
def main : Nat := g 7
";
    assert_eq!(crate::rewrite::calls(&module(again)), []);
}

#[test]
#[ignore = "needs RUCHY_LEAN to name the binary of the pinned Lean"]
fn lean_accepts_functions_in_place_of_their_calls() {
    let plain = module(&HELPERS.replace("LENGTH", "30"));
    let steps = helpers();
    let (fast, done) = apply(&plain, &steps).expect("a version");
    let mut versions = vec![(fast.clone(), true)];
    // A check left out, one that lets all go on, and another argument.
    let mut wrong = |change: &mut dyn FnMut(&mut Op) -> bool| {
        let mut version = fast.clone();
        edit(&mut version, change);
        versions.push((version, false));
    };
    wrong(&mut |op| match op {
        Op::If(_, _, fails) if matches!(fails[..], [Op::Call(..), Op::Loop(_)]) => {
            *op = Op::Block(Vec::new());
            true
        }
        _ => false,
    });
    wrong(&mut |op| match op {
        Op::If(_, _, fails) if matches!(fails[..], [Op::Call(..), Op::Loop(_)]) => {
            fails.pop();
            true
        }
        _ => false,
    });
    wrong(&mut |op| match op {
        Op::Index(_, a, _) => {
            *a += 1;
            true
        }
        _ => false,
    });
    std::thread::scope(|s| {
        for (n, (version, right)) in versions.iter().enumerate() {
            let (plain, done) = (&plain, &done);
            s.spawn(move || assert_eq!(accepted(plain, version, done), *right, "version {n}"));
        }
    });
}
