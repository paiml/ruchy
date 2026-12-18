//! `match`: every value of the type matched has an arm, and every arm
//! can be reached.

use ruchy::check::check;
use ruchy::parse::parse;

const TYPES: &str = "type Shape := | Dot | Circle f64 | Rect f64 f64\n\
type L := | Nil | Cons Int L\n\
type Pt := {x : Int, y : Int}\n";

fn run(body: &str) -> Result<(), String> {
    let src = format!("{TYPES}{body}\n");
    let prog = parse(&src).unwrap_or_else(|e| panic!("parse: {e}\n{src}"));
    check(&prog).map(|_| ()).map_err(|e| e.msg)
}

fn covered(body: &str) {
    if let Err(msg) = run(body) {
        panic!("refused: {msg}\n{body}");
    }
}

/// The value the checker names as unmatched.
fn missing(body: &str) -> String {
    let msg = run(body).expect_err(body);
    let rest = msg
        .strip_prefix("`match` does not cover every case: `")
        .unwrap_or_else(|| panic!("other error: {msg}\n{body}"));
    rest.strip_suffix("` is not matched")
        .expect(&msg)
        .to_string()
}

fn unreached(body: &str) {
    let msg = run(body).expect_err(body);
    assert!(
        msg.starts_with("this arm is never reached"),
        "{msg}\n{body}"
    );
}

#[test]
fn full_matches_are_accepted() {
    for body in [
        "def f (b : Bool) : Int := match b | true => 1 | false => 0",
        "def f (b : Bool) : Int := match b | x => 1",
        "def f (s : Shape) : f64 := match s | Dot => 0.0 | Circle r => r | Rect w h => w * h",
        "def f (s : Shape) : f64 := match s | Circle r => r | _ => 0.0",
        "def f (o : Option Int) : Int := match o | Some x => x | None => 0",
        "def f (o : Option (Option Bool)) : Int :=\n  match o\n  | None => 0\n  | Some None => 1\n  | Some (Some true) => 2\n  | Some (Some false) => 3",
        "def f (r : Result Int Str) : Int := match r | Ok x => x | Err _ => 0",
        "def f (l : L) : Int := match l | Nil => 0 | Cons x Nil => x | Cons x (Cons y _) => x + y",
        "def f (p : (Bool, Bool)) : Int :=\n  match p\n  | (true, true) => 1\n  | (true, false) => 2\n  | (false, _) => 3",
        "def f (n : Nat) : Nat := match n | 0 => 1 | k + 1 => k",
        "def f (n : Nat) : Nat := match n | 0 => 1 | 1 => 1 | k + 2 => k",
        "def f (n : Nat) : Nat := match n | k + 2 => k | 1 => 1 | 0 => 1",
        "def f (n : Nat) : Nat := match n | 18446744073709551615 => 1 | 0 => 0 | k + 1 => k",
        "def f (n : Int) : Int := match n | 0 => 1 | 9223372036854775807 => 2 | _ => 3",
        "def f (s : Str) : Int := match s | \"a\" => 1 | \"b\" => 2 | _ => 3",
        "def f (u : ()) : Int := match u | () => 1",
        "def f (p : Pt) : Int := match p | q => q.x",
        "def f (x : f64) : Int := match x | _ => 1",
        "def f (k : secret Int) : Int := match k | _ => 1",
        "def f (p : (Shape, Nat)) : Int :=\n  match p\n  | (Dot, 0) => 0\n  | (Dot, k + 1) => 1\n  | (_, n) => 2",
    ] {
        covered(body);
    }
}

#[test]
fn a_missing_case_is_named() {
    let cases = [
        ("def f (b : Bool) : Int := match b | true => 1", "false"),
        ("def f (b : Bool) : Int := match b | false => 1", "true"),
        ("def f (s : Shape) : f64 := match s | Dot => 0.0 | Circle r => r", "Rect _ _"),
        ("def f (s : Shape) : f64 := match s | Circle r => r | Rect w h => w", "Dot"),
        ("def f (o : Option Int) : Int := match o | Some x => x", "None"),
        ("def f (o : Option Int) : Int := match o | None => 0", "Some _"),
        (
            "def f (o : Option (Option Bool)) : Int :=\n  match o\n  | None => 0\n  | Some None => 1\n  | Some (Some true) => 2",
            "Some (Some false)",
        ),
        ("def f (r : Result Int Str) : Int := match r | Ok x => x", "Err _"),
        ("def f (r : Result Int Str) : Int := match r | Ok x => x | Err \"no\" => 0", "Err _"),
        ("def f (l : L) : Int := match l | Nil => 0 | Cons x Nil => x", "Cons _ (Cons _ _)"),
        (
            "def f (p : (Bool, Bool)) : Int := match p | (true, true) => 1 | (false, _) => 3",
            "(true, false)",
        ),
        ("def f (p : (Bool, Shape)) : Int := match p | (true, _) => 1 | (_, Dot) => 3", "(false, Circle _)"),
        ("def f (n : Nat) : Nat := match n | 0 => 1", "1"),
        ("def f (n : Nat) : Nat := match n | k + 1 => k", "0"),
        ("def f (n : Nat) : Nat := match n | 0 => 1 | k + 2 => k", "1"),
        ("def f (n : Nat) : Nat := match n | 0 => 1 | 1 => 1 | 3 => 3 | k + 4 => k", "2"),
        ("def f (n : Nat) : Nat := match n | 18446744073709551615 => 1 | 0 => 0", "1"),
        ("def f (n : Int) : Int := match n | 0 => 1 | 1 => 2", "2"),
        ("def f (n : Int) : Int := match n | 0 => 1", "1"),
        ("def f (s : Str) : Int := match s | \"a\" => 1 | \"b\" => 2", "_"),
        ("def f (p : (Str, Bool)) : Int := match p | (\"a\", _) => 1 | (_, true) => 2", "(_, false)"),
        ("def f (p : (Shape, Nat)) : Int := match p | (Dot, 0) => 0 | (Circle _, _) => 1 | (Rect _ _, _) => 2", "(Dot, 1)"),
    ];
    for (body, want) in cases {
        assert_eq!(missing(body), want, "{body}");
    }
}

#[test]
fn an_int_needs_an_arm_that_takes_anything() {
    // The smallest and the largest pattern an Int has leave the rest.
    let body = "def f (n : Int) : Int := match n | 0 => 1 | 9223372036854775807 => 2";
    assert_eq!(missing(body), "1");
    let body = "def f (n : Int) : Int := match n | 0 => 1 | 1 => 1 | 2 => 2";
    assert_eq!(missing(body), "3");
    covered("def f (n : Int) : Int := match n | 0 => 0 | x => x");
    // `k + 1` is for Nat alone, so an Int has no pattern for a range.
    let msg = run("def f (n : Int) : Int := match n | 0 => 0 | k + 1 => k").unwrap_err();
    assert_eq!(msg, "a `k + 1` pattern cannot match a value of type Int");
}

#[test]
fn a_secret_is_not_taken_apart() {
    // Were a pattern allowed to look inside a secret, the columns it
    // looked at would go unchecked here: no such pattern is accepted.
    for body in [
        "def f (p : secret (Bool, Bool)) : Int := match p | (true, true) => 1 | _ => 2",
        "def f (p : secret Bool) : Int := match p | true => 1 | false => 2",
        "def f (p : secret (Option Int)) : Int := match p | None => 1 | Some _ => 2",
        "def f (p : secret Nat) : Int := match p | 0 => 1 | k + 1 => 2",
        "def f (p : secret Str) : Int := match p | \"a\" => 1 | _ => 2",
    ] {
        let msg = run(body).unwrap_err();
        assert!(
            msg.contains("cannot match a value of type secret"),
            "{msg}\n{body}"
        );
    }
    covered("def f (p : (secret Bool, Bool)) : Int := match p | (_, true) => 1 | (s, false) => 2");
    assert_eq!(
        missing("def f (p : (secret Bool, Bool)) : Int := match p | (_, true) => 1"),
        "(_, false)"
    );
}

#[test]
fn a_list_passes_the_type_it_has_so_far_to_its_items() {
    for body in [
        "type A := {x : Int, y : Int}\ntype B := {x : Int, y : Int}\ndef mk (u : Int) : Vec A 1 := [{x := u, y := 0}]",
        "type A := {x : Int, y : Int}\ntype B := {x : Int, y : Int}\ndef mk : A := {x := 1, y := 2}\ndef g : Int := match [mk, {x := 3, y := 4}] | _ => 1",
        "def g (u : Int) : Vec (Str -> Nat) 1 := [fun s => s.len]",
        "def g (f : Str -> Nat) : Int := match [f, fun s => s.len] | _ => 1",
        "def k (s : secret Int) : Vec (secret Int) 3 := [0, s, 1]",
        "def k (s : secret Int) : Nat :=\n  let ks := [s, 0, 1]\n  ks.len",
        "def k (s : secret Int) : Nat :=\n  let ks : Vec (secret Int) 3 := [0, s, 1]\n  ks.len",
    ] {
        covered(body);
    }
    // The first item gives the type when nothing else does.
    let msg = run("def k (s : secret Int) : Nat :=\n  let ks := [0, s]\n  ks.len").unwrap_err();
    assert_eq!(msg, "expected Int, found secret Int");
}

#[test]
fn an_arm_that_cannot_be_reached_is_refused() {
    for body in [
        "def f (b : Bool) : Int := match b | true => 1 | false => 0 | _ => 2",
        "def f (b : Bool) : Int := match b | _ => 1 | true => 0",
        "def f (b : Bool) : Int := match b | true => 1 | true => 0 | false => 2",
        "def f (s : Shape) : f64 := match s | Circle r => r | _ => 0.0 | Dot => 1.0",
        "def f (o : Option Int) : Int := match o | Some x => x | Some 3 => 3 | None => 0",
        "def f (n : Nat) : Nat := match n | k + 1 => k | 5 => 5 | 0 => 0",
        "def f (n : Nat) : Nat := match n | 0 => 0 | k + 1 => k | m => m",
        "def f (n : Int) : Int := match n | 1 => 1 | 1 => 2 | _ => 3",
        "def f (s : Str) : Int := match s | \"a\" => 1 | \"a\" => 2 | _ => 3",
        "def f (p : (Bool, Bool)) : Int :=\n  match p\n  | (true, _) => 1\n  | (_, true) => 2\n  | (false, false) => 3\n  | (false, true) => 4",
        "def f (u : ()) : Int := match u | () => 1 | _ => 2",
        "def f (p : Pt) : Int := match p | q => q.x | _ => 0",
    ] {
        unreached(body);
    }
}

#[test]
fn the_error_points_at_the_match_or_at_the_arm() {
    let at = |src: &str| {
        let e = check(&parse(src).unwrap()).unwrap_err();
        (e.pos.line, e.pos.col)
    };
    let (line, _) = at("def f (b : Bool) : Int :=\n  match b\n  | true => 1\n");
    assert_eq!(line, 2);
    let (line, _) = at("def f (b : Bool) : Int :=\n  match b\n  | _ => 1\n  | true => 0\n");
    assert_eq!(line, 4);
}

#[test]
fn a_match_inside_a_match_is_checked_too() {
    let body = "def f (o : Option Bool) : Int :=\n  match o\n  | None => 0\n  | Some b => match b | true => 1";
    assert_eq!(missing(body), "false");
    let body = "def f (o : Option Bool) : Int :=\n  let g := fun x => match x | Some true => 1 | None => 0\n  g o";
    assert_eq!(missing(body), "Some false");
}

#[test]
fn many_columns_do_not_take_long() {
    // Sixteen Bool columns with one arm per column: first without a
    // catch-all arm, then with one.
    let n = 16;
    let ty = vec!["Bool"; n].join(", ");
    let mut arms = String::new();
    for i in 0..n {
        let mut cells = vec!["_"; n];
        cells[i] = "true";
        arms += &format!("\n  | ({}) => {i}", cells.join(", "));
    }
    let open = format!("def f (p : ({ty})) : Int :=\n  match p{arms}");
    assert_eq!(missing(&open), format!("({})", vec!["false"; n].join(", ")));
    covered(&format!("{open}\n  | _ => 99"));
}
