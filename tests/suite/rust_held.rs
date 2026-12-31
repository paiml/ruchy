//! A value of a type that holds values of itself is freed in emitted Rust as in
//! the interpreter: at any depth, without a call for each level
//! (`src/rust/held.rs`).

use crate::emitted;
use emitted::{both, rust};

/// The program makes a value of a million levels with `next`, from `first`, and
/// ends with `last`.
fn deep(name: &str, types: &str, ty: &str, [first, next, last]: [&str; 3], want: &str) {
    let src = format!(
        "{types}\ndef main : Int :=\n  let mut t : {ty} := {first}\n  for i in 0..1000000 do\n    \
           t := {next}\n  {last}\n"
    );
    let (text, out) = both(name, &src, false);
    assert_eq!(out.trim(), want, "{name}");
    assert!(text.contains("struct Held<"), "{text}");
}

#[test]
fn a_value_of_a_million_levels_is_freed() {
    deep(
        "held-record",
        "type T := { kids : Vec T ?, k : Int }\n",
        "T",
        [
            "{ kids := [], k := 0 }",
            "{ kids := [t], k := 1 }",
            "t.k + t.kids[0].k",
        ],
        "2",
    );
    deep(
        "held-variant",
        "type T := | Leaf | Node T Int T\n",
        "T",
        [
            "Leaf",
            "Node t 5 Leaf",
            "match t\n    | Leaf => 0\n    | Node _ k _ => k",
        ],
        "5",
    );
    deep(
        "held-tuple",
        "type T := { next : Option (Int, T) }\n",
        "T",
        [
            "{ next := None }",
            "{ next := Some (3, t) }",
            "match t.next\n    | None => 0\n    | Some p => p.0",
        ],
        "3",
    );
    deep(
        "held-two",
        "type A := | Stop | More B\ntype B := { a : Vec A ?, k : Int }\n",
        "A",
        [
            "Stop",
            "More { a := [t, Stop, t], k := 7 }",
            "match t\n    | Stop => 0\n    | More b => b.k",
        ],
        "7",
    );
}

#[test]
fn a_field_that_is_held_is_read_written_compared_and_printed() {
    let src = "type T := { kids : Vec T ?, k : Int }
type L := | Nil | Cons Int L
def leaf (k : Int) : T := { kids := [], k := k }
def tail (l : L) : L :=
  match l
    | Nil => Nil
    | Cons _ rest => rest
def main : (T, T, Bool, Bool, L) :=
  let mut a : T := { kids := [leaf 1, leaf 2], k := 3 }
  let b := a
  a.kids := [leaf 4, b]
  a.k := 5
  let l := Cons 1 (Cons (0 - 2) Nil)
  (a, b, a == b, b == b, tail l)
";
    let (text, out) = both("held-fields", src, false);
    assert!(text.contains("struct Held<"), "{text}");
    assert!(out.contains("Cons (-2) Nil"), "{out}");
}

#[test]
fn a_type_that_does_not_hold_itself_has_no_held_field() {
    let src = "type P := { xs : Vec Int ?, at : Option Int }
type S := | One P | Two (Vec P ?)
def main : S := Two [{ xs := [1, 2], at := Some 3 }]
";
    assert!(!rust(src, false).contains("Held"));
}

/// `fun`s that each hold the one before, `levels` of them.
fn chain(levels: usize) -> (String, String) {
    let types = "type S := | One Int | Two\ndef keep (g : Int -> Int) (x : Int) : Int := x\n";
    let main = format!(
        "S :=\n  let mut f : Int -> Int := fun x => x\n  for i in 0..{levels} do\n    let g := f\n    \
           f := fun x => keep g x\n  One 1"
    );
    (types.to_string(), main)
}

/// `h` runs again by a function that its argument holds. No function calls
/// itself, and no `fun` is called by its name.
const AGAIN: &str = "type F := | F (F -> Int) Int
def h (x : F) : Int :=
  match x
    | F g n =>
      if n == 0 then 7 else (map g [F g (n - 1)])[0]
";

/// Only a program whose values can nest without end, or that recurses, runs on a
/// thread with a larger stack.
#[test]
fn a_thread_is_made_only_for_values_that_can_nest() {
    let thread = |types: &str, main: &str| {
        let text = rust(&format!("{types}def main : {main}\n"), false);
        text.contains("thread::Builder")
    };
    for (types, main) in [
        ("type P := { x : Int }\n", "P := { x := 1 }"),
        ("type S := | One Int | Two (Vec Int ?)\n", "S := Two [1]"),
        ("type W a := | W a\n", "W (W Int) := W (W 1)"),
        (
            "type F := | End | Then (Int -> Int)\n",
            "Int :=\n  let f := Then (fun x => x)\n  1",
        ),
        ("", "Option (Option Int) := Some (Some 1)"),
        (
            "",
            "Vec Int 2 :=\n  let n := 1\n  map (fun x => x + n) [1, 2]",
        ),
    ] {
        assert!(!thread(types, main), "{types}{main}");
    }
    let (types, main) = chain(3);
    for (types, main) in [
        ("type T := { kids : Vec T ? }\n", "T := { kids := [] }"),
        ("type L := | Nil | More L\n", "L := More Nil"),
        ("type A := { b : Option B }\ntype B := { a : A }\n", "A := { b := None }"),
        (&types, &main),
        (AGAIN, "Int := h (F h 3)"),
        (
            "type F := | End | Then (Int -> Int)\ndef hold (g : F) (x : Int) : Int := x\n",
            "Int :=\n  let mut f := End\n  for i in 0..3 do\n    let g := f\n    f := Then (fun x => hold g x)\n  1",
        ),
    ] {
        assert!(thread(types, main), "{types}{main}");
    }
}

/// A chain of `fun`s is freed by a call for each: more than the main thread's
/// stack has room for.
#[test]
fn a_long_chain_of_funs_is_freed() {
    let (types, main) = chain(400_000);
    let (_, out) = both("held-funs", &format!("{types}def main : {main}\n"), false);
    assert_eq!(out.trim(), "One 1");
}

/// 90,000 calls are more than the main thread's stack has room for, and
/// 1,000,000 are more than may be in progress.
#[test]
fn a_function_that_a_value_holds_can_run_again() {
    let (_, out) = both(
        "held-again",
        &format!("{AGAIN}def main : Int := h (F h 90000)\n"),
        false,
    );
    assert_eq!(out.trim(), "7");
    let record = "type R := { g : R -> Int, n : Int }
def h (x : R) : Int :=
  let g := x.g
  if x.n == 0 then 7 else (map g [{ g := g, n := x.n - 1 }])[0]
";
    let (_, out) = both(
        "held-again-record",
        &format!("{record}def main : Int := h {{ g := h, n := 90000 }}\n"),
        false,
    );
    assert_eq!(out.trim(), "7");
}

fn emit_result(src: &str) -> Result<String, String> {
    let prog = ruchy::parse::parse(src).expect("parse");
    let typed = ruchy::check::check(&prog).expect("check");
    let module = ruchy::lower::lower(&typed);
    ruchy::rust::emit(&module, "test.ruchy")
}

#[test]
fn nonregular_direct_recursive_type_is_refused() {
    let src =
        "type N a := | End | More a (N (a, a))\ndef main : N Int := More 1 (More (2, 3) End)\n";
    let err = emit_result(src).expect_err("non-regular type must be refused");
    assert!(err.contains("`N`"), "diagnostic must name type `N`: {err}");
    assert!(
        err.contains("non-regular"),
        "diagnostic must explain non-regularity: {err}"
    );

    let rec =
        "type Grow a := { kids : Vec (Grow (a, a)) ? }\ndef main : Grow Int := { kids := [] }\n";
    let err = emit_result(rec).expect_err("non-regular record type must be refused");
    assert!(
        err.contains("`Grow`"),
        "diagnostic must name type `Grow`: {err}"
    );

    let wrapped =
        "type Wrap a := | WEnd | WMore (Option (Wrap (a, a)))\ndef main : Wrap Int := WEnd\n";
    let err = emit_result(wrapped).expect_err("wrapped non-regular type must be refused");
    assert!(
        err.contains("`Wrap`"),
        "diagnostic must name type `Wrap`: {err}"
    );
}

#[test]
fn nonregular_mutual_recursive_type_is_refused() {
    let src = "type A a := | AEnd | AGo (B (a, a))\ntype B a := | BEnd | BGo (A a)\ndef main : A Int := AGo (BGo AEnd)\n";
    let err = emit_result(src).expect_err("mutually non-regular type must be refused");
    assert!(
        err.contains("`A`") || err.contains("`B`"),
        "diagnostic must name the recursive type: {err}"
    );
    assert!(
        err.contains("non-regular"),
        "diagnostic must explain non-regularity: {err}"
    );
}

#[test]
fn nonregular_type_is_refused_by_transpile_and_build_cli() {
    let dir = crate::common::fresh("nonregular-cli");
    let file = dir.join("grow.ruchy");
    std::fs::write(
        &file,
        "type N a := | End | More a (N (a, a))\ndef main : N Int := More 1 (More (2, 3) End)\n",
    )
    .expect("write");
    let path = file.to_str().expect("utf8").to_string();

    let (mut out, mut err_buf) = (Vec::new(), Vec::new());
    let code = ruchy::cli::run(&["transpile".into(), path.clone()], &mut out, &mut err_buf);
    assert_eq!(code, 1, "transpile must reject non-regular type");
    let err = String::from_utf8_lossy(&err_buf);
    assert!(err.contains("`N`"), "transpile err: {err}");

    let out_bin = dir.join("grow-bin");
    let (mut out, mut err_buf) = (Vec::new(), Vec::new());
    let code = ruchy::cli::run(
        &[
            "build".into(),
            path,
            "-o".into(),
            out_bin.to_str().expect("utf8").to_string(),
        ],
        &mut out,
        &mut err_buf,
    );
    assert_eq!(code, 1, "build must reject non-regular type");
    let err = String::from_utf8_lossy(&err_buf);
    assert!(err.contains("`N`"), "build err: {err}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn regular_polymorphic_recursive_types_still_work() {
    let list_src = "type List a := | Nil | Cons a (List a)
def sum_list (xs : List Int) : Int :=
  match xs
    | Nil => 0
    | Cons x rest => x + sum_list rest
def main : Int := sum_list (Cons 10 (Cons 20 (Cons 12 Nil)))
";
    let (_, out) = both("regular-list", list_src, false);
    assert_eq!(out.trim(), "42");

    let mutual_src = "type Even a := | ENil | ECons a (Odd a)
type Odd a := | ONil | OCons a (Even a)
def main : Even Int := ECons 1 (OCons 2 ENil)
";
    let (_, out) = both("regular-mutual", mutual_src, false);
    assert_eq!(out.trim(), "ECons 1 (OCons 2 ENil)");

    let swap_src = "type Alt a b := | AEnd | ASwap a (Alt b a)
def main : Alt Int Bool := ASwap 1 (ASwap true AEnd)
";
    let (_, out) = both("regular-swap", swap_src, false);
    assert_eq!(out.trim(), "ASwap 1 (ASwap true AEnd)");

    let rose_src = "type List a := | Nil | Cons a (List a)
type Rose a := | Rose a (List (Rose a))
def main : Rose Int := Rose 1 (Cons (Rose 2 Nil) Nil)
";
    let (_, out) = both("regular-rose", rose_src, false);
    assert_eq!(out.trim(), "Rose 1 (Cons (Rose 2 Nil) Nil)");
}

#[test]
fn finite_instantiation_types_are_accepted() {
    let cases = [
        "type Tree a b := | Leaf a b | Sub (Tree (Option Int) b)\ndef main : Tree Int Bool := Sub (Leaf (Some 1) true)\n",
        "type Stage a b := | Done a | Next (Stage (Option b) Int)\ndef main : Stage Int Bool := Next (Done (Some true))\n",
        "type Tree a := | Leaf a | One (Tree (Option Int)) | Two (Tree (Option (Option Int)))\ndef main : Tree Int := One (Two (Leaf (Some (Some 1))))\n",
        "type N a := | E | M (N (N Int))\ndef main : N Int := M (M E)\n",
        "type S a := | SE | SM (S (secret a))\ndef main : S Int := SM SE\n",
        "type Stmt a := | Do (Option (Expr a))\ntype Expr a := | Val a | Pair (Option (Int, Stmt a))\ndef main : Stmt Int := Do (Some (Val 1))\n",
        "type List a := | Nil | Cons a (List a)\ntype Rose a := | Node a (List (Edge a))\ntype Edge a := | Edge Str (List (Int, Rose a))\ndef main : Rose Int := Node 1 Nil\n",
        "type A := | A (Option B)\ntype B := | B (Option (Int, C))\ntype C := | C (Option (Int, (Int, A)))\ndef main : A := A None\n",
    ];
    for src in cases {
        emit_result(src)
            .unwrap_or_else(|e| panic!("finite type must be accepted:\n{src}\nerr: {e}"));
    }
}

#[test]
fn diamond_dag_and_permutations_finish_quickly() {
    let mut dag = String::from("type T0 := { a : Int }\n");
    for i in 1..=35 {
        let prev = i - 1;
        dag.push_str(&format!("type T{i} := {{ a : T{prev}, b : T{prev} }}\n"));
    }
    dag.push_str("def main : T0 := { a := 1 }\n");
    emit_result(&dag).expect("36-level diamond DAG must be accepted without hanging");

    let perm4 = "type Perm a b c d := | PEnd | P1 (Perm b a c d) | P2 (Perm b c d a)\ndef main : Perm Int Bool Str Nat := P1 (P2 PEnd)\n";
    emit_result(perm4).expect("4-param permutation type must be accepted without hanging");

    let perm5 = "type P5 a b c d e := | PEnd | Rot (P5 b c d e a) | Swap (P5 b a c d e)\ndef main : P5 Int Bool Str Nat f64 := Rot (Swap PEnd)\n";
    emit_result(perm5).expect("5-param permutation type must be accepted without hanging");
}

#[test]
fn exponential_cycle_is_refused_without_oom() {
    let mut src = String::new();
    for i in 0..10 {
        let next = (i + 1) % 10;
        src.push_str(&format!(
            "type C{i} a := | E{i} | M{i} (C{next} (a, a, a, a, a, a, a, a))\n"
        ));
    }
    src.push_str("def main : C0 Int := E0\n");
    let err = emit_result(&src).expect_err("10-cycle exponential type must be refused");
    assert!(err.contains("`C0`"), "diagnostic must name `C0`: {err}");
}

#[test]
fn wrapper_before_nonregular_type_names_offending_type_and_finishes_fast() {
    let opt_grow = "type A := | MkA (B Int)\ntype B a := | End | More (B (Option a))\ndef main : A := MkA End\n";
    let err = emit_result(opt_grow).expect_err("wrapped Option-growing type must be refused");
    assert!(
        err.contains("`B`") && !err.contains("`A`"),
        "diagnostic must name `B`, not wrapper `A`: {err}"
    );

    let pair_grow =
        "type A := | MkA (B Int)\ntype B a := | End | More (B (a, a))\ndef main : A := MkA End\n";
    let err = emit_result(pair_grow).expect_err("wrapped pair-growing type must be refused");
    assert!(
        err.contains("`B`") && !err.contains("`A`"),
        "diagnostic must name `B`, not wrapper `A`: {err}"
    );

    let asym_scc = "type A a := | AEnd | AGo (B a)\ntype B a := | BEnd | BGo (A Int) | BGrow (B (Option a))\ndef main : A Int := AEnd\n";
    let err = emit_result(asym_scc).expect_err("asymmetric non-regular SCC must be refused");
    assert!(
        err.contains("`A`") || err.contains("`B`"),
        "diagnostic must name the offending SCC type: {err}"
    );
}

#[test]
fn large_acyclic_chain_and_monomorphic_scc_partner_behave_cleanly() {
    let mut chain = String::from("type T0 := { x : Int }\n");
    for i in 1..500 {
        let prev = i - 1;
        chain.push_str(&format!("type T{i} := {{ x : T{prev} }}\n"));
    }
    chain.push_str("def main : T0 := { x := 1 }\n");
    emit_result(&chain).expect("500-type acyclic chain must finish quickly without false error");

    let referenced_nonrec =
        "type Z := { a : A }\ntype A := { b : B }\ntype B := { x : Int }\ndef main : Z := { a := { b := { x := 1 } } }\n";
    emit_result(referenced_nonrec).expect("referenced non-recursive types must be accepted");

    let mono_partner = "type A := | AEnd | AGo (B Int)\ntype B a := | BEnd | BGo A | BGrow (B (a, a))\ndef main : A := AEnd\n";
    let err = emit_result(mono_partner).expect_err("growing parametric partner must be refused");
    assert!(
        err.contains("`B`") && !err.contains("`A`"),
        "diagnostic must name parametric `B`, not 0-param `A`: {err}"
    );
}
