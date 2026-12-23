//! A value of a type that holds values of itself is freed in emitted Rust as in
//! the interpreter: at any depth, without a call for each level
//! (`src/rust/held.rs`).

#[path = "common/emitted.rs"]
mod emitted;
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
