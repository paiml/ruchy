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
