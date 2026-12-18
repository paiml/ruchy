//! The obligations found in the IR: one for each site that can fault.

use ruchy::check::check;
use ruchy::lower::lower;
use ruchy::oblige::{all, Kind, Status};
use ruchy::parse::parse;

/// The kind and the `of` of each obligation of a program, by function.
fn found(src: &str) -> Vec<(String, Kind, String)> {
    let prog = parse(src).unwrap_or_else(|e| panic!("parse: {e}\n{src}"));
    let checked = check(&prog).unwrap_or_else(|e| panic!("check: {e}\n{src}"));
    let module = lower(&checked);
    let found = all(&module, &[]);
    // Numbered from 0 within each function, with no gap.
    for f in &module.fns {
        let own = found.iter().filter(|o| o.func == f.name);
        assert!(own.enumerate().all(|(n, o)| o.number as usize == n));
    }
    assert!(found.iter().all(|o| o.status == Status::Checked));
    let short = |o: &ruchy::oblige::Obligation| (o.func.clone(), o.kind, o.of.clone());
    found.iter().map(short).collect()
}

fn kinds(src: &str) -> Vec<Kind> {
    found(src).into_iter().map(|o| o.1).collect()
}

#[test]
fn whole_number_arithmetic_is_a_site_and_float_arithmetic_is_not() {
    use Kind::{Add, Div, Mul, Neg, Rem, Sub};
    assert_eq!(
        kinds("def f (a : Int) (b : Int) : Int := -(a + b - a * b / a % b)"),
        [Add, Mul, Div, Rem, Sub, Neg]
    );
    assert_eq!(
        kinds("def f (a : Nat) (b : Nat) : Nat := a + b - a * b / a % b"),
        [Add, Mul, Div, Rem, Sub]
    );
    for ty in ["f64", "f32"] {
        let src = format!("def f (a : {ty}) (b : {ty}) : {ty} := -(a + b - a * b / a)");
        assert_eq!(kinds(&src), []);
    }
    assert_eq!(
        kinds("def f (a : Int) (b : Int) : Bool := a < b && a == b || !(a >= b)"),
        []
    );
    assert_eq!(
        kinds("def f (a : secret Int) (b : secret Int) : secret Int := a + b"),
        [Add]
    );
}

#[test]
fn an_index_is_a_site_read_or_replaced() {
    assert_eq!(
        kinds("def f (v : Vec Int 3) (i : Nat) : Int := v[i]"),
        [Kind::Index]
    );
    assert_eq!(
        kinds(
            "def f (v : Vec Int 3) : Vec Int 3 :=\n  \
               let mut w := v\n  \
               w[0] := 1\n  \
               w"
        ),
        [Kind::Index]
    );
}

#[test]
fn sites_inside_control_flow_and_contracts_are_found() {
    use Kind::{Add, Ensures, Index, Mul, Requires, Sub};
    assert_eq!(
        kinds(
            "def f (v : Vec Int 3) (n : Int) : Int requires n * 1 > 0 requires n > 1 \
             ensures result - 1 > 0 :=\n  \
               let mut s := 0\n  \
               for i in 0..3 do\n    \
                 s := s + v[i]\n  \
               while s < n do\n    \
                 s := s * 2\n  \
               if s > 9 then s - 1 else s + 1"
        ),
        [Requires, Requires, Ensures, Index, Add, Mul, Sub, Add, Mul, Sub]
    );
    let of: Vec<String> =
        found("def f (n : Int) : Int requires n > 0 requires n > 1 ensures result > 0 := n")
            .into_iter()
            .map(|o| o.2)
            .collect();
    assert_eq!(of, ["1", "2", "1"]);
}

#[test]
fn a_built_in_that_calls_aprender_is_a_site_called_or_named() {
    let got = found(
        "def f (v : Vec f32 4) : Vec f32 4 := map (fun x => x) v\n\
         def g (a : Vec f64 4) : Result (Vec f64 ?) SolveError := cholesky a 2\n\
         def h : Vec f64 ? -> Nat -> Result (Vec f64 ?) SolveError := cholesky\n\
         def k : Vec (Result (Vec f64 ?) SolveError) 1 := map (fun a => cholesky a 2) [[4.0, 2.0, 2.0, 3.0]]",
    );
    let prim = |func: &str| (func.to_string(), Kind::Prim, "cholesky".to_string());
    assert_eq!(got, [prim("g"), prim("h"), prim("k$0")]);
}

#[test]
fn a_total_function_must_end() {
    let src = "total def id (n : Nat) : Nat := n\ntotal def spin (n : Nat) : Nat := spin n\n\
               def plain (n : Nat) : Nat := n\n";
    let prog = parse(src).expect("parses");
    let checked = check(&prog).expect("checks");
    let fell: Vec<String> = checked.fallbacks.iter().map(|b| b.func.clone()).collect();
    assert_eq!(fell, ["spin"]);
    let got = all(&lower(&checked), &fell);
    let short: Vec<(&str, Kind, Status)> = got
        .iter()
        .map(|o| (o.func.as_str(), o.kind, o.status))
        .collect();
    assert_eq!(
        short,
        [
            ("id", Kind::Ends, Status::Proven),
            ("spin", Kind::Ends, Status::Checked)
        ]
    );
    // A module that still marks the fallen function `total` says the same.
    let mut module = lower(&checked);
    for f in &mut module.fns {
        f.total = true;
    }
    let ends: Vec<Status> = all(&module, &fell)
        .iter()
        .filter(|o| o.kind == Kind::Ends)
        .map(|o| o.status)
        .collect();
    assert_eq!(ends, [Status::Proven, Status::Checked, Status::Proven]);
}

#[test]
fn the_text_of_each_kind() {
    use ruchy::oblige::{report, Obligation};
    let texts = [
        (Kind::Index, "an index is inside its vector"),
        (Kind::Add, "the result of a `+` fits"),
        (Kind::Sub, "the result of a `-` fits"),
        (Kind::Mul, "the result of a `*` fits"),
        (Kind::Neg, "the result of a negation fits"),
        (
            Kind::Div,
            "the divisor of a `/` is not zero, and the result fits",
        ),
        (
            Kind::Rem,
            "the divisor of a `%` is not zero, and the result fits",
        ),
        (Kind::Ends, "the function ends"),
        (Kind::Requires, "`requires` x holds at each call"),
        (Kind::Ensures, "`ensures` x holds at each return"),
        (Kind::Prim, "the precondition of `x` holds"),
    ];
    for (kind, text) in texts {
        let mut o = Obligation {
            func: "f".to_string(),
            number: 7,
            kind,
            of: "x".to_string(),
            status: Status::Proven,
        };
        assert_eq!(o.to_string(), format!("f#7 {text}: proven"));
        o.status = Status::Checked;
        assert_eq!(o.to_string(), format!("f#7 {text}: checked at run time"));
    }
    assert_eq!(
        report(&[]),
        "0 obligations: 0 proven, 0 checked at run time\n"
    );
}
