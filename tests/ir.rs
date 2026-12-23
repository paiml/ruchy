//! The IR: what the lowering gives for each construct, that its text does
//! not depend on local names or layout, and what the shape check refuses.

use ruchy::check::check;
use ruchy::ir::{Cond, Const, Func, Module, Op};
use ruchy::lower::lower;
use ruchy::parse::parse;
use ruchy::types::Ty;
use std::collections::BTreeMap;

const TYPES: &str = "type Shape := | Dot | Circle f64 | Rect f64 f64\n\
type Pt := {x : Int, y : Int}\n";

fn module(body: &str) -> Module {
    let src = format!("{TYPES}{body}\n");
    let prog = parse(&src).unwrap_or_else(|e| panic!("parse: {e}\n{src}"));
    let checked = check(&prog).unwrap_or_else(|e| panic!("check: {e}\n{src}"));
    let m = lower(&checked);
    if let Err(msg) = m.verify() {
        panic!("verify: {msg}\n{}", m.dump());
    }
    m
}

/// The text of the functions of a program, without the types.
fn fns(body: &str) -> String {
    module(body).fns.iter().map(Func::dump).collect()
}

#[track_caller]
fn same(body: &str, want: &str) {
    let got = fns(body);
    assert!(got == want, "got:\n{got}\nwant:\n{want}");
}

#[test]
fn types_come_first_by_name() {
    let text = module("def one : Int := 1").dump();
    let want = "\
type Diagonal = | Ones | Stored
type FftError = | NoSamples | NotPowerOfTwo (Nat) | LengthMismatch
type IoError = | NotFound | Denied | NotText | IoFailed
type KnnError = | NoRows | NoDim | BadK | PointCount | NotFinite (Nat) | DistanceOverflow (Nat) | TooManyEdges
type McpError = | Unreachable | Unauthorized | ToolFailed (Int) (Str) | BadReply (Str) | BadArgument (Str)
type Option a = | None | Some (a)
type Pt = {x: Int, y: Int}
type Result a e = | Ok (a) | Err (e)
type Shape = | Dot | Circle (f64) | Rect (f64) (f64)
type SolveError = | NotSquare | NotPositiveDefinite (Nat) | WrongLength | Singular (Nat) | NotTall
type SparseError = | BadOffsets | BadColumns | ValueCount | ProductShape | PastU32 | BadMask | ColumnMissing (Nat)
type TensorError = | DataLength | ShapeMismatch | BadSubscript | SizeMismatch
type Triangle = | Lower | Upper
fn one() -> Int
 body
  r0: Int = const 1
  ret r0
";
    assert_eq!(text, want);
}

#[test]
fn constants() {
    same(
        "def lowest : Int := -9223372036854775808\n\
         def big : Nat := 18446744073709551615\n\
         def minus (x : Int) : Int := -x\n\
         def text : (Str, f64, Bool) := (\"a\\\"b\", 1.5, !true)",
        "\
fn lowest() -> Int
 body
  r0: Int = const -9223372036854775808
  ret r0
fn big() -> Nat
 body
  r0: Nat = const 18446744073709551615
  ret r0
fn minus(r0: Int) -> Int
 body
  r1: Int = neg r0
  ret r1
fn text() -> (Str, f64, Bool)
 body
  r0: Str = const \"a\\\"b\"
  r1: f64 = const 1.5
  r2: Bool = const true
  r3: Bool = not r2
  r4: (Str, f64, Bool) = tuple r0 r1 r3
  ret r4
",
    );
}

#[test]
fn and_or_evaluate_the_right_side_only_when_needed() {
    same(
        "def both (a b : Bool) : Bool := a && b\n\
         def either (a b : Bool) : Bool := a || b",
        "\
fn both(r0: Bool, r1: Bool) -> Bool
 body
  r2: Bool = move r0
  if r2
    r2 = move r1
  ret r2
fn either(r0: Bool, r1: Bool) -> Bool
 body
  r2: Bool = move r0
  if r2
  else
    r2 = move r1
  ret r2
",
    );
}

#[test]
fn if_with_and_without_else() {
    same(
        "def pick (c : Bool) : Int := if c then 1 else 2\n\
         def bump (c : Bool) : Int :=\n  let mut x := 0\n  if c then\n    x := 1\n  x",
        "\
fn pick(r0: Bool) -> Int
 body
  if r0
    r1: Int = const 1
    r2: Int = move r1
  else
    r3: Int = const 2
    r2 = move r3
  ret r2
fn bump(r0: Bool) -> Int
 body
  r1: Int = const 0
  r2: Int = move r1
  if r0
    r3: Int = const 1
    r2 = move r3
    r4: () = tuple
  r5: () = tuple
  r6: Int = move r2
  ret r6
",
    );
}

#[test]
fn calls_and_function_values() {
    same(
        "def inc (x : Int) : Int := x + 1\n\
         def zero : Int := 0\n\
         def apply (f : Int -> Int) (x : Int) : Int := f x\n\
         def use_it : Int := apply inc zero\n\
         def total_of (xs : Vec f64 ?) : f64 := sum xs\n\
         def summer : Vec f64 ? -> f64 := sum",
        "\
fn inc(r0: Int) -> Int
 body
  r1: Int = const 1
  r2: Int = add r0 r1
  ret r2
fn zero() -> Int
 body
  r0: Int = const 0
  ret r0
fn apply(r0: Int -> Int, r1: Int) -> Int
 body
  r2: Int = callreg r0 r1
  ret r2
fn use_it() -> Int
 body
  r0: Int -> Int = fnref inc
  r1: Int = call zero
  r2: Int = call apply r0 r1
  ret r2
fn total_of(r0: Vec f64 ?) -> f64
 body
  r1: f64 = prim sum r0
  ret r1
fn summer() -> Vec f64 ? -> f64
 body
  r0: Vec f64 ? -> f64 = primref sum
  ret r0
",
    );
}

#[test]
fn a_fun_is_lifted_and_closes_over_values() {
    same(
        "def scale (k : f64) (xs : Vec f64 n) : Vec f64 n :=\n  \
           let mut j := k\n  \
           let f := fun x => fun y => j * x * y\n  \
           j := 0.0\n  \
           map (f 2.0) xs",
        "\
fn scale$1(r0: f64, r1: f64, r2: f64) -> f64
 body
  r3: f64 = mul r0 r1
  r4: f64 = mul r3 r2
  ret r4
fn scale$0(r0: f64, r1: f64) -> f64 -> f64
 body
  r2: f64 -> f64 = closure scale$1 r0 r1
  ret r2
fn scale(r0: f64, r1: Vec f64 n) -> Vec f64 n
 body
  r2: f64 = move r0
  r3: f64 -> (f64 -> f64) = closure scale$0 r2
  r4: f64 = const 0.0
  r2 = move r4
  r5: f64 = const 2.0
  r6: f64 -> f64 = callreg r3 r5
  r7: Vec f64 n = prim map r6 r1
  ret r7
",
    );
}

#[test]
fn a_fun_without_captures_and_a_second_fun() {
    let m = module(
        "def four : Int :=\n  \
           let add := fun a b => a + b\n  \
           let k := fun _ _ => 7\n  \
           add 1 2 + k 1 \"s\"\n\
         def five : Int -> Int := fun x => x",
    );
    let names: Vec<&str> = m.fns.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["four$0", "four$1", "four", "five$0", "five"]);
    assert_eq!(m.fns[0].params.len(), 2);
    assert!(m.fns[2]
        .body
        .iter()
        .any(|op| matches!(op, Op::Closure(_, name, caps) if name == "four$1" && caps.is_empty())));
}

#[test]
fn a_mutable_local_is_copied_when_bound_and_read_in_place_by_an_operation() {
    same(
        "def keep (x : Int) : Int :=\n  \
           let mut a := x\n  \
           let b := a\n  \
           a := a + 1\n  \
           b",
        "\
fn keep(r0: Int) -> Int
 body
  r1: Int = move r0
  r2: Int = move r1
  r3: Int = const 1
  r4: Int = add r1 r3
  r1 = move r4
  ret r2
",
    );
}

#[test]
fn loops() {
    same(
        "def mean (xs : Vec f64 ?) : f64 :=\n  \
           let ⟨n, v⟩ := xs\n  \
           let mut acc := 0.0\n  \
           for i in 0..n do\n    \
             acc := acc + v[i]\n  \
           acc\n\
         def count (m : Nat) : Nat :=\n  \
           let mut i := 0\n  \
           while i < m do\n    \
             i := i + 1\n  \
           i",
        "\
fn mean(r0: Vec f64 ?) -> f64
 body
  r1: f64 = const 0.0
  r2: f64 = move r1
  r3: Nat = const 0
  r4: Nat = len r0
  for r5: Nat in r3 r4
    r6: f64 = index r0 r5
    r7: f64 = add r2 r6
    r2 = move r7
    r8: () = tuple
  r9: f64 = move r2
  ret r9
fn count(r0: Nat) -> Nat
 body
  r1: Nat = const 0
  r2: Nat = move r1
  loop
    r3: Bool = lt r2 r0
    if r3
    else
      break 0
    r4: Nat = const 1
    r5: Nat = add r2 r4
    r2 = move r5
    r6: () = tuple
  r7: Nat = move r2
  ret r7
",
    );
}

#[test]
fn assignment_rebuilds_the_path_to_the_local() {
    same(
        "def grid (g : Vec (Vec Pt 2) 2) : Vec (Vec Pt 2) 2 :=\n  \
           let mut h := g\n  \
           h[0][1].x := 5\n  \
           h\n\
         def move_y (p : Pt) : Pt :=\n  \
           let mut q := p\n  \
           q.y := 3\n  \
           q",
        "\
fn grid(r0: Vec (Vec Pt 2) 2) -> Vec (Vec Pt 2) 2
 body
  r1: Vec (Vec Pt 2) 2 = move r0
  r2: Nat = const 0
  r3: Nat = const 1
  r4: Int = const 5
  r5: Vec Pt 2 = index r1 r2
  r6: Pt = index r5 r3
  r7: Pt = setfield 0 r6 r4
  r8: Vec Pt 2 = setindex r5 r3 r7
  r1 = setindex r1 r2 r8
  r9: Vec (Vec Pt 2) 2 = move r1
  ret r9
fn move_y(r0: Pt) -> Pt
 body
  r1: Pt = move r0
  r2: Int = const 3
  r1 = setfield 1 r1 r2
  r3: Pt = move r1
  ret r3
",
    );
}

#[test]
fn records_tuples_and_lists() {
    same(
        "def pt : Pt := {y := 1, x := 2}\n\
         def parts (p : Pt) (t : (Int, Str)) : (Int, Str) := (p.y, t.1)\n\
         def three : Vec Int 3 := [1, 2, 3]\n\
         def size (s : Str) (v : Vec Int 3) : Nat := s.len + v.len",
        "\
fn pt() -> Pt
 body
  r0: Int = const 1
  r1: Int = const 2
  r2: Pt = record r1 r0
  ret r2
fn parts(r0: Pt, r1: (Int, Str)) -> (Int, Str)
 body
  r2: Int = get 1 r0
  r3: Str = get 1 r1
  r4: (Int, Str) = tuple r2 r3
  ret r4
fn three() -> Vec Int 3
 body
  r0: Int = const 1
  r1: Int = const 2
  r2: Int = const 3
  r3: Vec Int 3 = list r0 r1 r2
  ret r3
fn size(r0: Str, r1: Vec Int 3) -> Nat
 body
  r2: Nat = len r0
  r3: Nat = len r1
  r4: Nat = add r2 r3
  ret r4
",
    );
}

#[test]
fn match_tries_its_arms_in_order_and_the_last_has_no_test() {
    same(
        "def area (s : Shape) : f64 :=\n  \
           match s\n  \
           | Dot => 0.0\n  \
           | Circle r => r * r\n  \
           | Rect w h => w * h\n\
         total def fact (n : Nat) : Nat :=\n  \
           match n\n  \
           | 0 => 1\n  \
           | k + 1 => n * fact k",
        "\
fn area(r0: Shape) -> f64
 body
  block
    block
      r1: Bool = isvariant 0 r0
      if r1
      else
        break 0
      r2: f64 = const 0.0
      r3: f64 = move r2
      break 1
    block
      r4: Bool = isvariant 1 r0
      if r4
      else
        break 0
      r5: f64 = payload 1 0 r0
      r6: f64 = mul r5 r5
      r3 = move r6
      break 1
    r7: f64 = payload 2 0 r0
    r8: f64 = payload 2 1 r0
    r9: f64 = mul r7 r8
    r3 = move r9
  ret r3
total fn fact(r0: Nat) -> Nat
 body
  block
    block
      r1: Nat = const 0
      r2: Bool = eq r0 r1
      if r2
      else
        break 0
      r3: Nat = const 1
      r4: Nat = move r3
      break 1
    r5: Nat = const 1
    r6: Nat = sub r0 r5
    r7: Nat = call fact r6
    r8: Nat = mul r0 r7
    r4 = move r8
  ret r4
",
    );
}

#[test]
fn nested_patterns() {
    same(
        "def pick (o : Option (Int, Str)) (b : Bool) : Int :=\n  \
           match (o, b)\n  \
           | (Some (n, \"x\"), true) => n\n  \
           | (_, false) => 1\n  \
           | _ => 0\n\
         def first (t : (Int, (Str, Bool))) : Str :=\n  \
           let (_, (s, _)) := t\n  \
           s",
        "\
fn pick(r0: Option (Int, Str), r1: Bool) -> Int
 body
  r2: (Option (Int, Str), Bool) = tuple r0 r1
  block
    block
      r3: Option (Int, Str) = get 0 r2
      r4: Bool = isvariant 1 r3
      if r4
      else
        break 0
      r5: (Int, Str) = payload 1 0 r3
      r6: Int = get 0 r5
      r7: Str = get 1 r5
      r8: Str = const \"x\"
      r9: Bool = eq r7 r8
      if r9
      else
        break 0
      r10: Bool = get 1 r2
      if r10
      else
        break 0
      r11: Int = move r6
      break 1
    block
      r12: Bool = get 1 r2
      if r12
        break 0
      r13: Int = const 1
      r11 = move r13
      break 1
    r14: Int = const 0
    r11 = move r14
  ret r11
fn first(r0: (Int, (Str, Bool))) -> Str
 body
  r1: (Str, Bool) = get 1 r0
  r2: Str = get 0 r1
  ret r2
",
    );
}

#[test]
fn try_returns_the_failure() {
    same(
        "def half (x : Int) : Option Int := Some x\n\
         def read (s : Str) : Result Int Str := Err s\n\
         def quarter (x : Int) : Option Str :=\n  \
           let h := (half x)?\n  \
           None\n\
         def twice (s : Str) : Result (Int, Int) Str :=\n  \
           let a := (read s)?\n  \
           Ok (a, a)",
        "\
fn half(r0: Int) -> Option Int
 body
  r1: Option Int = variant 1 r0
  ret r1
fn read(r0: Str) -> Result Int Str
 body
  r1: Result Int Str = variant 1 r0
  ret r1
fn quarter(r0: Int) -> Option Str
 body
  r1: Option Int = call half r0
  r2: Bool = isvariant 1 r1
  if r2
  else
    r3: Option Str = variant 0
    ret r3
  r4: Int = payload 1 0 r1
  r5: Option Str = variant 0
  ret r5
fn twice(r0: Str) -> Result (Int, Int) Str
 body
  r1: Result Int Str = call read r0
  r2: Bool = isvariant 0 r1
  if r2
  else
    r3: Str = payload 1 0 r1
    r4: Result (Int, Int) Str = variant 1 r3
    ret r4
  r5: Int = payload 0 0 r1
  r6: (Int, Int) = tuple r5 r5
  r7: Result (Int, Int) Str = variant 0 r6
  ret r7
",
    );
}

#[test]
fn contracts() {
    same(
        "tool def safe_div (a b : Int) : Int requires b != 0 ensures result * b <= a := a / b",
        "\
tool fn safe_div(r0: Int, r1: Int) -> Int
 requires
  r2: Int = const 0
  r3: Bool = ne r1 r2
  holds r3
 body
  r4: Int = div r0 r1
  ret r4
 ensures r5: Int
  r6: Int = mul r5 r1
  r7: Bool = le r6 r0
  holds r7
",
    );
}

/// Local names and layout do not reach the text.
#[test]
fn the_text_does_not_depend_on_local_names_or_layout() {
    let a = fns("def f (p : Pt) (k : Int) : Int :=\n  \
           let mut total_so_far := 0\n  \
           for i in 0..k do\n    \
             total_so_far := total_so_far + p.x\n  \
           let q : Pt := {x := total_so_far, y := 1}\n  \
           q.x");
    let b = fns("def f (a : Pt) (b : Int) : Int :=\n\n  \
           let mut t := 0\n  \
           for j in 0..b do\n      \
               t := (t + a.x)\n  \
           let r : Pt := {x := t, y := 1}\n  \
           r.x");
    assert_eq!(a, b);
}

fn func(regs: Vec<Ty>, params: Vec<u32>, body: Vec<Op>) -> Func {
    Func {
        name: "f".to_string(),
        total: false,
        tool: false,
        export: false,
        effects: ruchy::effect::Effects::PURE,
        params,
        regs,
        ret: Ty::Int,
        body,
        requires: Vec::new(),
        result: None,
        ensures: Vec::new(),
    }
}

fn refused(fns: Vec<Func>) -> String {
    let m = Module {
        types: BTreeMap::new(),
        fns,
    };
    m.verify().expect_err("accepted")
}

fn refused_body(regs: Vec<Ty>, body: Vec<Op>) -> String {
    refused(vec![func(regs, vec![0], body)])
}

#[test]
fn verify_accepts_a_loop_left_by_break_and_a_for_that_may_not_run() {
    let int = || Ty::Int;
    let body = vec![
        Op::Loop(vec![Op::Const(1, Const::Int(1)), Op::Break(0)]),
        Op::For(2, 0, 1, vec![Op::Block(vec![Op::Break(1)])]),
        Op::Ret(1),
    ];
    let m = Module {
        types: BTreeMap::new(),
        fns: vec![func(vec![int(), int(), int()], vec![0], body)],
    };
    assert_eq!(m.verify(), Ok(()));
}

#[test]
fn verify_refuses_a_read_before_a_write() {
    let int = || Ty::Int;
    let cases: Vec<Vec<Op>> = vec![
        vec![Op::Ret(1)],
        // Written in one branch only.
        vec![
            Op::Const(2, Const::Bool(true)),
            Op::If(2, vec![Op::Const(1, Const::Int(1))], Vec::new()),
            Op::Ret(1),
        ],
        // Written after one of the breaks only.
        vec![
            Op::Const(2, Const::Bool(true)),
            Op::Block(vec![
                Op::If(2, vec![Op::Break(0)], Vec::new()),
                Op::Const(1, Const::Int(1)),
            ]),
            Op::Ret(1),
        ],
        // Written in a `for` that may not run, its counter included.
        vec![Op::For(1, 0, 0, Vec::new()), Op::Ret(1)],
        vec![
            Op::For(3, 0, 0, vec![Op::Const(1, Const::Int(1))]),
            Op::Ret(1),
        ],
        // Each operand of each kind of operation is a read.
        vec![Op::Move(3, 1), Op::Ret(0)],
        vec![Op::Index(3, 0, 1), Op::Ret(0)],
        vec![Op::SetIndex(3, 0, 0, 1), Op::Ret(0)],
        vec![Op::SetField(3, 0, 0, 1), Op::Ret(0)],
        vec![Op::CallReg(3, 1, Vec::new()), Op::Ret(0)],
        vec![Op::CallReg(3, 0, vec![1]), Op::Ret(0)],
        vec![Op::Tuple(3, vec![0, 1]), Op::Ret(0)],
        vec![Op::If(1, Vec::new(), Vec::new()), Op::Ret(0)],
        vec![Op::For(3, 0, 1, Vec::new()), Op::Ret(0)],
    ];
    for body in cases {
        let regs = vec![int(), int(), Ty::Bool, int()];
        let msg = refused_body(regs, body.clone());
        assert_eq!(
            msg, "f: register 1 is read before it is written",
            "{body:?}"
        );
    }
}

#[test]
fn verify_refuses_bad_control_flow() {
    let int = || Ty::Int;
    let cases: Vec<(Vec<Op>, &str)> = vec![
        (Vec::new(), "the body can end without a `ret`"),
        (
            vec![Op::Block(vec![Op::Break(0)])],
            "the body can end without a `ret`",
        ),
        (
            vec![
                Op::Const(1, Const::Bool(true)),
                Op::If(1, vec![Op::Ret(0)], Vec::new()),
            ],
            "the body can end without a `ret`",
        ),
        (
            vec![Op::Ret(0), Op::Ret(0)],
            "an operation follows a `ret` or a `break`",
        ),
        (
            vec![Op::Loop(vec![Op::Break(0), Op::Ret(0)])],
            "an operation follows a `ret` or a `break`",
        ),
        // A loop with no `break` never ends.
        (
            vec![Op::Loop(Vec::new()), Op::Ret(0)],
            "an operation follows a `ret` or a `break`",
        ),
        (vec![Op::Break(0)], "`break 0` has nothing to leave"),
        (
            vec![Op::Block(vec![Op::Break(u32::MAX)]), Op::Ret(0)],
            "`break 4294967295` has nothing to leave",
        ),
        (
            vec![Op::Block(vec![Op::Break(1)]), Op::Ret(0)],
            "`break 1` has nothing to leave",
        ),
        (
            vec![Op::If(0, Vec::new(), Vec::new()), Op::Ret(0)],
            "register 0, an `if` condition, is not a Bool",
        ),
        (vec![Op::Ret(7)], "register 7 is not one of the function's"),
        (
            vec![Op::Const(7, Const::Int(0)), Op::Ret(0)],
            "register 7 is not one of the function's",
        ),
        (
            vec![Op::For(7, 0, 0, Vec::new()), Op::Ret(0)],
            "register 7 is not one of the function's",
        ),
    ];
    for (body, want) in cases {
        let msg = refused_body(vec![int(), Ty::Bool], body.clone());
        assert_eq!(msg, format!("f: {want}"), "{body:?}");
    }
}

#[test]
fn verify_refuses_bad_calls() {
    let int = || Ty::Int;
    let cases: Vec<(Op, &str)> = vec![
        (
            Op::Call(1, "g".to_string(), Vec::new()),
            "`g` is not a function of the module",
        ),
        (
            Op::FnRef(1, "g".to_string()),
            "`g` is not a function of the module",
        ),
        (
            Op::Call(1, "f".to_string(), Vec::new()),
            "`f` has 1 parameters and is given 0",
        ),
        (
            Op::Call(1, "f".to_string(), vec![0, 0]),
            "`f` has 1 parameters and is given 2",
        ),
        (
            Op::Closure(1, "f".to_string(), vec![0, 0]),
            "`f` has 1 parameters and is given 2",
        ),
    ];
    for (op, want) in cases {
        let msg = refused_body(vec![int(), int()], vec![op.clone(), Op::Ret(0)]);
        assert_eq!(msg, format!("f: {want}"), "{op:?}");
    }
    // A closure may leave parameters for its caller, and a call that
    // gives every one is accepted.
    let ok = vec![
        Op::Closure(1, "f".to_string(), Vec::new()),
        Op::Call(1, "f".to_string(), vec![0]),
        Op::FnRef(1, "f".to_string()),
        Op::Ret(0),
    ];
    let m = Module {
        types: BTreeMap::new(),
        fns: vec![func(vec![int(), int()], vec![0], ok)],
    };
    assert_eq!(m.verify(), Ok(()));
}

#[test]
fn verify_refuses_bad_functions_and_contracts() {
    let int = || Ty::Int;
    let good = || func(vec![int(), Ty::Bool], vec![0], vec![Op::Ret(0)]);
    assert_eq!(refused(vec![good(), good()]), "two functions have one name");

    let mut f = good();
    f.params = vec![9];
    assert_eq!(
        refused(vec![f]),
        "f: register 9 is not one of the function's"
    );

    let mut f = good();
    f.result = Some(9);
    assert_eq!(
        refused(vec![f]),
        "f: register 9 is not one of the function's"
    );

    let cond = |ops: Vec<Op>, holds| Cond { ops, holds };
    let bad: Vec<(Cond, &str)> = vec![
        (cond(vec![Op::Ret(0)], 1), "a contract returns"),
        (
            cond(vec![Op::Block(vec![Op::Ret(0)])], 1),
            "a contract returns",
        ),
        // Not written.
        (cond(Vec::new(), 1), "a contract does not leave a Bool"),
        // Not a Bool.
        (cond(Vec::new(), 0), "a contract does not leave a Bool"),
        (cond(Vec::new(), 9), "a contract does not leave a Bool"),
    ];
    for (c, want) in bad {
        let mut f = good();
        f.requires = vec![c.clone()];
        assert_eq!(refused(vec![f]), format!("f: {want}"), "{c:?}");
        let mut f = good();
        f.ensures = vec![c.clone()];
        assert_eq!(refused(vec![f]), format!("f: {want}"), "{c:?}");
    }

    // `ensures` may read the result register; `requires` may not.
    let reads_result = || cond(vec![Op::Bin(1, ruchy::ast::BinOp::Eq, 2, 0)], 1);
    let with = |requires: bool| {
        let mut f = func(vec![int(), Ty::Bool, int()], vec![0], vec![Op::Ret(0)]);
        f.result = Some(2);
        if requires {
            f.requires = vec![reads_result()];
        } else {
            f.ensures = vec![reads_result()];
        }
        Module {
            types: BTreeMap::new(),
            fns: vec![f],
        }
    };
    assert_eq!(with(false).verify(), Ok(()));
    assert_eq!(
        with(true).verify(),
        Err("f: register 2 is read before it is written".to_string())
    );
}

/// After a `for` its counter holds nothing: a loop that ran no turn never
/// gave it a value.
#[test]
fn a_counter_is_not_read_after_its_loop() {
    let after = |reg: u32| {
        let body = vec![
            Op::Const(0, Const::Nat(0)),
            Op::Const(1, Const::Nat(3)),
            Op::For(2, 0, 1, vec![Op::Move(3, 2)]),
            Op::Ret(reg),
        ];
        let f = func(vec![Ty::Nat; 4], vec![], body);
        let (types, fns) = (BTreeMap::new(), vec![Func { ret: Ty::Nat, ..f }]);
        Module { types, fns }.verify()
    };
    let unread = |reg: u32| Err(format!("f: register {reg} is read before it is written"));
    assert_eq!(after(1), Ok(()));
    assert_eq!(after(2), unread(2));
    assert_eq!(after(3), unread(3));
}

#[test]
fn the_deepest_nesting_the_parser_gives_is_lowered() {
    let max = ruchy::parse::MAX_DEPTH as usize;
    let nest = |open: &str, close: &str, n: usize| {
        format!(
            "def f (x : Int) : Int := {}x{}\n",
            open.repeat(n),
            close.repeat(n)
        )
    };
    let shapes = [
        ("(if x == 0 then ", " else x)"),
        ("(match x | 0 => 1 | _ => ", ")"),
        ("(fun y => x + ", ") 1"),
    ];
    for (open, close) in shapes {
        let n = (1..=max)
            .rev()
            .find(|&n| parse(&nest(open, close, n)).is_ok());
        let n = n.expect("no depth parses");
        assert!(n > max / 8, "only {n} levels parse");
        let text = module(&nest(open, close, n)).dump();
        assert!(text.lines().count() > n, "{open}");
    }
}

/// An operand that is a mutable local is copied when a later operand of
/// the same operation assigns: the operation must see the value from
/// before the assignment. Only the value of an assignment can hold one,
/// since there is no layout inside brackets.
#[test]
fn an_index_is_copied_when_the_value_assigned_changes_it() {
    same(
        "def f (v : Vec Int 3) : Vec Int 3 :=\n  \
           let mut xs := v\n  \
           let mut i := 0\n  \
           xs[i] :=\n    \
             i := 1\n    \
             7\n  \
           xs",
        "\
fn f(r0: Vec Int 3) -> Vec Int 3
 body
  r1: Vec Int 3 = move r0
  r2: Nat = const 0
  r3: Nat = move r2
  r4: Nat = move r3
  r5: Nat = const 1
  r3 = move r5
  r6: Int = const 7
  r1 = setindex r1 r4 r6
  r7: Vec Int 3 = move r1
  ret r7
",
    );
}

#[test]
fn an_f32_constant_is_marked_in_the_dump() {
    let text = fns("def f (x : f32) : f32 := x + 0.1");
    assert!(text.contains("const 0.1f32"), "{text}");
    let text = fns("def f (x : f64) : f64 := x + 0.1");
    assert!(text.contains("const 0.1\n"), "{text}");
}

#[test]
fn the_dump_names_the_effects_of_a_function_that_is_not_pure() {
    let text = fns("def say (s : Str) : Result Nat IoError := print s\n\
                    def add (a : Nat) (b : Nat) : Nat := a + b\n\
                    def main : Result Nat IoError :=\n  \
                      let f := fun s => say s\n  \
                      f \"a\"");
    let heads: Vec<&str> = text.lines().filter(|l| l.contains("fn ")).collect();
    assert_eq!(
        heads,
        [
            "fn say(r0: Str) -> Result Nat IoError [io]",
            "fn add(r0: Nat, r1: Nat) -> Nat",
            "fn main$0(r0: Str) -> Result Nat IoError [io]",
            "fn main() -> Result Nat IoError [io]",
        ],
        "{text}"
    );
}

#[test]
fn verify_refuses_an_effect_the_function_has_not() {
    use ruchy::effect::Effects;
    let regs = || vec![Ty::Str, Ty::Int, Ty::Bool];
    let io_fn = || {
        let mut g = func(regs(), vec![0], vec![Op::Ret(0)]);
        g.name = "g".to_string();
        g.effects = Effects::IO;
        g
    };
    let name = |s: &str| s.to_string();
    let ops = [
        (Op::Prim(1, name("print"), vec![0]), "print"),
        (Op::PrimRef(1, name("print")), "print"),
        (Op::Call(1, name("g"), vec![0]), "g"),
        (Op::FnRef(1, name("g")), "g"),
        (Op::Closure(1, name("g"), Vec::new()), "g"),
    ];
    for (op, what) in ops {
        let with = |effects: Effects| {
            let mut f = func(regs(), vec![0], vec![op.clone(), Op::Ret(1)]);
            f.effects = effects;
            Module {
                types: BTreeMap::new(),
                fns: vec![f, io_fn()],
            }
        };
        assert_eq!(with(Effects::IO).verify(), Ok(()), "{op:?}");
        assert_eq!(with(Effects::IO.with(Effects::MCP)).verify(), Ok(()));
        let want = |allowed: &str| {
            Err(format!(
                "f: `{what}` is `io`, where only `{allowed}` is allowed"
            ))
        };
        assert_eq!(with(Effects::PURE).verify(), want("pure"), "{op:?}");
        assert_eq!(with(Effects::MCP).verify(), want("mcp"), "{op:?}");

        // In a contract, even of a function that is `io`.
        let mut f = func(regs(), vec![0], vec![Op::Ret(1)]);
        f.effects = Effects::IO;
        f.requires = vec![Cond {
            ops: vec![op.clone(), Op::Const(2, Const::Bool(true))],
            holds: 2,
        }];
        assert_eq!(refused(vec![f, io_fn()]), want("pure").unwrap_err());
    }
}

#[test]
fn verify_refuses_a_contract_that_reads_a_function_from_outside_it() {
    let f = || Ty::Fn(vec![Ty::Int], Box::new(Ty::Bool));
    let call = |callee: u32| Cond {
        ops: vec![Op::CallReg(2, callee, vec![1])],
        holds: 2,
    };
    let with = |regs: Vec<Ty>, cond: Cond| {
        let mut func = func(regs, vec![0, 1], vec![Op::Ret(1)]);
        func.requires = vec![cond];
        func
    };
    // The parameter, called.
    assert_eq!(
        refused(vec![with(vec![f(), Ty::Int, Ty::Bool], call(0))]),
        "f: a contract reads register 0, which can hold a function from outside it"
    );
    // The parameter inside a vector, only measured.
    let vec_of = Ty::Vec(Box::new(f()), ruchy::types::Size::Const(1));
    let len = Cond {
        ops: vec![Op::Len(3, 0), Op::Const(2, Const::Bool(true))],
        holds: 2,
    };
    assert_eq!(
        refused(vec![with(vec![vec_of, Ty::Int, Ty::Bool, Ty::Nat], len)]),
        "f: a contract reads register 0, which can hold a function from outside it"
    );
    // A function the contract makes itself is its own.
    let mut g = func(
        vec![Ty::Int, Ty::Bool],
        vec![0],
        vec![Op::Const(1, Const::Bool(true)), Op::Ret(1)],
    );
    g.name = "g".to_string();
    let own = Cond {
        ops: vec![Op::FnRef(3, "g".to_string()), Op::CallReg(2, 3, vec![1])],
        holds: 2,
    };
    let m = Module {
        types: BTreeMap::new(),
        fns: vec![with(vec![f(), Ty::Int, Ty::Bool, f()], own), g],
    };
    assert_eq!(m.verify(), Ok(()));
}
