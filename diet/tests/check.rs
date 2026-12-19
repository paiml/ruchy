//! The type checker over whole programs: what it accepts, the types it
//! finds, and the message for each thing it refuses.

use ruchy::ast::{Decl, Expr, ExprKind, Stmt};
use ruchy::check::check;
use ruchy::parse::parse;
use ruchy::typed::{Checked, TExpr, TFn, TKind, TPat, TStmt};

fn ok(src: &str) -> Checked {
    let prog = parse(src).unwrap_or_else(|e| panic!("parse: {e}\n{src}"));
    check(&prog).unwrap_or_else(|e| panic!("check: {e}\n{src}"))
}

fn err(src: &str) -> String {
    let prog = parse(src).unwrap_or_else(|e| panic!("parse: {e}\n{src}"));
    match check(&prog) {
        Ok(_) => panic!("accepted:\n{src}"),
        Err(e) => e.msg,
    }
}

fn func<'a>(c: &'a Checked, name: &str) -> &'a TFn {
    c.fns.iter().find(|f| f.name == name).expect(name)
}

/// The statements of a function whose body is a block.
fn stmts(f: &TFn) -> &[TStmt] {
    match &f.body.kind {
        TKind::Block(stmts) => stmts,
        other => panic!("not a block: {other:?}"),
    }
}

/// The type a `let` gave its one name.
fn let_ty(s: &TStmt) -> String {
    match s {
        TStmt::Let {
            pat: TPat::Var(_, ty),
            ..
        } => ty.to_string(),
        other => panic!("not a simple let: {other:?}"),
    }
}

fn value(s: &TStmt) -> &TExpr {
    match s {
        TStmt::Let { value, .. } | TStmt::Open { value, .. } | TStmt::Expr(value) => value,
        other => panic!("no value: {other:?}"),
    }
}

/// Each case is a program and a part of the message it must be refused with.
fn refused(cases: &[(&str, &str)]) {
    for (src, want) in cases {
        let msg = err(src);
        assert!(
            msg.contains(want),
            "program:\n{src}\nmessage: {msg}\nwanted: {want}"
        );
    }
}

const SHAPES: &str = "\
type Point := {x : f64, y : f64}
type Shape :=
  | Circle f64
  | Rect Point Point
type Pair a b := {fst : a, snd : b}
type Tree a :=
  | Leaf
  | Node (Tree a) a (Tree a)
def inc (x : Int) : Int := x + 1
def half (x : Int) : Option Int :=
  if x % 2 == 0 then Some (x / 2) else None
def read (s : Str) : Result Int Str :=
  if s.len == 0 then Err \"empty\" else Ok 1
";

fn with_shapes(rest: &str) -> String {
    format!("{SHAPES}{rest}")
}

#[test]
fn the_spec_sketches_check() {
    let c = ok("\
def dot (a b : Vec f64 n) : f64 :=
  sum (a * b)

total def fact (n : Nat) : Nat :=
  match n
  | 0 => 1
  | k + 1 => (k + 1) * fact k
");
    let dot = func(&c, "dot");
    assert_eq!(dot.params[0].1.to_string(), "Vec f64 n");
    let TKind::App(f, args) = &dot.body.kind else {
        panic!("{:?}", dot.body.kind)
    };
    assert_eq!(f.kind, TKind::Prim("sum".into()));
    assert_eq!(f.ty.to_string(), "Vec f64 ? -> f64");
    assert_eq!(args[0].ty.to_string(), "Vec f64 n");
    let fact = func(&c, "fact");
    assert!(fact.total && !fact.tool);
    let TKind::Match(_, arms) = &fact.body.kind else {
        panic!("{:?}", fact.body.kind)
    };
    assert_eq!(arms[0].pat, TPat::Int(0, ruchy::types::Ty::Nat));
    assert_eq!(arms[1].pat, TPat::Succ("k".into(), 1));
    assert_eq!(arms[0].body.ty.to_string(), "Nat");
}

#[test]
fn declared_types_records_and_constructors() {
    let c = ok(&with_shapes(
        "\
def area (s : Shape) : f64 :=
  match s
  | Circle r => 3.14 * r * r
  | Rect p q => (q.x - p.x) * (q.y - p.y)
def origin : Point := {y := 0.0, x := 1.0}
def swap (p : Pair Int Str) : Pair Str Int := {fst := p.snd, snd := p.fst}
def size (t : Tree Int) : Int :=
  match t
  | Leaf => 0
  | Node l _ r => size l + 1 + size r
def same (a b : Tree Int) : Bool := a == b
def unit_box : Shape := Circle 1.0
def two : Shape := Rect origin origin
",
    ));
    assert_eq!(
        c.types.keys().collect::<Vec<_>>(),
        [
            "Diagonal",
            "FftError",
            "IoError",
            "KnnError",
            "McpError",
            "Option",
            "Pair",
            "Point",
            "Result",
            "Shape",
            "SolveError",
            "SparseError",
            "TensorError",
            "Tree",
            "Triangle",
        ]
    );
    // Fields keep the order written and carry their declared index.
    let TKind::Record(fields) = &func(&c, "origin").body.kind else {
        panic!()
    };
    assert_eq!(fields.iter().map(|f| f.0).collect::<Vec<_>>(), [1, 0]);
    let TKind::Ctor { ty, index, args } = &func(&c, "two").body.kind else {
        panic!()
    };
    assert_eq!((ty.as_str(), *index, args.len()), ("Shape", 1, 2));
    // A function without parameters is a value where it is named.
    assert_eq!(args[0].kind, TKind::Global("origin".into()));
    assert_eq!(args[0].ty.to_string(), "Point");
    let TKind::Match(_, arms) = &func(&c, "area").body.kind else {
        panic!()
    };
    let TKind::Bin(_, l, _) = &arms[1].body.kind else {
        panic!()
    };
    let TKind::Bin(_, qx, _) = &l.kind else {
        panic!()
    };
    assert!(matches!(qx.kind, TKind::Field(_, 0)));
    let swap = func(&c, "swap");
    assert_eq!(swap.body.ty.to_string(), "Pair Str Int");
}

#[test]
fn statements_and_opened_vectors() {
    let c = ok("\
def mean (xs : Vec f64 ?) : f64 :=
  let ⟨n, v⟩ := xs
  let mut acc := 0.0
  for i in 0..n do
    acc := acc + v[i]
  let w : Vec f64 n := v
  acc / int_to_f64 1

def filled (m : Nat) : Vec f64 3 :=
  let mut v := [0.0, 0.0, 0.0]
  let mut i := 0
  while i < 3 do
    v[i] := 1.0
    i := i + 1
  if m == 0 then
    v[0] := 2.0
  v

def count (xs : Vec f64 n) : Nat := n
");
    let mean = stmts(func(&c, "mean"));
    assert!(matches!(&mean[0], TStmt::Open { size, name, .. } if size == "n" && name == "v"));
    assert_eq!(let_ty(&mean[1]), "f64");
    let TStmt::For { var_ty, hi, .. } = &mean[2] else {
        panic!()
    };
    assert_eq!(var_ty.to_string(), "Nat");
    // The size `n` as a value is the length of `v`.
    let TKind::Len(of) = &hi.kind else { panic!() };
    assert_eq!(of.kind, TKind::Local("v".into()));
    assert_eq!(of.ty.to_string(), "Vec f64 n");
    assert_eq!(let_ty(&mean[3]), "Vec f64 n");
    let fill = stmts(func(&c, "filled"));
    assert_eq!(let_ty(&fill[0]), "Vec f64 3");
    assert_eq!(let_ty(&fill[1]), "Nat");
    let TKind::Len(of) = &func(&c, "count").body.kind else {
        panic!()
    };
    assert_eq!(of.kind, TKind::Local("xs".into()));
}

#[test]
fn option_result_and_try() {
    let c = ok(&with_shapes(
        "\
def quarter (x : Int) : Option Int :=
  let h := (half x)?
  half h
def twice (s : Str) : Result (Int, Int) Str :=
  let a := (read s)?
  Ok (a, a)
def nothing : Option Str := None
def pick (o : Option (Int, Str)) : Int :=
  match o
  | Some (n, \"x\") => n
  | Some (_, _) => 1
  | None => 0
",
    ));
    let q = stmts(func(&c, "quarter"));
    assert_eq!(let_ty(&q[0]), "Int");
    assert!(matches!(value(&q[0]).kind, TKind::Try(_)));
    assert_eq!(
        func(&c, "twice").body.ty.to_string(),
        "Result (Int, Int) Str"
    );
    let TKind::Ctor { index, .. } = &func(&c, "nothing").body.kind else {
        panic!()
    };
    assert_eq!(*index, 0);
}

#[test]
fn functions_as_values_and_inference() {
    let c = ok(&with_shapes(
        "\
def scale (k : f64) (xs : Vec f64 n) : Vec f64 n :=
  map (fun x => k * x) xs
def add_up (xs : Vec f64 3) : f64 := fold (fun acc x => acc + x) 0.0 xs
def firsts (rows : Vec (Vec f64 ?) 3) : Vec f64 3 := rows |> map (fun r => r[0])
def apply (f : Int -> Int) (x : Int) : Int := f x
def three : Int := apply inc 2
def four : Int :=
  let add := fun a b => a + b
  let pair := (1, \"s\")
  let (a, _) := pair
  let k := fun _ _ => 7
  add a pair.0 + k 1 \"s\"
def lens (rows : Vec (Vec f64 ?) 3) : Vec Nat 3 := map (fun r => r.len) rows
def nat_lit : Nat := 9223372036854775808
def lowest : Int := -9223372036854775808
def neg (x : f64) (v : Vec Int 2) : Vec Int 2 :=
  let y := -x
  -v
",
    ));
    let four = stmts(func(&c, "four"));
    assert_eq!(let_ty(&four[0]), "Int -> Int -> Int");
    assert_eq!(let_ty(&four[1]), "(Int, Str)");
    assert_eq!(let_ty(&four[3]), "Int -> Str -> Int");
    let TKind::App(f, args) = &func(&c, "three").body.kind else {
        panic!()
    };
    assert_eq!(f.kind, TKind::Global("apply".into()));
    assert_eq!(args[0].ty.to_string(), "Int -> Int");
    let TKind::App(f, _) = &func(&c, "scale").body.kind else {
        panic!()
    };
    assert_eq!(f.ty.to_string(), "(f64 -> f64) -> Vec f64 n -> Vec f64 n");
}

#[test]
fn a_fun_argument_is_checked_after_the_other_arguments() {
    // The parameter type of the `fun` comes from `ps`, which follows it.
    let c = ok(&with_shapes(
        "def xs (ps : Vec Point 2) : Vec f64 2 := map (fun p => p.x) ps\n",
    ));
    assert_eq!(func(&c, "xs").body.ty.to_string(), "Vec f64 2");
}

#[test]
fn secret_values() {
    let c = ok("\
def blind (k : secret Int) (x : Int) : secret Int := k + x
def hide (x : Int) : secret Int := x
def same (a b : secret Int) : secret Bool := a == b
def flip (b : secret Bool) : secret Bool := !b
def minus (k : secret Int) : secret Int := -k
def pair (k : secret Int) : (secret Int, Int) := (1, 2)
def keys (k : secret Int) : Vec (secret Int) ? := [k, 3]
def keys2 (k : secret Int) : Vec (secret Int) ? := [3, k]
def twice (k : Vec (secret Int) 3) : Vec (secret Int) 3 := map (fun x => x + x) k
def add_all (k : Vec (secret Int) 3) (z : secret Int) : secret Int := fold (fun acc x => acc + x) z k
type L := | Nil | Cons Int L
type W := {inner : Option L, fs : Vec Int 1}
tool def public (w : W) (l : L) : (L, W) := (l, w)
");
    assert_eq!(func(&c, "blind").body.ty.to_string(), "secret Int");
    assert_eq!(func(&c, "same").body.ty.to_string(), "secret Bool");
    assert_eq!(func(&c, "keys").body.ty.to_string(), "Vec (secret Int) 2");
    refused(&[
        (
            "def f (k : secret Int) : Int := k\n",
            "expected Int, found secret Int",
        ),
        // `declassify authorization` takes a `secret Str`, and gives
        // back nothing of it.
        (
            "def f (k : secret Int) : Int := (declassify authorization k)?\n",
            "Str",
        ),
        (
            "def f (x : Str) : secret Int := x\n",
            "expected secret Int, found Str",
        ),
        (
            "def f (k : secret Int) : Int := if k == 1 then 1 else 2\n",
            "expected Bool, found secret Bool",
        ),
        (
            "def f (k : secret Int) (b : Bool) : Bool := b && k == 1\n",
            "expected Bool, found secret Bool",
        ),
        (
            "def f (k : secret Nat) (v : Vec Int 3) : Int := v[k]\n",
            "expected Nat, found secret Nat",
        ),
        (
            "def f (k : secret Int) : Bool := (k, 1) == (k, 1)\n",
            "`==` cannot be used with (secret Int, Int)",
        ),
        (
            "def f (v : Vec (secret f64) 2) : Vec (secret f64) 2 := v + v\n",
            "`+` cannot be used with Vec (secret f64) 2",
        ),
        (
            "tool def f (k : secret Int) : Int := 1\n",
            "a tool cannot take or return a `secret` value",
        ),
        (
            "tool def f (k : Int) : Vec (secret Int) 1 := [k]\n",
            "a tool cannot take or return a `secret` value",
        ),
        // A built-in that is given a secret gives a secret back.
        (
            "def f (k : Vec (secret Int) 3) : Vec Int 3 := map (fun x => 0) k\n",
            "`map` is given a secret here, so its result must be secret, and it is Vec Int 3",
        ),
        (
            "def f (k : Vec (secret Int) 3) : Int :=\n  let m := map\n  let v : Vec Int 3 := m (fun x => 0) k\n  1\n",
            "`map` is given a secret here, so its result must be secret",
        ),
        (
            "type Pt := {k : secret Int}\ndef f (ps : Vec Pt 3) : Int := fold (fun acc p => acc + 1) 0 ps\n",
            "`fold` is given a secret here, so its result must be secret, and it is Int",
        ),
        // A secret inside a declared type, at any depth.
        (
            "type Pt := {k : secret Int}\ntool def f (p : Pt) : Int := 1\n",
            "a tool cannot take or return a `secret` value",
        ),
        (
            "type Pt := {k : secret Int}\ntool def f (x : Int) : Pt := {k := x}\n",
            "a tool cannot take or return a `secret` value",
        ),
        (
            "type Mk := | Box (secret Int) | No\ntype W := {inner : Option Mk}\ntool def f (w : Vec W 2) : Int := 1\n",
            "a tool cannot take or return a `secret` value",
        ),
        (
            "type L := | Nil | Cons (secret Int) L\ntool def f (g : Int -> L) : Int := 1\n",
            "a tool cannot take or return a `secret` value",
        ),
        (
            "tool def f (o : Option (Int, secret Int)) : Int := 1\n",
            "a tool cannot take or return a `secret` value",
        ),
    ]);
}

#[test]
fn lengths_in_types() {
    let c = ok("\
def three : f64 := sum [1.0, 2.0, 3.0]
def either (c : Bool) (a : Vec f64 2) (b : Vec f64 ?) : Vec f64 ? :=
  if c then a else b
def keep (a b : Vec f64 ?) : Vec f64 ? :=
  let mut v := a
  v := b
  v
def none : Vec f64 0 := []
def flip (a : Vec f64 ?) : Vec f64 ? := -a
def same (a b : Vec f64 ?) : Bool := a == b
");
    assert_eq!(func(&c, "either").body.ty.to_string(), "Vec f64 ?");
    refused(&[
        (
            "def f (xs : Vec f64 ?) : Vec f64 3 := xs\n",
            "expected Vec f64 3, found Vec f64 ?",
        ),
        (
            "def f (xs : Vec f64 ?) : Vec f64 ? := map (fun x => x) xs\n",
            "found Vec f64 ?",
        ),
        (
            "def f (a : Vec f64 n) (b : Vec f64 m) : Vec f64 n := a + b\n",
            "`+` needs two operands of one type, found Vec f64 n and Vec f64 m",
        ),
        (
            "def f (a : Vec f64 2) : Vec f64 3 := a\n",
            "expected Vec f64 3, found Vec f64 2",
        ),
        ("def f (x : Int) : Vec f64 n := f x\n", "unknown size `n`"),
        // Two hidden lengths are one type and may still differ.
        (
            "def f (a b : Vec f64 ?) : Vec f64 ? := a + b\n",
            "`+` needs two vectors of one known length, found Vec f64 ?",
        ),
        (
            "def f (a b : Vec f64 ?) : f64 := sum (a * b)\n",
            "`*` needs two vectors of one known length, found Vec f64 ?",
        ),
        (
            "def g (a b : Vec f64 n) : f64 := sum (a * b)\ndef f (a b : Vec f64 ?) : f64 := g a b\n",
            "found Vec f64 ?",
        ),
        (
            "def f (n : Nat) (xs : Vec f64 n) : Nat := n\n",
            "`n` is both a parameter and a size",
        ),
        (
            "def f (xs : Vec (Vec f64 n) 2) : Nat := n\n",
            "the size `n` is not the length of a vector in scope",
        ),
        (
            "def f (xs : Vec f64 n) : Nat :=\n  let xs := 1\n  n\n",
            "the size `n` is not the length of a vector in scope",
        ),
        (
            "def f (xs : Vec f64 ?) : f64 :=\n  let v : Vec f64 m := xs\n  1.0\n",
            "unknown size `m`",
        ),
    ]);
}

#[test]
fn contracts() {
    let c = ok("\
def safe_div (a b : Int) : Int requires b != 0 ensures result * b <= a := a / b
");
    let f = func(&c, "safe_div");
    assert_eq!((f.requires.len(), f.ensures.len()), (1, 1));
    assert_eq!(f.ensures[0].ty.to_string(), "Bool");
    refused(&[
        (
            "def f (a : Int) : Int requires a := a\n",
            "expected Bool, found Int",
        ),
        (
            "def f (a : Int) : Int ensures result := a\n",
            "expected Bool, found Int",
        ),
        (
            "def f (a : Int) : Int requires result > 0 := a\n",
            "unknown name `result`",
        ),
        (
            "def f (result : Int) : Int ensures result == 0 := result\n",
            "a parameter cannot be named `result` in a function with `ensures`",
        ),
        (
            &with_shapes("def f (a : Int) : Option Int requires (half a)? > 0 := half a\n"),
            "`?` cannot be used inside a `fun` or a contract",
        ),
    ]);
}

#[test]
fn declarations_refused() {
    refused(&[
        ("type Int := {x : Str}\n", "`Int` is a built-in type"),
        (
            "type P := {x : Str}\ntype P := {y : Str}\n",
            "type `P` is declared twice",
        ),
        ("type Option a := | No\n", "type `Option` is declared twice"),
        ("type P a a := {x : a}\n", "type parameter `a` is repeated"),
        ("type P := {x : Int, x : Int}\n", "field `x` is repeated"),
        (
            "type A := | X\ntype B := | X\n",
            "constructor `X` is declared twice",
        ),
        (
            "type A := | Some Int\n",
            "constructor `Some` is declared twice",
        ),
        (
            "def sum (x : Int) : Int := x\n",
            "`sum` is a built-in function",
        ),
        (
            "def f (x : Int) (x : Int) : Int := x\n",
            "parameter `x` is repeated",
        ),
        (
            "def f : Int := 1\ndef f : Int := 2\n",
            "function `f` is declared twice",
        ),
        (
            "def f (x : 3) : Int := 1\n",
            "a size can stand only as the length",
        ),
        (
            "def f (x : Int f64) : Int := 1\n",
            "`Int` takes no type arguments",
        ),
        (
            "def f (x : Vec f64) : Int := 1\n",
            "`Vec` takes an element type and a size",
        ),
        (
            "def f (x : Option) : Int := 1\n",
            "`Option` takes 1 type arguments, found 0",
        ),
        ("def f (x : Foo) : Int := 1\n", "unknown type `Foo`"),
        (
            "def f (x : a) : Int := 1\n",
            "a function cannot have type variables",
        ),
        (
            "type P a := {x : a Int}\n",
            "the type variable `a` takes no arguments",
        ),
        (
            "def f (x : Vec f64 Int) : Int := 1\n",
            "the length of a `Vec` is a number",
        ),
        (
            "def f (x : Vec f64 f64) : Int := 1\n",
            "the length of a `Vec` is a number",
        ),
        ("type P := {x : Vec f64 n}\n", "unknown size `n`"),
        ("def f : Int := 1 + g\n", "unknown name `g`"),
    ]);
}

#[test]
fn expressions_refused() {
    let cases: &[(&str, &str)] = &[
        ("def f : Int := Foo\n", "unknown constructor `Foo`"),
        ("def f : Option Int := Some\n", "constructor `Some` takes 1 fields, found 0"),
        ("def f : Option Int := None 1\n", "constructor `None` takes 0 fields, found 1"),
        ("def f : Option Int := Some \"s\"\n", "expected Int, found Str"),
        ("def f : Int := Some 1\n", "expected Int, found Option Int"),
        ("def f (x : Int) : Int := x 1\n", "this has type Int and cannot be applied"),
        (
            "def f : Int :=\n  let g := 3\n  g 4\n",
            "this has type Int and cannot be applied",
        ),
        ("def f : Int := inc 1 2\n", "expected 1 arguments, found 2"),
        ("def f : f64 := 1 + 1.0\n", "`+` needs two operands of one type, found Int and f64"),
        ("def f : Bool := true + false\n", "`+` cannot be used with Bool"),
        ("def f (n : Nat) : Nat := -n\n", "`-` cannot be used with Nat"),
        ("def f : Bool := !3\n", "`!` needs a Bool, found Int"),
        ("def f : Bool := \"a\" < \"b\"\n", "`<` cannot be used with Str"),
        ("def f : Bool := inc == inc\n", "`==` cannot be used with Int -> Int"),
        (
            "type H := {f : Int -> Int}\ndef f (h : H) : Bool := h == h\n",
            "`==` cannot be used with H",
        ),
        (
            "type H := | Mk (Int -> Int)\ndef f (h : Option H) : Bool := h != h\n",
            "`!=` cannot be used with Option H",
        ),
        (
            "def f : Int :=\n  let g := fun a b => a + b\n  1\n",
            "cannot infer the operand type of `+`",
        ),
        ("def f : Int := if 1 then 2 else 3\n", "expected Bool, found Int"),
        ("def f (c : Bool) : Int := if c then 1\n", "expected (), found Int"),
        (
            "def f (c : Bool) : Int :=\n  let y := if c then 1 else \"s\"\n  y\n",
            "expected Int, found Str",
        ),
        (
            "def f (c : Bool) : Int :=\n  let y := match c\n    | true => 1\n    | false => \"s\"\n  y\n",
            "expected Int, found Str",
        ),
        (
            "def f : Int :=\n  let g := fun p => p.x\n  1\n",
            "must be known before `.x`",
        ),
        ("def f (p : Point) : f64 := p.z\n", "type Point has no field `z`"),
        ("def f (s : Shape) : f64 := s.x\n", "type Shape has no field `x`"),
        ("def f (x : Int) : Nat := x.len\n", "type Int has no field `len`"),
        ("def f : Int := (1, 2).5\n", "a tuple of 2 has no component 5"),
        ("def f (x : Int) : Int := x.0\n", "type Int is not a tuple"),
        (
            "def f : Int :=\n  let g := fun p => p.0\n  1\n",
            "must be known before `.0`",
        ),
        ("def f (x : Int) : Int := x[0]\n", "type Int cannot be indexed"),
        (
            "def f : Int :=\n  let g := 3\n  g[0]\n",
            "type Int cannot be indexed",
        ),
        (
            "def f (v : Vec Int 3) (i : Int) : Int := v[i]\n",
            "expected Nat, found Int",
        ),
        (
            "def f (v : Vec Int 3) : Vec Int 3 := map (fun x => (half x)?) v\n",
            "`?` cannot be used inside a `fun` or a contract",
        ),
        ("def f (x : Int) : Option Int := Some x?\n", "`?` needs an Option or a Result, found Int"),
        (
            "def f (x : Int) : Int := (half x)?\n",
            "`?` on Option Int cannot return from a function whose result is Int",
        ),
        (
            "def f (s : Str) : Result Int Int := Ok (read s)?\n",
            "`?` on Result Int Str cannot return from a function whose result is Result Int Int",
        ),
        ("def f : (Int, Str) := (1, 2)\n", "expected Str, found Int"),
        ("def f : (Int, Str) := (1, \"a\", 2)\n", "expected (Int, Str), found (Int, Str, Int)"),
        ("def f : Vec Int 2 := [1, \"a\"]\n", "expected Int, found Str"),
        ("def f : Int :=\n  let r := {q := 1}\n  1\n", "no record type has exactly these fields"),
        (
            "type A := {v : Int}\ntype B := {v : Int}\ndef f : Int :=\n  let r := {v := 1}\n  1\n",
            "more than one record type has these fields (A, B); add an annotation",
        ),
        ("def f : Point := {x := 1.0, z := 2.0}\n", "`Point` has no field `z`"),
        ("def f : Point := {x := 1.0, x := 2.0}\n", "field `x` is written twice"),
        ("def f : Point := {x := 1.0}\n", "field `y` of `Point` is missing"),
        ("def f : Point := {x := 1.0, y := 2}\n", "expected f64, found Int"),
        ("def f : Int :=\n  inc 1\n  2\n", "expected (), found Int"),
        ("def f : Int := (fun x x => x) 1 2\n", "parameter `x` is repeated"),
        (
            "def f (v : Vec Int 3) : Vec Int 3 := map (fun a b => a) v\n",
            "expected Int -> ",
        ),
        ("def f : Int := 9223372036854775808\n", "the integer 9223372036854775808 does not fit in Int"),
        ("def f : Int := -(9223372036854775809)\n", "does not fit in Int"),
        ("def f : Int :=\n  let xs := []\n  1\n", "cannot infer the type here"),
        (
            "def f : Int :=\n  let g := fun x => 1\n  1\n",
            "cannot infer the type here",
        ),
    ];
    let cases: Vec<(String, &str)> = cases.iter().map(|(s, m)| (with_shapes(s), *m)).collect();
    let cases: Vec<(&str, &str)> = cases.iter().map(|(s, m)| (s.as_str(), *m)).collect();
    refused(&cases);
}

#[test]
fn an_annotation_picks_the_record_type() {
    let c = ok("\
type A := {v : Int}
type B := {v : Int}
def f : B :=
  let r : A := {v := 1}
  {v := r.v}
");
    assert_eq!(let_ty(&stmts(func(&c, "f"))[0]), "A");
    assert_eq!(func(&c, "f").body.ty.to_string(), "B");
}

#[test]
fn statements_refused() {
    let cases: &[(&str, &str)] = &[
        ("def f : Int :=\n  let mut (a, b) := (1, 2)\n  a\n", "`let mut` binds one name"),
        ("def f : Int :=\n  let Some x := half 2\n  x\n", "this pattern can fail to match"),
        ("def f (x : Int) : Int :=\n  let 0 := x\n  x\n", "this pattern can fail to match"),
        (
            "def f : Int :=\n  let (a, b) := 1\n  a\n",
            "a pattern for a tuple of 2 cannot match a value of type Int",
        ),
        ("def f : Int :=\n  let (a, a) := (1, 2)\n  a\n", "`a` is bound twice in one pattern"),
        (
            "def f (c : Bool) (xs : Vec f64 ?) : Nat :=\n  if c then\n    let ⟨n, v⟩ := xs\n    v[0] := 1.0\n  1\n",
            "a vector can be opened only in the outermost block",
        ),
        (
            "def f : Nat :=\n  let ⟨n, v⟩ := [1.0]\n  n\n",
            "only a `Vec T ?` can be opened, and this is a Vec f64 1",
        ),
        (
            "def f (a : Vec f64 n) (xs : Vec f64 ?) : Nat :=\n  let ⟨n, v⟩ := xs\n  n\n",
            "the name `n` is already in use",
        ),
        (
            "def f (xs : Vec f64 ?) : Nat :=\n  let ⟨v, v⟩ := xs\n  1\n",
            "the name `v` is already in use",
        ),
        (
            "def f (m : Int) (xs : Vec f64 ?) : Nat :=\n  let ⟨m, v⟩ := xs\n  1\n",
            "the name `m` is already in use",
        ),
        ("def f : Int :=\n  let x := 1\n  x := 2\n  x\n", "declare it with `let mut`"),
        ("def f (x : Int) : Int :=\n  x := 2\n  x\n", "declare it with `let mut`"),
        ("def f : Int :=\n  inc := 2\n  1\n", "cannot assign to `inc`: it is not a local variable"),
        (
            "def f : Int :=\n  let mut x := 1\n  let g := fun y =>\n    x := y\n  x\n",
            "a `fun` cannot assign to `x`",
        ),
        (
            "def f : Nat :=\n  let mut v := [1, 2]\n  v.len := 3\n  1\n",
            "cannot assign to a length",
        ),
        ("def f : Int :=\n  let mut x := 1\n  x := \"s\"\n  x\n", "expected Int, found Str"),
        (
            "def f : Int :=\n  for i in 0.0..2.0 do\n    inc 1\n  1\n",
            "expected (), found Int",
        ),
        (
            "def f : Int :=\n  let mut s := 0.0\n  for i in 0.0..2.0 do\n    s := s + i\n  1\n",
            "a `for` range cannot be used with f64",
        ),
        ("def f : Int :=\n  for i in 0..2.0 do\n    ()\n  1\n", "expected Int, found f64"),
        ("def f : Int :=\n  while 1 do\n    ()\n  1\n", "expected Bool, found Int"),
        ("def f : Int :=\n  while true do\n    1\n  1\n", "expected (), found Int"),
        ("def f : Int :=\n  let x := 1\n", "expected Int, found ()"),
    ];
    let cases: Vec<(String, &str)> = cases.iter().map(|(s, m)| (with_shapes(s), *m)).collect();
    let cases: Vec<(&str, &str)> = cases.iter().map(|(s, m)| (s.as_str(), *m)).collect();
    refused(&cases);
}

#[test]
fn assignment_inside_a_fun_to_its_own_variable() {
    ok("\
type P := {x : f64, v : Vec Int 2}
def f : Int :=
  let g := fun y =>
    let mut x := y
    x := x + 1
    x
  let mut p := {x := 0.0, v := [1, 2]}
  p.x := 2.0
  p.v[0] := g 3
  p.v[1]
");
}

#[test]
fn patterns_refused() {
    let cases: &[(&str, &str)] = &[
        (
            "def f (s : Str) : Int := match s | 0 => 1 | _ => 2\n",
            "an integer pattern cannot match a value of type Str",
        ),
        (
            "def f (x : Int) : Int := match x | true => 1 | _ => 2\n",
            "a Bool pattern cannot match a value of type Int",
        ),
        (
            "def f (x : Int) : Int := match x | \"a\" => 1 | _ => 2\n",
            "a Str pattern cannot match a value of type Int",
        ),
        (
            "def f (x : Int) : Int := match x | k + 1 => k | _ => 2\n",
            "a `k + 1` pattern cannot match a value of type Int",
        ),
        (
            "def f (x : Int) : Int := match x | Foo => 1 | _ => 2\n",
            "unknown constructor `Foo`",
        ),
        (
            "def f (x : Int) : Int := match x | Some y => y | _ => 2\n",
            "the constructor `Some` cannot match a value of type Int",
        ),
        (
            "def f (x : Option Int) : Int := match x | Some => 1 | _ => 2\n",
            "constructor `Some` takes 1 fields, found 0",
        ),
        (
            "def f (x : (Int, Int)) : Int := match x | (a, a) => a\n",
            "`a` is bound twice in one pattern",
        ),
        (
            "def f (x : Nat) : Nat := match x | k + 1 => k | _ => 2\n",
            "",
        ),
    ];
    for (src, want) in &cases[..cases.len() - 1] {
        let msg = err(&with_shapes(src));
        assert!(msg.contains(want), "{src}: {msg}");
    }
    ok(&with_shapes(cases[cases.len() - 1].0));
    refused(&[(
        "def f (x : Int) : Int := match x | 9223372036854775808 => 1 | _ => 2\n",
        "does not fit in Int",
    )]);
    let c = ok("def f (x : Nat) (b : Bool) (s : Str) : Nat :=\n  match (x, b, s)\n  | (9223372036854775808, true, \"a\") => 1\n  | (n, _, _) => n\n");
    let TKind::Match(_, arms) = &func(&c, "f").body.kind else {
        panic!()
    };
    assert!(
        matches!(&arms[1].pat, TPat::Tuple(items) if items[0] == TPat::Var("n".into(), ruchy::types::Ty::Nat))
    );
}

#[test]
fn a_target_that_is_not_a_place_is_refused() {
    // The parser never builds this; other producers of the tree might.
    let mut prog = parse("def f : Int :=\n  let mut x := 1\n  x := 2\n  x\n").unwrap();
    let Decl::Fn(f) = &mut prog.decls[0] else {
        panic!()
    };
    let ExprKind::Block(stmts) = &mut f.body.kind else {
        panic!()
    };
    let Stmt::Assign { target, pos, .. } = &mut stmts[1] else {
        panic!()
    };
    *target = Expr {
        kind: ExprKind::Int(1),
        pos: *pos,
    };
    assert_eq!(check(&prog).unwrap_err().msg, "cannot assign to this");
}

#[test]
fn errors_carry_a_position() {
    let prog = parse("def f : Int :=\n  let x := 1\n  x + y\n").unwrap();
    let e = check(&prog).unwrap_err();
    assert_eq!(e.to_string(), "3:7: unknown name `y`");
}

/// The deepest program of this shape that the parser takes.
fn deepest(shape: impl Fn(usize) -> String) -> String {
    let max = ruchy::parse::MAX_DEPTH as usize;
    let n = (1..=max).rev().find(|&n| parse(&shape(n)).is_ok());
    let n = n.expect("no depth parses");
    assert!(n > max / 8, "only {n} levels parse");
    shape(n)
}

#[test]
fn the_tallest_trees_the_parser_gives_are_checked() {
    // The parser bounds the height of the tree, and the checker walks it
    // recursively with no bound of its own.
    let chain = vec!["x"; ruchy::parse::MAX_CHAIN as usize].join(" + ");
    ok(&format!("def f (x : Int) : Int := {chain}\n"));
    let nest = |open: &str, close: &str, n: usize| {
        format!(
            "def f (x : Int) : Int := {}x{}\n",
            open.repeat(n),
            close.repeat(n)
        )
    };
    ok(&deepest(|n| nest("(", ")", n)));
    ok(&deepest(|n| nest("(if x == 0 then ", " else x)", n)));
    ok(&deepest(|n| nest("(match x | _ => ", ")", n)));
    ok(&deepest(|n| {
        nest("inc (", ")", n).replace("def f", "def inc (x : Int) : Int := x\ndef f")
    }));
    // A chain whose last operand is a chain in parentheses: the inner
    // chain hangs one level down, so the heights do not add up.
    let links = "x + ".repeat(ruchy::parse::MAX_CHAIN as usize - 1);
    let parens = deepest(|n| nest("(", ")", n));
    let levels = parens.matches('(').count() - 1;
    ok(&nest(&format!("{links}("), ")", levels));
    // A chain whose first operand is one: the heights add up, and the
    // parser refuses what goes past its bound.
    let links = " + x".repeat(ruchy::parse::MAX_CHAIN as usize / 2 + 1);
    let tall = nest("(", &format!("){links}"), 2);
    assert!(parse(&tall)
        .unwrap_err()
        .msg
        .contains("operator chains deeper"));
    // Long chains inside the deepest nesting.
    let chain = vec!["x"; ruchy::parse::MAX_CHAIN as usize / 2].join(" * ");
    let ifs = deepest(|n| nest("(if x == 0 then ", " else x)", n));
    ok(&ifs.replace("x)", &format!("{chain})")));
}

#[test]
fn a_float_literal_is_an_f64_unless_an_f32_is_asked_for() {
    let c = ok(
        "def f (x : f32) : f32 :=\n  let a := 1.5\n  let b := x + 2.5\n  let c := [0.5, x]\n  b",
    );
    let tys: Vec<String> = stmts(func(&c, "f")).iter().take(3).map(let_ty).collect();
    assert_eq!(tys, ["f64", "f32", "Vec f32 2"]);
    assert_eq!(
        err("def f (x : f32) (y : f64) : f64 := x + y"),
        "`+` needs two operands of one type, found f32 and f64"
    );
    assert_eq!(err("def f : f32 := 1"), "expected f32, found Int");
    assert_eq!(err("def f : Int := 1.0"), "expected Int, found f64");
    assert_eq!(
        err("def f : f32 := 1e39"),
        "the float 1e39 does not fit in f32"
    );
    assert_eq!(
        err("def f (x : f32) : f32 := x * 1e39"),
        "the float 1e39 does not fit in f32"
    );
    ok("def f : f64 := 1e39");
    ok("def f (x : f32) : secret f32 := 2.5");
    ok("def f (x : f32) : Bool := x == 2.5 && x < 3.5");
    ok("def f (x : f32) : f32 := -x");
}

#[test]
fn effects_are_found_for_each_function() {
    let c = ok("def shout (s : Str) : Result Nat IoError := print s\n\
                def twice (s : Str) : Result Nat IoError := Ok ((shout s)? + (shout s)?)\n\
                def apply (f : Str -> Result Nat IoError) (s : Str) : Result Nat IoError := f s\n\
                def named : Result Nat IoError := apply print \"a\"\n\
                def later : Result Nat IoError :=\n  \
                  let f := fun s => write_file s s\n  \
                  f \"a\"\n\
                def even (n : Nat) : Result Nat IoError := if n == 0 then print \"e\" else odd (n - 1)\n\
                def odd (n : Nat) : Result Nat IoError := if n == 0 then Ok 0 else even (n - 1)\n\
                def len (s : Str) : Result Nat IoError := Ok 1\n\
                def add (a : Nat) (b : Nat) : Nat := a + b\n");
    let effects = |name: &str| func(&c, name).effects.to_string();
    for name in ["shout", "twice", "named", "later", "even", "odd"] {
        assert_eq!(effects(name), "io", "{name}");
    }
    // `apply` runs what it is given; the one that names an `io` function is `io`.
    for name in ["apply", "len", "add"] {
        assert_eq!(effects(name), "pure", "{name}");
    }
}

#[test]
fn what_the_effects_refuse() {
    refused(&[
        (
            "def f (s : Str) : Nat := match print s | Ok n => n | Err _ => 0\n",
            "`f` is `io`, so it must return a `Result`",
        ),
        (
            "def g (s : Str) : Result Nat IoError := print s\n\
             def f (s : Str) : Option Nat := match g s | Ok n => Some n | Err _ => None\n",
            "`f` is `io`, so it must return a `Result`",
        ),
        (
            "def f : Str -> Result Nat IoError := print\n",
            "`f` is `io`, so it must return a `Result`",
        ),
        (
            "def f (s : Str) : Nat requires (match print s | Ok _ => true | Err _ => false) := 1\n",
            "a `requires` must be `pure`, and this one is `io`",
        ),
        (
            "def g (s : Str) : Result Nat IoError := print s\n\
             def f (s : Str) : Nat ensures (match g s | Ok _ => true | Err _ => false) := 1\n",
            "an `ensures` must be `pure`, and this one is `io`",
        ),
        // What a function handed in does is not known in the contract.
        (
            "def f (g : Str -> Result Nat IoError) (s : Str) : Nat \
             requires (match g s | Ok _ => true | Err _ => false) := 1\n",
            "a `requires` must be `pure`, and this value can hold a function",
        ),
        (
            "def f (g : Nat -> Nat) : Nat -> Nat ensures result 1 == 1 := g\n",
            "an `ensures` must be `pure`, and this value can hold a function",
        ),
        (
            "def f (g : Nat -> Bool) (v : Vec Nat 2) : Nat \
             requires fold (fun acc x => acc && g x) true v := 1\n",
            "a `requires` must be `pure`, and this value can hold a function",
        ),
        (
            "def f (p : (Nat, Vec (Nat -> Bool) 1)) : Nat requires p.0 == 1 := 1\n",
            "a `requires` must be `pure`, and this value can hold a function",
        ),
        (
            "type Box a := {held : a}\n\
             def f (b : Box (Nat -> Bool)) : Nat requires b.held 1 := 1\n",
            "a `requires` must be `pure`, and this value can hold a function",
        ),
        (
            "type Tree := | Leaf | Node Tree (Nat -> Bool) Tree\n\
             def f (t : Tree) : Nat requires (match t | Leaf => true | Node _ g _ => g 1) := 1\n",
            "a `requires` must be `pure`, and this value can hold a function",
        ),
    ]);
}

#[test]
fn a_contract_may_use_what_cannot_hold_a_function() {
    let c = ok("type L := | Nil | Cons Nat L\n\
        type Box a := {held : a}\n\
        def all (v : Vec Nat 3) (l : L) (b : Box Nat) (s : secret Nat) (t : (Nat, Str)) : Nat\n  \
          requires fold (fun acc x => acc && x > 0) true v\n  \
          requires (match l | Nil => true | Cons n _ => n > 0)\n  \
          requires b.held > 0 && t.0 > 0\n  \
          ensures result > 0 := 1\n");
    assert_eq!(func(&c, "all").effects.to_string(), "pure");
}

/// Only `fin` makes a `Fin`, and one is a place in vectors of its own
/// size alone: each other way to one is refused.
#[test]
fn a_fin_comes_only_from_fin() {
    let cases = [
        ("def main : Fin 3 := 2\n", "expected Fin 3, found Int"),
        (
            "def f (i : Nat) : Fin 4 := i\ndef main : Nat := 0\n",
            "expected Fin 4, found Nat",
        ),
        (
            "def f (i : Fin 3) : Fin 4 := i\ndef main : Nat := 0\n",
            "expected Fin 4, found Fin 3",
        ),
        (
            "def main : Nat :=\n  let a := [1.0, 2.0]\n  let mut i := fin a 0\n  i := 1\n  nat i\n",
            "expected Fin 2, found Int",
        ),
        (
            "def g (i : Fin 3) : Nat := nat i\ndef main : Nat := g 1\n",
            "expected Fin 3, found Int",
        ),
        // No arithmetic and no order: the result would be no place.
        (
            "def f (i : Fin 3) : Nat := i + 1\ndef main : Nat := 0\n",
            "`+` needs two operands of one type, found Fin 3 and Int",
        ),
        (
            "def f (i : Fin 3) : Fin 3 := i + i\ndef main : Nat := 0\n",
            "`+` cannot be used with Fin 3",
        ),
        (
            "def f (i : Fin 3) : Bool := i < i\ndef main : Nat := 0\n",
            "`<` cannot be used with Fin 3",
        ),
        // The size is that of the vector given to `fin`.
        (
            "def g (d : Vec f64 n) (i : Fin n) : f64 := d[i]\n\
             def main : f64 :=\n  let a := [1.0, 2.0, 3.0]\n  g [1.0] (fin a 2)\n",
            "expected Fin 1, found Fin 3",
        ),
        (
            "def g (d : Vec f64 n) (i : Fin n) : f64 := d[i]\n\
             def main : f64 :=\n  let a := [1.0, 2.0]\n  let ⟨k, b⟩ := zeros 1\n  g b (fin a 1)\n",
            "expected Fin k, found Fin 2",
        ),
        (
            "def f (d : Vec f64 n) : Fin n := fin d 0\n\
             def main : Nat :=\n  let i : Fin 2 := f [1.0]\n  0\n",
            "expected Fin 2, found Fin 1",
        ),
        // A vector whose type states no length gives no size.
        (
            "def main : Nat :=\n  let d := zeros 3\n  nat (fin d 1)\n",
            "expected Vec f64 _, found Vec f64 ?",
        ),
        (
            "def f (i : Fin ?) : Nat := nat i\ndef main : Nat := 0\n",
            "`Fin` takes a size, as in `Fin n` or `Fin 3`",
        ),
        (
            "def f (i : Fin 3 4) : Nat := nat i\ndef main : Nat := 0\n",
            "`Fin` takes a size, as in `Fin n` or `Fin 3`",
        ),
        // A secret place would show itself in the time a read takes.
        (
            "def f (i : secret (Fin 3)) (d : Vec f64 3) : f64 := d[i]\ndef main : Nat := 0\n",
            "expected Nat, found secret Fin 3",
        ),
        // One from outside the program has passed no check.
        (
            "type P := { at : Fin 3 }\ntool def t (p : P) : Nat := nat p.at\ndef main : Nat := 0\n",
            "`t` is a `tool`, and a `Fin` value cannot be an argument of a tool",
        ),
        (
            "tool def t (i : Fin 3) : Nat := nat i\ndef main : Nat := 0\n",
            "`t` is a `tool`, and a `Fin` value cannot be an argument of a tool",
        ),
    ];
    for (src, wanted) in &cases {
        assert_eq!(&err(src), wanted, "{src}");
    }
}

/// The proofs take the length a type states as the length of the
/// vector (`src/vc.rs`). These are the ways a vector of another length
/// could come to have such a type, each refused.
#[test]
fn a_vector_never_gets_a_type_that_states_another_length() {
    let two = "def f (d : Vec f64 n) (e : Vec f64 n) : f64 := d[0]\n";
    let cases = [
        // Arguments of two lengths for one size name.
        (
            format!("{two}def main : f64 := f [1.0, 2.0] [1.0]\n"),
            "expected Vec f64 2, found Vec f64 1",
        ),
        (
            format!("{two}def main : f64 := f (zeros 2) (zeros 3)\n"),
            "expected Vec f64 _, found Vec f64 ?",
        ),
        (
            format!(
                "{two}def main : f64 :=\n  let ⟨n, d⟩ := zeros 2\n  let ⟨m, e⟩ := zeros 3\n  f d e\n"
            ),
            "expected Vec f64 n, found Vec f64 m",
        ),
        // One size name for two opened vectors.
        (
            format!(
                "{two}def main : f64 :=\n  let ⟨n, d⟩ := zeros 2\n  let ⟨n, e⟩ := zeros 3\n  f d e\n"
            ),
            "the name `n` is already in use",
        ),
        // A size name opened more than once in a call.
        (
            "def main : f64 :=\n  let mut s := 0.0\n  for i in 0..3 do\n    let ⟨n, d⟩ := zeros i\n    s := s + 1.0\n  s\n"
                .to_string(),
            "a vector can be opened only in the outermost block of a function",
        ),
        // A literal size.
        (
            "def f (d : Vec f64 3) : f64 := d[2]\ndef main : f64 := f (zeros 2)\n".to_string(),
            "expected Vec f64 3, found Vec f64 ?",
        ),
        (
            "def f (d : Vec f64 3) : f64 := d[2]\ndef main : f64 := f [1.0, 2.0]\n".to_string(),
            "expected Vec f64 3, found Vec f64 2",
        ),
        // A local of a named size written with a vector of another.
        (
            format!("{two}def g (d : Vec f64 n) : f64 :=\n  let mut w := d\n  w := zeros 9\n  w[0]\n"),
            "expected Vec f64 n, found Vec f64 ?",
        ),
        (
            "def g (d : Vec f64 n) (e : Vec f64 m) : f64 :=\n  let mut w := d\n  w := e\n  w[0]\n"
                .to_string(),
            "expected Vec f64 n, found Vec f64 m",
        ),
        (
            "def g (d : Vec f64 n) : f64 :=\n  let mut w := d\n  if true then\n    w := [1.0]\n  w[0]\n"
                .to_string(),
            "expected Vec f64 n, found Vec f64 1",
        ),
        // A result of a named size.
        (
            "def g (d : Vec f64 n) : Vec f64 n := zeros 1\n".to_string(),
            "expected Vec f64 n, found Vec f64 ?",
        ),
        // Rows of two lengths under one name.
        (
            "def g (d : Vec (Vec f64 n) 2) : f64 := d[1][0]\ndef main : f64 := g [[1.0], [1.0, 2.0]]\n"
                .to_string(),
            "expected Vec f64 1, found Vec f64 2",
        ),
    ];
    for (src, wanted) in &cases {
        assert_eq!(&err(src), wanted, "{src}");
    }
}

/// `declassify` names `authorization` and nothing else, and gives back
/// no part of the secret.
#[test]
fn a_secret_is_declassified_to_the_authorization_of_a_call_and_nowhere_else() {
    let c = ok("\
def send (k : secret Str) : Result () McpError := declassify authorization k
def open (name : Str) : Result (secret Str) IoError := secret_env name
def main : Int := 1
");
    assert_eq!(func(&c, "send").body.ty.to_string(), "Result () McpError");
    refused(&[
        // Only a `Str` is a token.
        (
            "def f (k : secret Int) : Result () McpError := declassify authorization k",
            "Str",
        ),
        // Nothing of the secret comes back.
        (
            "def f (k : secret Str) : Result Str McpError := declassify authorization k",
            "expected Result Str McpError, found Result () McpError",
        ),
        // What `secret_env` reads stays secret.
        (
            "def f (n : Str) : Result Str IoError := secret_env n",
            "secret Str",
        ),
        (
            "def f (n : Str) : Result Nat IoError := print (secret_env n)?",
            "secret",
        ),
    ]);
}

/// `secret.matches` gives a `Bool` that is not secret, and nothing else
/// of a secret gets out through it or through `secret_file`.
#[test]
fn a_secret_is_declassified_to_the_authorization_of_a_call_and_nowhere_else() {
    let c = ok("\
def send (k : secret Str) : Result () McpError := declassify authorization k
def open (name : Str) : Result (secret Str) IoError := secret_env name
def main : Int := 1
");
    assert_eq!(func(&c, "send").body.ty.to_string(), "Result () McpError");
    refused(&[
        // Only a `Str` is a token.
        (
            "def f (k : secret Int) : Result () McpError := declassify authorization k",
            "Str",
        ),
        // Nothing of the secret comes back.
        (
            "def f (k : secret Str) : Result Str McpError := declassify authorization k",
            "expected Result Str McpError, found Result () McpError",
        ),
        // What `secret_env` reads stays secret.
        (
            "def f (n : Str) : Result Str IoError := secret_env n",
            "secret Str",
        ),
        (
            "def f (n : Str) : Result Nat IoError := print (secret_env n)?",
            "secret",
        ),
    ]);
}

#[test]
fn the_one_way_out_of_a_secret_is_whether_it_matches() {
    let c = ok("\
def says (k : secret Str) (given : Str) : Int := if secret.matches k given then 1 else 0
def read (p : Str) : Result (secret Str) IoError := secret_file p
def both (k : secret Str) : Bool := secret.matches k \"a\" && secret.matches k \"b\"
def main : Int := 1
");
    assert_eq!(func(&c, "both").body.ty.to_string(), "Bool");
    refused(&[
        // The text it is compared with is not a secret.
        (
            "def f (k : secret Str) (j : secret Str) : Bool := secret.matches k j",
            "expected Str, found secret Str",
        ),
        // Only a `Str`.
        (
            "def f (k : secret Int) : Bool := secret.matches k \"1\"",
            "Str",
        ),
        // It is a function of two arguments, not a value to hand on.
        (
            "def f (k : secret Str) : Vec Bool 1 := map (secret.matches k) [\"a\"]",
            "expected 2 arguments, found 1",
        ),
        // What `secret_file` reads stays secret.
        (
            "def f (p : Str) : Result Str IoError := secret_file p",
            "secret Str",
        ),
        (
            "def f (p : Str) : Result Nat IoError := print (secret_file p)?",
            "secret Str",
        ),
        (
            "def f (p : Str) : Result Nat IoError := write_file p (secret_file p)?",
            "secret Str",
        ),
        (
            "def f (p : Str) : Result Bool IoError := Ok ((secret_file p)? == \"a\")",
            "secret",
        ),
    ]);
}

/// A built-in with a check of its own (here `cholesky`) is never given
/// a secret, called or handed on as a value: the rule that an unproven
/// check must not read a secret leans on this.
#[test]
fn a_builtin_with_a_check_of_its_own_takes_no_secret() {
    let ret = "Result (Vec f64 ?) SolveError";
    let cases = [
        format!("def f (k : Vec (secret f64) 4) : {ret} := cholesky k 2"),
        format!("def f (k : Vec (secret f64) 4) : {ret} :=\n  let g := cholesky\n  g k 2"),
        format!(
            "def ap (g : Vec (secret f64) 4 -> Nat -> {ret}) (k : Vec (secret f64) 4) : {ret} := g k 2\n\
             def f (k : Vec (secret f64) 4) : {ret} := ap cholesky k"
        ),
        format!("def f (k : secret (Vec f64 4)) : secret ({ret}) := cholesky k 2"),
        format!("def f (k : Vec f64 4) (n : secret Nat) : {ret} := cholesky k n"),
        // A function that is itself secret is never called.
        format!(
            "def f (k : Vec f64 4) : secret ({ret}) :=\n  \
             let g : secret (Vec f64 ? -> Nat -> {ret}) := cholesky\n  g k 2"
        ),
    ];
    for src in &cases {
        let msg = err(src);
        let refused = msg.starts_with("expected ") || msg.ends_with("cannot be applied");
        assert!(refused && msg.contains("secret"), "{msg}\n{src}");
    }
    // The same with nothing secret is taken.
    ok(&cases[1].replace("secret ", ""));
}
