//! The interpreter: what programs give, where they fault, and that a
//! module the lowering would never give is refused without a panic.

use ruchy::ast::{BinOp, UnOp};
use ruchy::check::check;
use ruchy::ir::{Cond, Const, Func, Module, Op};
use ruchy::lower::lower;
use ruchy::parse::parse;
use ruchy::types::Ty;
use ruchy::vm::{run_with, Engine, Fault, MAX_CALL_DEPTH, MAX_STACK_REGISTERS};
use std::collections::BTreeMap;

const TYPES: &str = "type Shape := | Dot | Circle f64 | Rect f64 f64\n\
type Pt := {x : Int, y : Int}\n\
type L := | Nil | Cons Int L\n";

/// Runs the module on each engine. The two give the same result, the
/// same fault and the same output.
fn run(module: &Module) -> Result<String, Fault> {
    let mut plain = Vec::new();
    let want = run_with(module, &mut plain, Engine::Interpreter);
    let mut fast = Vec::new();
    let got = run_with(module, &mut fast, Engine::Jit);
    assert_eq!(got, want, "the engines disagree");
    assert_eq!(fast, plain, "the engines print differently");
    want
}

/// The module as Rust, or `None` where the Rust is known not to keep it.
fn written(module: &Module, want: &Result<String, Fault>) -> Option<String> {
    // Not kept by the Rust: see the module.
    if matches!(want, Err(Fault::Internal(_))) {
        return None;
    }
    let why = match ruchy::rust::emit(module, "program") {
        Ok(source) => return Some(source),
        Err(why) => why,
    };
    let known = module.verify().is_err()
        || matches!(want, Err(Fault::Entry(_)))
        || why.starts_with(ruchy::rust::NOT_YET);
    assert!(known, "not written as Rust: {why}");
    None
}

/// `source` built as a program in a new folder.
#[cfg(not(target_family = "wasm"))]
fn built(source: &str, new_edition: bool) -> std::path::PathBuf {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("ruchy-rust-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.rs"), source).unwrap();
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    let edition: &[&str] = if new_edition {
        &["--edition", "2021"]
    } else {
        &[]
    };
    let built = std::process::Command::new(rustc)
        .args(edition)
        .args(["-o", "program", "main.rs"])
        .current_dir(&dir)
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "rustc: {errors}\n{source}");
    dir
}

/// Whether `main` has a public `Result T E` return type (not wrapped in `secret`).
#[cfg(not(target_family = "wasm"))]
fn main_returns_public_result(module: &Module) -> bool {
    module
        .fns
        .iter()
        .find(|f| f.name == "main")
        .is_some_and(|f| {
            matches!(
                &f.ret,
                ruchy::types::Ty::Named(name, args) if name == "Result" && args.len() == 2
            )
        })
}

/// The program in `dir` prints what the interpreter prints and ends as it does.
#[cfg(not(target_family = "wasm"))]
fn ends_as(
    dir: &std::path::Path,
    args: &[String],
    want: &Result<String, Fault>,
    printed: &[u8],
    source: &str,
    main_is_result: bool,
) {
    let mut program = std::process::Command::new(dir.join("program"));
    let ran = program.args(args).output().unwrap();
    let (out, err) = (
        String::from_utf8_lossy(&ran.stdout).to_string(),
        String::from_utf8_lossy(&ran.stderr).to_string(),
    );
    let printed = String::from_utf8_lossy(printed);
    let (want_out, want_err, status) = match want {
        Ok(value) => {
            let code = if main_is_result && value.starts_with("Err ") {
                1
            } else {
                0
            };
            (format!("{printed}{value}\n"), String::new(), code)
        }
        Err(fault) => (printed.to_string(), format!("program: fault: {fault}\n"), 3),
    };
    assert_eq!((out, err), (want_out, want_err), "{source}");
    assert_eq!(ran.status.code(), Some(status));
}

/// The module as Rust, built and run: it prints what the interpreter
/// prints and ends as it does.
#[cfg(not(target_family = "wasm"))]
fn as_rust(module: &Module, want: &Result<String, Fault>, printed: &[u8]) {
    use std::sync::atomic::{AtomicBool, Ordering};
    // Programs are built as edition 2015 and 2021 in turn, so that what
    // the emitter writes is built both ways over the tests.
    static NEW: AtomicBool = AtomicBool::new(true);
    let Some(source) = written(module, want) else {
        return;
    };
    let dir = built(&source, NEW.fetch_xor(true, Ordering::Relaxed));
    ends_as(
        &dir,
        &[],
        want,
        printed,
        &source,
        main_returns_public_result(module),
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The same for many modules, each run by itself. Each is a `mod` of one of two
/// programs, for edition 2015 and 2021: to start `rustc` takes longer than to
/// build one of them.
#[cfg(not(target_family = "wasm"))]
fn each_as_rust(modules: &[Module]) {
    // By turns, so that each edition gets some of every kind.
    for (first, new_edition) in [false, true].into_iter().enumerate() {
        let (mut all, mut arms, mut runs) = (String::new(), String::new(), Vec::new());
        for module in modules.iter().skip(first).step_by(2) {
            let mut printed = Vec::new();
            let want = run_with(module, &mut printed, Engine::Interpreter).map(|v| v.to_string());
            let Some(source) = written(module, &want) else {
                continue;
            };
            let k = runs.len();
            let main = source.replacen("\nfn main() {", "\npub fn main() {", 1);
            // In edition 2015 only the root of a crate has the name `std`.
            let main = main.replacen("\nconst FILE", "\nuse std;\nconst FILE", 1);
            all += &format!("mod p{k} {{\n{main}\n}}\n");
            arms += &format!("        Some(\"{k}\") => p{k}::main(),\n");
            runs.push((want, printed, source, main_returns_public_result(module)));
        }
        all += &format!(
            "fn main() {{\n    match std::env::args().nth(1).as_deref() {{\n{arms}        _ => {{}}\n    }}\n}}\n"
        );
        let dir = built(&all, new_edition);
        for (k, (want, printed, source, main_is_result)) in runs.iter().enumerate() {
            ends_as(
                &dir,
                &[k.to_string()],
                want,
                printed,
                source,
                *main_is_result,
            );
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

#[cfg(target_family = "wasm")]
fn each_as_rust(_: &[Module]) {}

/// Runs a program on each engine and as Rust. All give the same.
fn in_all(module: &Module) -> Result<String, Fault> {
    let want = run(module);
    #[cfg(not(target_family = "wasm"))]
    {
        let mut printed = Vec::new();
        let _ = run_with(module, &mut printed, Engine::Interpreter);
        as_rust(module, &want, &printed);
    }
    want
}

fn module(body: &str) -> Module {
    let src = format!("{TYPES}{body}\n");
    let prog = parse(&src).unwrap_or_else(|e| panic!("parse: {e}\n{src}"));
    let checked = check(&prog).unwrap_or_else(|e| panic!("check: {e}\n{src}"));
    lower(&checked)
}

/// `fin a i` is `i` as a place in `a`, or the fault an index gives;
/// a place indexes a vector, and `nat` gives its number back.
#[test]
fn fin_makes_a_place_in_a_vector() {
    let gather = "def gather (d : Vec f64 n) (ix : Vec (Fin n) m) : f64 :=\n  \
                  let mut t := 0.0\n  for i in 0..ix.len do\n    t := t + d[ix[i]]\n  t\n";
    gives(
        &format!(
            "{gather}def main : f64 :=\n  let d := [1.0, 2.0, 3.0]\n  \
             let mut ix := fill 4 (fin d 0)\n  ix[1] := fin d 2\n  ix[2] := fin d 1\n  \
             let ⟨m, jx⟩ := ix\n  gather d jx"
        ),
        "7.0",
    );
    gives(
        "def main : (Nat, Fin 2) :=\n  let a := [1.0, 2.0]\n  (nat (fin a 1), fin a 1)",
        "(1, 1)",
    );
    // A vector whose length the program reads at run time.
    gives(
        "def last (d : Vec f64 n) (i : Fin n) : f64 := d[i]\n\
         def main : f64 :=\n  let mut xs := zeros 3\n  xs[2] := 4.5\n  \
         let ⟨k, d⟩ := xs\n  last d (fin d 2)",
        "4.5",
    );
    // A place is written through as it is read through.
    gives(
        "def main : Vec f64 3 :=\n  let mut d := [1.0, 2.0, 3.0]\n  let i := fin d 2\n  d[i] := 9.0\n  d",
        "[1.0, 2.0, 9.0]",
    );
    // A place of one size is only a number to a vector of another.
    faults(
        "def at (d : Vec f64 2) (i : Fin 3) : f64 := d[i]\n\
         def main : f64 :=\n  let a := [1.0, 2.0, 3.0]\n  at [1.0, 2.0] (fin a 2)",
        Fault::Index { index: 2, len: 2 },
    );
    faults(
        "def main : Nat :=\n  let d := [1.0, 2.0, 3.0]\n  nat (fin d 3)",
        Fault::Index { index: 3, len: 3 },
    );
    faults(
        "def main : Nat :=\n  let ⟨n, d⟩ := zeros 0\n  nat (fin d 0)",
        Fault::Index { index: 0, len: 0 },
    );
    // Inside a `fun`: the check is made at each call of it.
    faults(
        "def main : Vec (Fin 2) 3 := map (fun i => fin [1.0, 2.0] i) [0, 1, 2]",
        Fault::Index { index: 2, len: 2 },
    );
}

#[track_caller]
fn gives(body: &str, want: &str) {
    match in_all(&module(body)) {
        Ok(got) => assert!(got == want, "got {got}, want {want}\n{body}"),
        Err(fault) => panic!("fault: {fault}\n{body}"),
    }
}

#[track_caller]
fn faults(body: &str, want: Fault) {
    assert_eq!(in_all(&module(body)), Err(want), "{body}");
}

/// `main` is the expression, of the type given.
#[track_caller]
fn expr(ty: &str, e: &str, want: &str) {
    gives(&format!("def main : {ty} := {e}"), want);
}

#[test]
fn integer_arithmetic() {
    expr("Int", "1 + 2 * 3 - 4", "3");
    expr("Int", "-7 / 2", "-3");
    expr("Int", "-7 % 2", "-1");
    expr("Int", "7 % -2", "1");
    expr("Nat", "7 / 2 + 7 % 2", "4");
    expr("Int", "-9223372036854775808", "-9223372036854775808");
    expr("Int", "-(3 - 5)", "2");
    expr("Nat", "18446744073709551615", "18446744073709551615");
}

#[test]
fn integer_arithmetic_faults_when_the_result_does_not_fit() {
    let top = "9223372036854775807";
    let low = "-9223372036854775808";
    for e in [
        format!("{top} + 1"),
        format!("{low} - 1"),
        format!("{top} * 2"),
        format!("{low} / -1"),
        format!("{low} % -1"),
        format!("-({low})"),
    ] {
        faults(&format!("def main : Int := {e}"), Fault::Overflow);
    }
    faults("def main : Nat := 1 - 2", Fault::Overflow);
    faults(
        "def main : Nat := 18446744073709551615 + 1",
        Fault::Overflow,
    );
    faults("def main : Int := 1 / 0", Fault::DivideByZero);
    faults("def main : Int := 1 % 0", Fault::DivideByZero);
    faults("def main : Nat := 1 / 0", Fault::DivideByZero);
    faults("def main : Nat := 1 % 0", Fault::DivideByZero);
}

#[test]
fn float_arithmetic_follows_ieee_754() {
    expr("f64", "0.1 + 0.2", "0.30000000000000004");
    expr("f64", "1.0 / 0.0", "inf");
    expr("f64", "-1.0 / 0.0", "-inf");
    expr("f64", "0.0 / 0.0", "NaN");
    expr("f64", "-(0.0 / 0.0)", "NaN");
    expr("f64", "1.0 / 0.0 - 1.0 / 0.0", "NaN");
    expr("f64", "0.0 * -1.0", "-0.0");
    expr("f64", "-0.0", "-0.0");
    expr("f64", "5.5 % 2.0", "1.5");
    expr("f64", "1.0 % 0.0", "NaN");
    expr("f64", "2.0 * 3.5 - 1.0", "6.0");
    expr("f64", "1e300 * 1e10", "inf");
    // A subnormal is kept.
    expr("f64", "5e-324 / 1.0", "5e-324");
    expr("f64", "1e21", "1e21");
    expr("f64", "int_to_f64 9007199254740993", "9007199254740992.0");
}

#[test]
fn comparisons() {
    expr("Bool", "1 < 2 && 2 <= 2 && 3 > 2 && 2 >= 2", "true");
    expr("Bool", "2 < 1 || 3 <= 2 || 2 > 3 || 2 >= 3", "false");
    expr("Bool", "1.5 < 2.5 && 1.5 != 2.5", "true");
    // Every comparison with a NaN is false, but `!=`.
    expr("Bool", "0.0 / 0.0 == 0.0 / 0.0", "false");
    expr("Bool", "0.0 / 0.0 != 0.0 / 0.0", "true");
    expr("Bool", "0.0 / 0.0 < 1.0 || 0.0 / 0.0 >= 1.0", "false");
    expr("Bool", "0.0 == -0.0", "true");
    expr("Bool", "\"a\" == \"a\" && \"a\" != \"b\"", "true");
    expr("Bool", "(1, \"x\") == (1, \"x\")", "true");
    expr("Bool", "[1, 2] == [1, 3]", "false");
    expr(
        "Bool",
        "Circle 1.0 == Circle 1.0 && Circle 1.0 != Dot",
        "true",
    );
    expr("Bool", "Rect 1.0 2.0 == Rect 1.0 3.0", "false");
    expr("Bool", "!(1 == 1)", "false");
    gives(
        "def main : Bool :=\n  let a : Nat := 2\n  let b : Nat := 3\n  a < b && a <= b && !(a > b) && !(a >= b)",
        "true",
    );
}

#[test]
fn and_and_or_do_not_evaluate_what_they_do_not_need() {
    expr("Bool", "false && 1 / 0 == 1", "false");
    expr("Bool", "true || 1 / 0 == 1", "true");
    faults("def main : Bool := true && 1 / 0 == 1", Fault::DivideByZero);
}

#[test]
fn the_text_of_each_kind_of_value() {
    expr("()", "()", "()");
    expr("Str", "\"a\\\"b\\n\"", "\"a\\\"b\\n\"");
    expr("(Int, Bool)", "(1, true)", "(1, true)");
    expr("Vec Int 3", "[1, -2, 3]", "[1, -2, 3]");
    expr("Vec Int 0", "[]", "[]");
    expr("Pt", "{y := 2, x := 1}", "{x := 1, y := 2}");
    expr("Shape", "Dot", "Dot");
    expr("Shape", "Rect 1.0 (-2.5)", "Rect 1.0 (-2.5)");
    expr("Option Shape", "Some (Circle 1.0)", "Some (Circle 1.0)");
    expr("Option Int", "Some (-3)", "Some (-3)");
    expr("Option Int", "None", "None");
    expr(
        "Result (Vec Pt 1) Str",
        "Ok [{x := 1, y := 2}]",
        "Ok [{x := 1, y := 2}]",
    );
    expr("L", "Cons 1 (Cons 2 Nil)", "Cons 1 (Cons 2 Nil)");
    expr("Int -> Int", "fun x => x", "<fn>");
    gives(
        "def key : secret Int := 7\ndef main : (Int, secret Int) := (1, key)",
        "(1, <secret>)",
    );
}

#[test]
fn locals_blocks_and_if() {
    gives(
        "def main : Int :=\n  \
           let a := 2\n  \
           let (b, c) := (a + 1, a * 10)\n  \
           let mut d := b\n  \
           d := d + c\n  \
           if d > 20 then d else 0 - d",
        "23",
    );
    gives(
        "def main : Int :=\n  \
           let mut n := 0\n  \
           if n == 0 then\n    \
             n := 5\n  \
           if n == 0 then\n    \
             n := 9\n  \
           n",
        "5",
    );
}

#[test]
fn a_binding_keeps_the_value_from_before_an_assignment() {
    gives(
        "def main : (Int, Int) :=\n  \
           let mut a := 1\n  \
           let b := a\n  \
           a := a + 1\n  \
           (a, b)",
        "(2, 1)",
    );
    // The index is the one from before the value changed it.
    gives(
        "def main : (Vec Int 3, Nat) :=\n  \
           let mut xs := [0, 0, 0]\n  \
           let mut i := 0\n  \
           xs[i] :=\n    \
             i := 2\n    \
             7\n  \
           (xs, i)",
        "([7, 0, 0], 2)",
    );
    // What a match arm binds is from before the arm assigns.
    gives(
        "def main : (Int, Option Int) :=\n  \
           let mut o := Some 1\n  \
           let got := match o\n    \
             | Some k =>\n      \
               o := None\n      \
               k\n    \
             | None => 0\n  \
           (got, o)",
        "(1, None)",
    );
}

#[test]
fn loops() {
    gives(
        "def main : Nat :=\n  \
           let mut acc := 0\n  \
           for i in 0..5 do\n    \
             acc := acc + i\n  \
           acc",
        "10",
    );
    gives(
        "def main : Int :=\n  \
           let mut acc := 0\n  \
           let lo : Int := -2\n  \
           for i in lo..3 do\n    \
             acc := acc + i\n  \
           for i in 3..lo do\n    \
             acc := 100\n  \
           acc",
        "0",
    );
    gives(
        "def main : Nat :=\n  \
           let mut i := 0\n  \
           let mut steps := 0\n  \
           while i < 100 do\n    \
             i := i + 7\n    \
             steps := steps + 1\n  \
           steps",
        "15",
    );
    // The bound of a `for` is read once.
    gives(
        "def main : Nat :=\n  \
           let mut n := 3\n  \
           let mut count := 0\n  \
           for i in 0..n do\n    \
             n := 10\n    \
             count := count + 1\n  \
           count",
        "3",
    );
}

#[test]
fn vectors_records_and_tuples() {
    gives(
        "def f (xs : Vec Int ?) : (Int, Nat, Int) :=\n  \
           let p : Pt := {x := 1, y := 2}\n  \
           let ⟨n, v⟩ := xs\n  \
           (v[1] + p.y, n, (5, 6).1)\n\
         def main : (Int, Nat, Int) := f [10, 20, 30]",
        "(22, 3, 6)",
    );
    gives(
        "def main : (Pt, Vec (Vec Int 2) 2, Vec Pt 1) :=\n  \
           let mut p : Pt := {x := 1, y := 2}\n  \
           p.x := 9\n  \
           let mut grid := [[1, 2], [3, 4]]\n  \
           grid[1][0] := 7\n  \
           let mut ps := [p]\n  \
           ps[0].y := 0\n  \
           (p, grid, ps)",
        "({x := 9, y := 2}, [[1, 2], [7, 4]], [{x := 9, y := 0}])",
    );
    expr("Vec f64 2", "[1.0, 2.0] + [0.5, 0.25]", "[1.5, 2.25]");
    expr("Vec Int 2", "[7, 9] / [2, 3] - [1, 1] * [2, 2]", "[1, 1]");
    expr("Vec f64 2", "-[1.0, -2.0]", "[-1.0, 2.0]");
    faults(
        "def main : Vec Int 2 := [1, 2] / [1, 0]",
        Fault::DivideByZero,
    );
    faults(
        "def main : Vec Int 1 := -[-9223372036854775808]",
        Fault::Overflow,
    );
}

#[test]
fn an_update_does_not_reach_another_holder_of_the_vector() {
    gives(
        "def set (v : Vec Int 2) : Vec Int 2 :=\n  \
           let mut w := v\n  \
           w[0] := 9\n  \
           w[1] := 8\n  \
           w\n\
         def main : (Vec Int 2, Vec Int 2) :=\n  \
           let a := [1, 2]\n  \
           (a, set a)",
        "([1, 2], [9, 8])",
    );
}

#[test]
fn an_index_outside_the_vector_faults() {
    faults(
        "def at (v : Vec Int ?) (i : Nat) : Int := v[i]\n\
         def main : Int := at [1, 2] 2",
        Fault::Index { index: 2, len: 2 },
    );
    faults(
        "def put (v : Vec Int ?) (i : Nat) : Vec Int ? :=\n  \
           let mut w := v\n  \
           w[i] := 0\n  \
           w\n\
         def main : Vec Int ? := put [1] 18446744073709551615",
        Fault::Index {
            index: 18_446_744_073_709_551_615,
            len: 1,
        },
    );
}

#[test]
fn match_and_patterns() {
    gives(
        "def area (s : Shape) : f64 := match s | Dot => 0.0 | Circle r => r * r | Rect w h => w * h\n\
         def main : (f64, f64, f64) := (area Dot, area (Circle 2.0), area (Rect 2.0 3.0))",
        "(0.0, 4.0, 6.0)",
    );
    gives(
        "def name (n : Int) : Str := match n | 0 => \"zero\" | 1 => \"one\" | _ => \"many\"\n\
         def main : (Str, Str, Str) := (name 0, name 1, name 5)",
        "(\"zero\", \"one\", \"many\")",
    );
    gives(
        "def pred (n : Nat) : Nat := match n | 0 => 0 | k + 1 => k\n\
         def main : (Nat, Nat) := (pred 0, pred 5)",
        "(0, 4)",
    );
    gives(
        "def pick (o : Option (Int, Bool)) : Int := match o | Some (n, true) => n | Some (n, false) => 0 - n | None => 0\n\
         def main : (Int, Int, Int) := (pick (Some (3, true)), pick (Some (3, false)), pick None)",
        "(3, -3, 0)",
    );
}

#[test]
fn functions_recursion_and_function_values() {
    gives(
        "def fact (n : Nat) : Nat := if n == 0 then 1 else n * fact (n - 1)\n\
         def twice (f : Int -> Int) (x : Int) : Int := f (f x)\n\
         def inc (x : Int) : Int := x + 1\n\
         def seven : Int := 7\n\
         def main : (Nat, Int, Int, Int) :=\n  \
           let k := 10\n  \
           let add := fun x => x + k\n  \
           (fact 20, twice inc 0, twice add 1, seven)",
        "(2432902008176640000, 2, 21, 7)",
    );
    // A `fun` holds the value from when it was made.
    gives(
        "def main : Int :=\n  \
           let mut k := 1\n  \
           let f := fun x => x + k\n  \
           k := 100\n  \
           f 1",
        "2",
    );
    gives(
        "def length (l : L) : Nat := match l | Nil => 0 | Cons _ rest => 1 + length rest\n\
         def main : Nat := length (Cons 1 (Cons 2 (Cons 3 Nil)))",
        "3",
    );
}

#[test]
fn builtins() {
    expr("f64", "sum [1.0, 2.0, 3.5]", "6.5");
    expr("f64", "sum (zeros 4)", "0.0");
    expr("f64", "sum [0.0 / 0.0]", "NaN");
    expr("f64", "sum [-0.0]", "0.0");
    expr("Vec f64 ?", "zeros 2", "[0.0, 0.0]");
    expr("Vec Int 3", "map (fun x => x * 2) [1, 2, 3]", "[2, 4, 6]");
    expr("Vec f64 2", "map int_to_f64 [1, 2]", "[1.0, 2.0]");
    expr("Int", "fold (fun acc x => acc + x) 0 [1, 2, 3]", "6");
    expr("f64", "[1, 2, 3] |> map int_to_f64 |> sum", "6.0");
    gives(
        "def apply (f : Vec f64 ? -> f64) (v : Vec f64 ?) : f64 := f v\n\
         def main : f64 := apply sum [1.0, 2.0]",
        "3.0",
    );
    faults(
        "def main : Vec Int 2 := map (fun x => 1 / x) [1, 0]",
        Fault::DivideByZero,
    );
    faults(
        "def main : Vec f64 ? := zeros 18446744073709551615",
        Fault::Memory,
    );
}

/// `fill n v` is `n` of `v`, of any type, each its own value.
#[test]
fn fill_gives_as_many_of_a_value_as_asked() {
    gives("def main : Vec Nat ? := fill 3 7", "[7, 7, 7]");
    gives("def main : Vec (Int, Bool) ? := fill 0 (1, true)", "[]");
    gives(
        "def main : (Vec Nat ?, Nat) :=\n  let mut ix := fill 4 0\n  \
         for i in 0..4 do\n    ix[i] := i * i\n  (ix, ix.len)",
        "([0, 1, 4, 9], 4)",
    );
    // A row written does not change the other rows.
    gives(
        "def main : Vec (Vec f64 ?) ? :=\n  let mut m := fill 2 (zeros 2)\n  \
         let mut row := m[0]\n  row[1] := 1.5\n  m[0] := row\n  m",
        "[[0.0, 1.5], [0.0, 0.0]]",
    );
    faults(
        "def main : Nat :=\n  let ix := fill 2 5\n  ix[2]",
        Fault::Index { index: 2, len: 2 },
    );
    faults(
        "def main : Vec Bool ? := fill 18446744073709551615 true",
        Fault::Memory,
    );
    // Also of a value that has no size in the Rust.
    gives("def main : Vec () ? := fill 2 ()", "[(), ()]");
    faults(
        "def main : Nat :=\n  let u := fill 18446744073709551615 ()\n  u.len",
        Fault::Memory,
    );
}

#[test]
fn try_returns_the_failure() {
    let half = "def half (n : Int) : Option Int := if n % 2 == 0 then Some (n / 2) else None\n\
                def quarter (n : Int) : Option Int := Some ((half ((half n)?))? + 0)\n";
    gives(
        &format!("{half}def main : (Option Int, Option Int) := (quarter 8, quarter 6)"),
        "(Some 2, None)",
    );
    let parse = "def pos (n : Int) : Result Int Str := if n > 0 then Ok n else Err \"low\"\n\
                 def both (a : Int) (b : Int) : Result Int Str := Ok ((pos a)? + (pos b)?)\n";
    gives(
        &format!("{parse}def main : (Result Int Str, Result Int Str) := (both 1 2, both 1 0)"),
        "(Ok 3, Err \"low\")",
    );
}

#[test]
fn contracts_are_checked() {
    let div =
        "def div (a : Nat) (b : Nat) : Nat requires b != 0 ensures result * b <= a := a / b\n";
    gives(&format!("{div}def main : Nat := div 7 2"), "3");
    faults(
        &format!("{div}def main : Nat := div 7 0"),
        Fault::Requires("div".to_string()),
    );
    let wrong = "def up (a : Int) : Int ensures result > a := if a > 0 then a + 1 else a\n";
    gives(&format!("{wrong}def main : Int := up 1"), "2");
    faults(
        &format!("{wrong}def main : Int := up 0"),
        Fault::Ensures("up".to_string()),
    );
}

#[test]
fn calls_that_together_hold_too_many_registers_fault() {
    // Each call holds 4096 registers, so the registers run out long
    // before the calls do.
    let regs = 4096;
    assert!(MAX_STACK_REGISTERS / regs < MAX_CALL_DEPTH);
    let again = main_of(
        vec![Ty::Int; regs],
        vec![Op::Call(0, "main".to_string(), Vec::new()), Op::Ret(0)],
    );
    assert_eq!(by_hand(vec![again]), Err(Fault::Registers));
}

#[test]
fn deep_recursion_faults_at_the_limit() {
    let count = "def count (n : Nat) : Nat := if n == 0 then 0 else 1 + count (n - 1)\n";
    // `main` is one call, so this is the deepest that fits.
    let fits = MAX_CALL_DEPTH - 2;
    gives(
        &format!("{count}def main : Nat := count {fits}"),
        &fits.to_string(),
    );
    faults(
        &format!("{count}def main : Nat := count {}", fits + 1),
        Fault::Depth,
    );
    // Through a built-in, where each level is a run inside a run.
    let through = "def down (n : Nat) : Nat := if n == 0 then 0 else fold (fun acc x => acc + down x) 1 [n - 1]\n";
    gives(&format!("{through}def main : Nat := down 30000"), "30000");
    faults(
        &format!("{through}def main : Nat := down 60000"),
        Fault::Depth,
    );
}

/// Calls of functions on numbers run in machine code on x86-64 and arm64 Linux,
/// and the interpreter takes them up where machine code stops: these
/// stop it at each kind of place.
#[test]
fn calls_in_machine_code_are_taken_up_by_the_interpreter() {
    let both = |body: &str| run(&module(body));
    // Deeper than machine code goes in one run, with a fault at the
    // bottom or none.
    let deep = "def deep (n : Int) (big : Int) : Int := if n == 0 then big + 1 else 1 + deep (n - 1) big\n";
    for depth in [1, 2, 4095, 4096, 4097, 9000, 50_000] {
        let fine = format!("{deep}def main : Int := deep {depth} 0");
        assert_eq!(both(&fine), Ok((depth + 1).to_string()));
        let over = format!("{deep}def main : Int := deep {depth} 9223372036854775807");
        assert_eq!(both(&over), Err(Fault::Overflow));
    }
    // A fault on the way back, in a caller with calls above it.
    let back =
        "def back (n : Int) : Int := if n == 0 then 9223372036854775000 else 1 + back (n - 1)\n";
    assert_eq!(
        both(&format!("{back}def main : Int := back 807")),
        Ok(i64::MAX.to_string())
    );
    assert_eq!(
        both(&format!("{back}def main : Int := back 808")),
        Err(Fault::Overflow)
    );
    // A contract in a callee, which the interpreter checks.
    let half = "def half (n : Nat) : Nat requires n % 2 == 0 ensures result * 2 == n := n / 2\n\
                def halves (n : Nat) (k : Nat) : Nat := if k == 0 then n else halves (half n) (k - 1)\n";
    assert_eq!(
        both(&format!("{half}def main : Nat := halves 4096 12")),
        Ok("1".to_string())
    );
    assert_eq!(
        both(&format!("{half}def main : Nat := halves 4096 13")),
        Err(Fault::Requires("half".to_string()))
    );
    // Functions that call each other, each kind of number, and a caller
    // that holds a vector, which itself does not return in machine code.
    gives(
        "def even (n : Nat) : Bool := if n == 0 then true else odd (n - 1)\n\
         def odd (n : Nat) : Bool := if n == 0 then false else even (n - 1)\n\
         def mean (a : f64) (b : f64) : f64 := (a + b) / 2.0\n\
         def near (a : f32) (n : Nat) : f32 := if n == 0 then a else near (a * 0.5) (n - 1)\n\
         def fib (n : Int) : Int := if n < 2 then n else fib (n - 1) + fib (n - 2)\n\
         def three (xs : Vec Int 3) : Int := fib xs[0] + fib xs[1] + fib xs[2]\n\
         def main : (Bool, Bool, f64, f32, Int) :=\n  \
           (even 1001, odd 1001, mean 1.0 2.5, near 1.0 3, three [10, 15, 20])",
        "(false, true, 1.75, 0.125, 7430)",
    );
    // A NaN made in a callee is the interpreter's to make.
    gives(
        "def ratio (a : f64) (b : f64) : f64 := a / b\n\
         def main : (f64, Bool) :=\n  let r := ratio 0.0 0.0\n  (r, r == r)",
        "(NaN, false)",
    );
}

/// Elements are read and written in machine code, and the interpreter
/// takes up what machine code leaves: another holder, an index outside,
/// elements that are vectors.
#[test]
fn elements_in_machine_code() {
    gives(
        "def main : (Int, f64, Bool, Int, Nat) :=\n  \
           let mut a := [1, 2, 3]\n  \
           let mut x := zeros 3\n  \
           let mut b := [true, false, true]\n  \
           let kept := a\n  \
           let mut acc := 0\n  \
           for round in 0..100 do\n    \
             for i in 0..3 do\n      \
               a[i] := a[i] + 1\n      \
               x[i] := x[i] + 0.5\n      \
               b[i] := b[i] == false\n      \
               acc := acc + kept[i]\n  \
           (a[0] + a[2], x[1], b[1], acc, a.len + x.len)",
        "(204, 50.0, false, 600, 6)",
    );
    let fill = "def sevens (v : Vec Int ?) (n : Nat) : Vec Int ? :=\n  \
                  let mut w := v\n  \
                  for i in 0..n do\n    \
                    w[i] := 7\n  \
                  w\n";
    gives(
        &format!(
            "{fill}def main : (Vec Int ?, Vec Int ?) :=\n  let a := [1, 2, 3]\n  (a, sevens a 3)"
        ),
        "([1, 2, 3], [7, 7, 7])",
    );
    faults(
        &format!("{fill}def main : Vec Int ? := sevens [1, 2, 3] 4"),
        Fault::Index { index: 3, len: 3 },
    );
    gives(
        "def main : Int :=\n  \
           let mut m := [[1, 2], [3, 4]]\n  \
           let mut acc := 0\n  \
           for round in 0..50 do\n    \
             for i in 0..2 do\n      \
               m[i] := [m[i][1], m[i][0] + 1]\n      \
               acc := acc + m[i][0]\n  \
           acc",
        "1500",
    );
}

#[test]
fn a_tall_value_built_in_a_loop() {
    gives(
        "def length (l : L) : Nat :=\n  \
           let mut rest := l\n  \
           let mut n := 0\n  \
           let mut more := true\n  \
           while more do\n    \
             match rest\n      \
               | Nil =>\n        \
                 more := false\n      \
               | Cons _ next =>\n        \
                 n := n + 1\n        \
                 rest := next\n  \
           n\n\
         def main : Nat :=\n  \
           let mut l := Nil\n  \
           for i in 0..300000 do\n    \
             l := Cons 1 l\n  \
           length l",
        "300000",
    );
}

#[test]
fn the_entry_must_be_a_main_without_parameters() {
    let none = run(&module("def f : Int := 1"));
    assert_eq!(
        none,
        Err(Fault::Entry("the program has no `main`".to_string()))
    );
    let takes = run(&module("def main (x : Int) : Int := x"));
    assert_eq!(
        takes,
        Err(Fault::Entry("`main` takes parameters".to_string()))
    );
}

#[test]
fn faults_have_a_text() {
    let cases = [
        (
            Fault::Overflow,
            "the result of integer arithmetic does not fit",
        ),
        (Fault::DivideByZero, "division by zero"),
        (
            Fault::Index { index: -1, len: 2 },
            "index -1 is outside a vector of length 2",
        ),
        (Fault::Depth, "more than 100000 calls in progress"),
        (
            Fault::Registers,
            "the calls in progress hold more than 16777216 registers",
        ),
        (
            Fault::Requires("f".into()),
            "a `requires` of `f` does not hold",
        ),
        (
            Fault::Ensures("f".into()),
            "an `ensures` of `f` does not hold",
        ),
        (Fault::Memory, "a vector is too large to allocate"),
        (Fault::Entry("no".into()), "no"),
        (Fault::Internal("odd".into()), "internal: odd"),
    ];
    for (fault, text) in cases {
        assert_eq!(fault.to_string(), text);
        let _: &dyn std::error::Error = &fault;
    }
}

// Modules built by hand: ones the lowering never gives.

fn main_of(regs: Vec<Ty>, body: Vec<Op>) -> Func {
    Func {
        name: "main".to_string(),
        total: false,
        tool: false,
        export: false,
        effects: ruchy::effect::Effects::PURE,
        params: Vec::new(),
        regs,
        ret: Ty::Int,
        body,
        requires: Vec::new(),
        result: None,
        ensures: Vec::new(),
    }
}

fn by_hand(fns: Vec<Func>) -> Result<String, Fault> {
    run(&Module {
        types: BTreeMap::new(),
        fns,
    })
}

/// The internal fault of a `main` with these registers and this body.
#[track_caller]
fn internal(regs: usize, body: Vec<Op>) -> String {
    match by_hand(vec![main_of(vec![Ty::Int; regs], body)]) {
        Err(Fault::Internal(msg)) => msg,
        other => panic!("{other:?}"),
    }
}

fn int(r: u32, n: i64) -> Op {
    Op::Const(r, Const::Int(n))
}

#[test]
fn a_module_that_does_not_verify_or_compile_is_refused() {
    assert_eq!(
        internal(1, vec![Op::Ret(0)]),
        "main: register 0 is read before it is written"
    );
    assert_eq!(
        internal(1, vec![Op::Prim(0, "nope".into(), vec![]), Op::Ret(0)]),
        "main: no built-in `nope`"
    );
    assert_eq!(
        internal(1, vec![Op::PrimRef(0, "nope".into()), Op::Ret(0)]),
        "main: no built-in `nope`"
    );
    let mut f = main_of(vec![Ty::Int, Ty::Bool], vec![int(0, 1), Op::Ret(0)]);
    f.ensures = vec![Cond {
        ops: vec![Op::Const(1, Const::Bool(true))],
        holds: 1,
    }];
    assert_eq!(
        by_hand(vec![f]),
        Err(Fault::Internal(
            "main: `ensures` without a result register".to_string()
        ))
    );
}

#[test]
fn operands_of_the_wrong_kind_are_internal_faults() {
    let s = |r| Op::Const(r, Const::Str("s".into()));
    let b = |r| Op::Const(r, Const::Bool(true));
    let f = |r| Op::Const(r, Const::F64(1.0));
    let list = |r, of: Vec<u32>| Op::List(r, of);
    let cases: Vec<(Vec<Op>, &str)> = vec![
        (
            vec![int(0, 1), s(1), Op::Bin(2, BinOp::Add, 0, 1)],
            "arithmetic on values that are not two numbers of one type",
        ),
        (
            vec![int(0, 1), int(1, 1), Op::Bin(2, BinOp::And, 0, 1)],
            "`and` and `or` are not operations",
        ),
        (
            vec![int(0, 1), s(1), Op::Bin(2, BinOp::Lt, 0, 1)],
            "an order on values that are not two numbers of one type",
        ),
        (
            vec![int(0, 1), s(1), Op::Bin(2, BinOp::Eq, 0, 1)],
            "`==` on values without it",
        ),
        (
            vec![int(0, 1), s(1), Op::Bin(2, BinOp::Ne, 0, 1)],
            "`==` on values without it",
        ),
        (
            vec![
                int(0, 1),
                list(1, vec![0]),
                list(2, vec![0, 0]),
                Op::Bin(2, BinOp::Add, 1, 2),
            ],
            "arithmetic on vectors of two lengths",
        ),
        (
            vec![s(0), Op::Un(2, UnOp::Neg, 0)],
            "`-` on a value that is not an Int or a float",
        ),
        (
            vec![int(0, 1), Op::Un(2, UnOp::Not, 0)],
            "`!` on a value that is not a Bool",
        ),
        (
            vec![int(0, 1), Op::Get(2, 0, 0)],
            "a value that is not a tuple, a record or a vector",
        ),
        (
            vec![int(0, 1), list(1, vec![0]), Op::Get(2, 1, 5)],
            "a part the value does not have",
        ),
        (
            vec![int(0, 1), Op::IsVariant(2, 0, 0)],
            "a value that is not a variant",
        ),
        (
            vec![
                int(0, 1),
                Op::Variant(1, 0, vec![0]),
                Op::Payload(2, 1, 1, 0),
            ],
            "a value that is not the variant read",
        ),
        (
            vec![
                int(0, 1),
                Op::Variant(1, 0, vec![0]),
                Op::Payload(2, 1, 0, 3),
            ],
            "a part the value does not have",
        ),
        (
            vec![int(0, 1), list(1, vec![0]), s(3), Op::Index(2, 1, 3)],
            "an index that is not a Nat or an Int",
        ),
        (
            vec![int(0, 1), Op::SetField(2, 0, 0, 0)],
            "a value that is not a tuple, a record or a vector",
        ),
        (
            vec![int(0, 1), list(1, vec![0]), Op::SetField(2, 1, 4, 0)],
            "a part the value does not have",
        ),
        (
            vec![int(0, 1), Op::CallReg(2, 0, vec![])],
            "a call of a value that is not a function",
        ),
        (
            vec![int(0, 1), Op::If(0, vec![], vec![]), Op::Move(2, 0)],
            "main: register 0, an `if` condition, is not a Bool",
        ),
        (
            vec![s(0), s(1), Op::For(3, 0, 1, vec![]), Op::Move(2, 0)],
            "an order on values that are not two numbers of one type",
        ),
        (
            vec![
                f(0),
                f(1),
                Op::Bin(1, BinOp::Add, 0, 1),
                Op::For(3, 0, 1, vec![]),
                Op::Move(2, 0),
            ],
            "a counter that is not a Nat or an Int",
        ),
        (
            vec![int(0, 1), Op::Prim(2, "sum".into(), vec![])],
            "a built-in with the wrong number of arguments",
        ),
        (
            vec![s(0), Op::Prim(2, "int_to_f64".into(), vec![0])],
            "`int_to_f64` of a value that is not an Int",
        ),
        (
            vec![s(0), Op::Prim(2, "zeros".into(), vec![0])],
            "`zeros` of a value that is not a Nat",
        ),
        (
            vec![s(0), Op::Prim(2, "fill".into(), vec![0, 0])],
            "`fill` of a count that is not a Nat",
        ),
        (
            vec![s(0), Op::Prim(2, "sum".into(), vec![0])],
            "a value that is not a tuple, a record or a vector",
        ),
        (
            vec![
                int(0, 1),
                list(1, vec![0]),
                Op::Prim(2, "sum".into(), vec![1]),
            ],
            "arithmetic on values that are not two numbers of one type",
        ),
        (
            vec![
                int(0, 1),
                list(1, vec![0]),
                Op::Prim(2, "map".into(), vec![0, 1]),
            ],
            "a call of a value that is not a function",
        ),
        (
            vec![
                int(0, 1),
                list(1, vec![0]),
                Op::PrimRef(3, "fold".into()),
                Op::Prim(2, "map".into(), vec![3, 1]),
            ],
            "a built-in with the wrong number of arguments",
        ),
        (
            vec![b(0), Op::Bin(2, BinOp::Rem, 0, 0)],
            "arithmetic on values that are not two numbers of one type",
        ),
    ];
    for (mut body, want) in cases {
        body.push(Op::Ret(2));
        assert_eq!(internal(4, body), want);
    }
}

#[test]
fn a_call_with_the_wrong_number_of_arguments_through_a_value() {
    let mut two = main_of(vec![Ty::Int; 2], vec![Op::Ret(0)]);
    two.name = "two".to_string();
    two.params = vec![0, 1];
    let main = main_of(
        vec![Ty::Int; 3],
        vec![
            int(0, 1),
            Op::FnRef(1, "two".into()),
            Op::CallReg(2, 1, vec![0]),
            Op::Ret(2),
        ],
    );
    assert_eq!(
        by_hand(vec![two, main]),
        Err(Fault::Internal(
            "a call with the wrong number of arguments".to_string()
        ))
    );
}

#[test]
fn a_contract_that_is_not_a_bool_is_an_internal_fault() {
    let mut f = main_of(vec![Ty::Int; 2], vec![int(0, 1), Op::Ret(0)]);
    f.requires = vec![Cond {
        ops: vec![int(1, 1)],
        holds: 1,
    }];
    assert_eq!(
        by_hand(vec![f]),
        Err(Fault::Internal(
            "main: a contract does not leave a Bool".to_string()
        ))
    );
}

#[test]
fn a_hand_made_module_runs() {
    // `loop` left by `break`, a `for` over `Int`, and a built-in called
    // through a value.
    let body = vec![
        int(0, 0),
        int(1, 3),
        Op::For(2, 0, 1, vec![Op::Bin(0, BinOp::Add, 0, 2)]),
        Op::Loop(vec![Op::Break(0)]),
        Op::PrimRef(3, "int_to_f64".into()),
        Op::CallReg(4, 3, vec![0]),
        Op::Ret(0),
    ];
    assert_eq!(
        by_hand(vec![main_of(vec![Ty::Int; 5], body)]),
        Ok("3".into())
    );
}

#[test]
fn f32_arithmetic_rounds_to_f32() {
    // A literal takes the type asked for.
    expr("f32", "1.5", "1.5");
    expr("f32", "0.1 + 0.2", "0.3");
    expr("f64", "0.1 + 0.2", "0.30000000000000004");
    expr("f32", "1.0 / 3.0", "0.33333334");
    expr("f32", "-(2.5 * 2.0) - 1.0", "-6.0");
    expr("f32", "7.5 % 2.0", "1.5");
    expr("Bool", "f64_to_f32 0.1 < f64_to_f32 0.2", "true");
    expr("Bool", "f64_to_f32 0.5 == 0.5", "true");
    // The literal is the nearest f64 rounded to f32: not 0.1 itself.
    expr("f64", "f32_to_f64 0.1", "0.10000000149011612");
    expr("f32", "f64_to_f32 1e300", "inf");
    expr("f32", "f64_to_f32 (-1e300)", "-inf");
    expr("f32", "f64_to_f32 1e-300", "0.0");
    expr("Vec f32 2", "[1.5, 2.5] + [0.25, 0.25]", "[1.75, 2.75]");
    expr(
        "Vec f32 ?",
        "map (fun x => x * 2.0) [f64_to_f32 1.5]",
        "[3.0]",
    );
    gives(
        "def half (x : f32) : f32 := x / 2.0\ndef main : (f32, f64) := (half 3.0, 3.0 / 2.0)",
        "(1.5, 1.5)",
    );
}

#[test]
fn an_f32_nan_is_the_canonical_one_and_equals_nothing() {
    expr(
        "Bool",
        "f64_to_f32 (0.0 / 0.0) == f64_to_f32 (0.0 / 0.0)",
        "false",
    );
    expr("f32", "f64_to_f32 (0.0 / 0.0)", "NaN");
    expr("f32", "(f64_to_f32 0.0) / 0.0", "NaN");
    expr("f32", "-(f64_to_f32 (0.0 / 0.0))", "NaN");
    expr("f64", "f32_to_f64 (f64_to_f32 (0.0 / 0.0))", "NaN");
    expr("Bool", "f64_to_f32 (0.0 / 0.0) < 1.0", "false");
}

#[test]
fn f32_operands_of_the_wrong_kind_are_internal_faults() {
    for (prim, want) in [
        ("f64_to_f32", "`f64_to_f32` of a value that is not an f64"),
        ("f32_to_f64", "`f32_to_f64` of a value that is not an f32"),
    ] {
        let body = vec![int(0, 1), Op::Prim(2, prim.into(), vec![0]), Op::Ret(2)];
        assert_eq!(internal(4, body), want);
    }
    // An f32 and an f64 are not two numbers of one type.
    let body = vec![
        Op::Const(0, Const::F32(1.0)),
        Op::Const(1, Const::F64(1.0)),
        Op::Bin(2, BinOp::Add, 0, 1),
        Op::Ret(2),
    ];
    assert_eq!(
        internal(4, body),
        "arithmetic on values that are not two numbers of one type"
    );
    let body = vec![
        Op::Const(0, Const::F32(1.0)),
        Op::Const(1, Const::F64(1.0)),
        Op::Bin(2, BinOp::Lt, 0, 1),
        Op::Ret(2),
    ];
    assert_eq!(
        internal(4, body),
        "an order on values that are not two numbers of one type"
    );
}

#[test]
fn io_builtins_read_write_and_print() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let path = dir.join("run-io.txt");
    let path = path.to_str().expect("a UTF-8 path");
    let _ = std::fs::remove_file(path);
    let io = format!(
        "def copy (a : Str) : Result Str IoError :=\n  \
           let n := (write_file a \"two\\nlines\")?\n  \
           read_file a\n\
         def main : Result Str IoError :=\n  \
           match read_file \"{path}\" | Ok s => Ok s | Err NotFound => copy \"{path}\" | Err e => Err e"
    );
    // The file is not there, and then it is.
    gives(&io, "Ok \"two\\nlines\"");
    gives(&io, "Ok \"two\\nlines\"");

    // Each way a file can refuse is the same `IoError` on each engine:
    // bytes that are no text, a directory that is not there, and a
    // directory where a file is asked for.
    let bytes = dir.join("run-io-bytes.bin");
    std::fs::write(&bytes, [0xff, 0xfe, 0x00]).unwrap();
    let bytes = bytes.to_str().expect("a UTF-8 path");
    let dir = dir.to_str().expect("a UTF-8 path");
    let read = |path: &str| format!("def main : Result Str IoError := read_file \"{path}\"");
    let secret =
        |path: &str| format!("def main : Result (secret Str) IoError := secret_file \"{path}\"");
    let write =
        |path: &str| format!("def main : Result Nat IoError := write_file \"{path}\" \"abc\"");
    gives(&read(bytes), "Err NotText");
    gives(&secret(bytes), "Err NotText");
    gives(&read(dir), "Err IoFailed");
    gives(&write(dir), "Err IoFailed");
    gives(
        &write(&format!("{dir}/no-such-directory/file")),
        "Err NotFound",
    );
    gives(&write(&format!("{dir}/run-io-three.txt")), "Ok 3");

    let mut out = Vec::new();
    let said = module(
        "def say (a : Str) (b : Str) : Result Nat IoError := Ok ((print a)? + (print b)?)\n\
         def main : Result Nat IoError := say \"hi\" \"there\"",
    );
    assert_eq!(ruchy::vm::run_to(&said, &mut out), Ok("Ok 9".to_string()));
    assert_eq!(out, b"hi\nthere\n");
    // `print` handed to `map` as a value.
    let mapped = module("def main : Result Nat IoError := (map print [\"a\", \"bc\"])[1]");
    let mut out = Vec::new();
    assert_eq!(ruchy::vm::run_to(&mapped, &mut out), Ok("Ok 3".to_string()));
    assert_eq!(out, b"a\nbc\n");
}

/// Every arithmetic operation and comparison on the values at the edges
/// of each number type: the engines and the Rust agree.
const FAULTED_AT_THE_EDGES: usize = 83;

#[test]
fn the_engines_agree_at_the_edges_of_the_number_types() {
    let ops = ["+", "-", "*", "/", "%", "==", "!=", "<", "<=", ">", ">="];
    let ints = [
        "0",
        "1",
        "0 - 1",
        "7",
        "0 - 7",
        "9223372036854775807",
        "0 - 9223372036854775807 - 1",
    ];
    let nats = ["0", "1", "7", "4294967296", "18446744073709551615"];
    let floats = [
        "0.0",
        "0.0 * (0.0 - 1.0)",
        "1.5",
        "0.0 - 2.25",
        "1.0 / 0.0",
        "0.0 - 1.0 / 0.0",
        "0.0 / 0.0",
        "0.1",
    ];
    let (mut ran, mut faults, mut fines) = (0, Vec::new(), Vec::new());
    for (ty, values) in [
        ("Int", &ints[..]),
        ("Nat", &nats[..]),
        ("f64", &floats[..]),
        ("f32", &floats[..]),
    ] {
        for (i, op) in ops.iter().enumerate() {
            let ret = if i < 5 { ty } else { "Bool" };
            let f = format!("def f (a : {ty}) (b : {ty}) : {ret} := a {op} b\n");
            // A fault ends a run, so each pair is a program of its own.
            let mut fine = Vec::new();
            for a in values {
                for b in values {
                    let alone = module(&format!("{f}def main : {ret} := f ({a}) ({b})"));
                    match run(&alone) {
                        Ok(_) => fine.push(format!("f ({a}) ({b})")),
                        Err(_) => faults.push(alone),
                    }
                    ran += 1;
                }
            }
            let (n, all) = (fine.len(), fine.join(", "));
            let all = module(&format!("{f}def main : Vec {ret} {n} := [{all}]"));
            assert!(run(&all).is_ok());
            fines.push(all);
        }
    }
    assert_eq!(ran, 11 * (49 + 25 + 64 + 64));
    assert_eq!(faults.len(), FAULTED_AT_THE_EDGES);
    each_as_rust(&faults);
    each_as_rust(&fines);
}

/// The Rust replaces no NaN by the one the interpreter keeps, and shows
/// the same: a NaN negated, used again, converted both ways, summed,
/// compared and stored.
#[test]
fn a_nan_of_any_sign_is_the_same_in_the_rust() {
    gives(
        "type Pair := { at : f64, by : f32 }\n\
         def main : (f64, f64, f32, f64, f64, Bool, Bool, Vec f64 2, f32, Option f64, Option f64, Option f32, Pair, Option (f64, f64)) :=\n  \
           let n := 0.0 / 0.0\n  \
           let m := -n\n  \
           let s := f64_to_f32 m\n  \
           (m, m + 1.0, s, f32_to_f64 s, sum [1.0, m], m == m, m < n, [m, n] * [0.0, 1.0], -s - s, Some n, Some m, Some (-s), { at := m, by := s }, Some (n, m))",
        "(NaN, NaN, NaN, NaN, NaN, false, false, [NaN, NaN], NaN, Some NaN, Some NaN, Some NaN, {at := NaN, by := NaN}, Some (NaN, NaN))",
    );
}

/// A built-in may give a NaN with its sign set, and a text may hold any
/// byte: the Rust writes them as the interpreter does.
#[test]
fn what_is_printed_does_not_tell_the_bits_of_a_nan_and_hides_no_byte() {
    gives(
        "def main : (Option f64, Option f32, Option f64, Option f64, Option f64) :=\n  \
           let n := 0.0 / 0.0\n  \
           let inf := 1.0 / 0.0\n  \
           (Some (copysign_f64 n (-1.0)), Some (copysign_f32 (f64_to_f32 n) (-1.0)), Some (lerp_f64 inf inf 0.0), Some (floor_f64 (inf - inf)), Some (copysign_f64 0.0 (-1.0)))",
        "(Some NaN, Some NaN, Some NaN, Some NaN, Some (-0.0))",
    );
    gives(
        "def main : (Str, Str) := (\"\\0a\u{1}\u{1f} \u{7f}\u{80}\", \"\\n\\t\\r\\\"\\\\\")",
        "(\"\\u{0}a\\u{1}\\u{1f} \\u{7f}\u{80}\", \"\\n\\t\\r\\\"\\\\\")",
    );
}

/// `copysign` takes every NaN as positive. The sign a machine gives a NaN
/// it makes differs between x86-64 and arm64, and `rustc` may choose
/// another. Each term is a power of two, so the sum names the wrong ones.
#[test]
fn copysign_takes_a_nan_as_positive() {
    gives(include_str!("../data/copysign_nan.ruchy"), "255.0");
}

/// `fma_f32` rounds once, also where the result is subnormal or an `f64` sum
/// lies half way between two `f32`.
#[test]
fn fma_rounds_once() {
    gives(include_str!("../data/fma_f32.ruchy"), "0.0");
}

#[test]
fn rust_writes_each_use_of_a_type_and_each_kind_of_function_value() {
    // One declared type with two sets of arguments, a built-in and a
    // declared function as values, a function that holds values, a
    // vector of vectors changed in place, and arithmetic on vectors.
    gives(
        "def twice (x : Int) : Int := x * 2\n\
         def main : (Option Int, Option (Vec f64 2), Vec Int 2, Vec (Vec Int 2) 2, Vec f64 2, Vec f64 2) :=\n  \
           let k := 10\n  \
           let add := fun x => x + k\n  \
           let mut grid := [[1, 2], [3, 4]]\n  \
           grid[1] := map add (map twice grid[0])\n  \
           let halves := map int_to_f64 [1, 2]\n  \
           (Some (fold (fun a b => a + b) 0 grid[1]), Some (halves + halves), map twice [1, 2], grid, -halves, halves * halves)",
        "(Some 26, Some [2.0, 4.0], [2, 4], [[1, 2], [12, 14]], [-1.0, -2.0], [1.0, 4.0])",
    );
    // A fault inside a function given to `map` ends the program as Rust
    // too, and what was printed before it is kept.
    faults(
        "def main : Result (Vec Int 2) IoError :=\n  \
           let n := (print \"before\")?\n  \
           Ok (map (fun x => 10 / x) [1, 0])",
        Fault::DivideByZero,
    );
}

/// Numbers for the generated programs. A seed gives the same programs
/// each time.
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }

    fn pick<'a>(&mut self, of: &[&'a str]) -> &'a str {
        of[self.below(of.len() as u64) as usize]
    }
}

/// Writes programs over the number types, a vector, loops, branches and
/// a call. The names in scope are held here.
struct Writer {
    dice: Dice,
    ints: Vec<String>,
    nats: Vec<String>,
    /// The helper that can be called, when one is in scope.
    helper: Option<String>,
    /// Whether `v` and `x` are in scope: they are not in the helper.
    vector: bool,
}

const GENERATED: &str = "(Int, Int, Nat, f64, Vec Int 4)";

impl Writer {
    fn name(&mut self, ints: bool) -> String {
        let names = if ints { &self.ints } else { &self.nats };
        names[self.dice.below(names.len() as u64) as usize].clone()
    }

    fn int(&mut self, depth: u32) -> String {
        let kinds = if depth == 0 { 3 } else { 11 };
        match self.dice.below(kinds) {
            0 => self
                .dice
                .pick(&["1", "1", "2", "3", "7", "100", "(0 - 5)", "0"])
                .to_string(),
            1 | 2 => self.name(true),
            3..=5 => {
                let op = self.dice.pick(&["+", "-", "*"]);
                format!("({} {op} {})", self.int(depth - 1), self.int(depth - 1))
            }
            6 => {
                let op = self.dice.pick(&["/", "%"]);
                format!("({} {op} {})", self.int(depth - 1), self.int(depth - 1))
            }
            7 => format!(
                "(if {} then {} else {})",
                self.bool(depth - 1),
                self.int(depth - 1),
                self.int(depth - 1)
            ),
            8 if self.vector => format!("v[{}]", self.index(depth - 1)),
            9 if self.helper.is_some() => {
                let helper = self.helper.clone().unwrap_or_default();
                format!("({helper} {} {})", self.int(depth - 1), self.nat(depth - 1))
            }
            _ => format!("(0 - {})", self.int(depth - 1)),
        }
    }

    fn nat(&mut self, depth: u32) -> String {
        let kinds = if depth == 0 { 2 } else { 13 };
        match self.dice.below(kinds) {
            0 => self.dice.pick(&["0", "1", "2", "3", "5"]).to_string(),
            1 => self.name(false),
            2..=5 => format!("({} % 4)", self.nat(depth - 1)),
            6..=8 => format!("({} + {})", self.nat(depth - 1), self.nat(depth - 1)),
            9..=11 => format!("({} * {})", self.nat(depth - 1), self.nat(depth - 1)),
            _ => format!("({} - {})", self.nat(depth - 1), self.nat(depth - 1)),
        }
    }

    /// An index into `v`: inside it at least three times in four.
    fn index(&mut self, depth: u32) -> String {
        let nat = self.nat(depth);
        if self.dice.below(4) == 0 {
            nat
        } else {
            format!("({nat} % 4)")
        }
    }

    fn float(&mut self, depth: u32) -> String {
        let kinds = if depth == 0 { 2 } else { 6 };
        match self.dice.below(kinds) {
            0 => self.dice.pick(&["0.0", "1.5", "0.1", "2.25"]).to_string(),
            1 if self.vector => "x".to_string(),
            1 => "0.5".to_string(),
            2..=4 => {
                let op = self.dice.pick(&["+", "-", "*", "/"]);
                format!("({} {op} {})", self.float(depth - 1), self.float(depth - 1))
            }
            _ => format!(
                "(if {} then {} else {})",
                self.bool(depth - 1),
                self.float(depth - 1),
                self.float(depth - 1)
            ),
        }
    }

    fn bool(&mut self, depth: u32) -> String {
        let op = self.dice.pick(&["==", "!=", "<", "<=", ">", ">="]);
        match self.dice.below(if depth == 0 { 2 } else { 5 }) {
            0 => format!("{} {op} {}", self.int(depth), self.int(depth)),
            1 => format!("{} {op} {}", self.nat(depth), self.nat(depth)),
            2 => format!("{} {op} {}", self.float(depth - 1), self.float(depth - 1)),
            3 => format!("({} && {})", self.bool(depth - 1), self.bool(depth - 1)),
            _ => format!("({} || {})", self.bool(depth - 1), self.bool(depth - 1)),
        }
    }

    /// Statements of one block, indented by how deep the block is. A
    /// loop or a branch holds a block of its own.
    fn statements(&mut self, count: u64, nest: u32, out: &mut String) {
        let pad = "  ".repeat(nest as usize + 1);
        for _ in 0..count {
            match self.dice.below(if nest < 2 { 8 } else { 5 }) {
                0 => out.push_str(&format!("{pad}a := {}\n", self.int(3))),
                1 => out.push_str(&format!("{pad}b := {}\n", self.int(2))),
                2 => out.push_str(&format!("{pad}n := {}\n", self.nat(2))),
                3 => out.push_str(&format!("{pad}x := {}\n", self.float(3))),
                4 => out.push_str(&format!("{pad}v[{}] := {}\n", self.index(2), self.int(2))),
                5 | 6 => {
                    out.push_str(&format!("{pad}if {} then\n", self.bool(2)));
                    let count = 1 + self.dice.below(2);
                    self.statements(count, nest + 1, out);
                }
                _ => {
                    let index = format!("i{nest}");
                    let times = self.dice.below(5);
                    out.push_str(&format!("{pad}for {index} in 0..{times} do\n"));
                    self.nats.push(index);
                    let count = 1 + self.dice.below(3);
                    self.statements(count, nest + 1, out);
                    self.nats.pop();
                }
            }
        }
    }

    /// A helper `h{k}` and a function `g{k}` that gives [`GENERATED`].
    fn program(&mut self, k: usize) -> String {
        (self.ints, self.nats) = (vec!["p".to_string()], vec!["q".to_string()]);
        (self.helper, self.vector) = (None, false);
        let mut out = format!("def h{k} (p : Int) (q : Nat) : Int := {}\n", self.int(3));
        (self.ints, self.nats) = (
            vec!["a".to_string(), "b".to_string()],
            vec!["n".to_string()],
        );
        (self.helper, self.vector) = (Some(format!("h{k}")), true);
        out.push_str(&format!("def g{k} : {GENERATED} :=\n"));
        let start = self.dice.pick(&["0", "1", "0 - 3", "9223372036854775806"]);
        out.push_str(&format!(
            "  let mut a : Int := {start}\n  let mut b : Int := 2\n"
        ));
        let start = self.dice.pick(&["0", "1", "6"]);
        out.push_str(&format!("  let mut n : Nat := {start}\n"));
        out.push_str("  let mut x : f64 := 0.5\n  let mut v : Vec Int 4 := [1, 0 - 2, 3, 0]\n");
        let count = 2 + self.dice.below(6);
        self.statements(count, 0, &mut out);
        out.push_str("  (a, b, n, x, v)\n");
        out
    }
}

/// How many of the generated programs fault, by the seed and the count
/// that the test uses when the environment gives no other.
const GENERATED_PROGRAMS: usize = 300;
const GENERATED_FAULTS: usize = 122;
/// As many of the faulting programs are built as Rust, each alone.
const FAULTS_AS_RUST: usize = 30;

/// Programs written by a generator: the engines agree on each, and the
/// Rust agrees on each that gives a value and on the first of those
/// that fault. `RUCHY_GENERATED` and `RUCHY_SEED` give another count
/// and another seed, to look further.
#[test]
fn the_engines_and_the_rust_agree_on_generated_programs() {
    let given = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<u64>().ok());
    let count = given("RUCHY_GENERATED").map_or(GENERATED_PROGRAMS, |n| n as usize);
    let seed = given("RUCHY_SEED").unwrap_or(0x9E37_79B9_7F4A_7C15);
    let mut writer = Writer {
        dice: Dice(seed | 1),
        ints: Vec::new(),
        nats: Vec::new(),
        helper: None,
        vector: false,
    };
    let (mut fine, mut faulted, mut groups) = (Vec::new(), 0, Vec::new());
    for k in 0..count {
        let defs = writer.program(k);
        let alone = module(&format!("{defs}def main : {GENERATED} := g{k}"));
        // `as_rust` passes over a program the emitter refuses and a
        // fault the Rust does not keep. No generated program is either.
        assert!(ruchy::rust::emit(&alone, "program").is_ok(), "{defs}");
        match run(&alone) {
            Ok(_) => fine.push((k, defs)),
            Err(fault) => {
                let kept = !matches!(fault, Fault::Internal(_));
                assert!(kept, "{fault}\n{defs}");
                if faulted < FAULTS_AS_RUST {
                    groups.push(alone);
                }
                faulted += 1;
            }
        }
    }
    for group in fine.chunks(25) {
        let defs: String = group.iter().map(|(_, defs)| defs.as_str()).collect();
        let calls: Vec<String> = group.iter().map(|(k, _)| format!("g{k}")).collect();
        let (n, calls) = (calls.len(), calls.join(", "));
        let all = module(&format!(
            "{defs}def main : Vec {GENERATED} {n} := [{calls}]"
        ));
        assert!(ruchy::rust::emit(&all, "program").is_ok(), "{defs}");
        assert!(run(&all).is_ok(), "{defs}");
        groups.push(all);
    }
    each_as_rust(&groups);
    if count == GENERATED_PROGRAMS && given("RUCHY_SEED").is_none() {
        assert_eq!(faulted, GENERATED_FAULTS);
    }
}

/// The Rust holds a vector as one slice for a loop that writes its
/// elements. Another name for the same vector keeps the old elements,
/// a loop of no turns changes nothing, a vector also used whole in the
/// loop is right, and an index outside faults as in the interpreter.
#[test]
fn a_vector_held_for_a_loop_is_the_same_in_the_rust() {
    gives(
        "def main : (f64, f64, f64, f64, f64) :=\n  \
           let mut a := zeros 4\n  \
           let b := a\n  \
           for i in 0..4 do\n    \
             a[i] := a[i] + 1.5\n  \
           let c := a\n  \
           for i in 0..0 do\n    \
             a[i] := 9.0\n  \
           let mut s := 0.0\n  \
           for r in 0..3 do\n    \
             for i in 1..3 do\n      \
               a[i] := a[i - 1] + a[i + 1]\n    \
             let d := a\n    \
             s := s + d[1]\n  \
           (a[3], b[3], c[1], a[2], s)",
        "(1.5, 0.0, 1.5, 10.5, 18.0)",
    );
    faults(
        "def main : f64 :=\n  let mut a := zeros 4\n  for i in 0..5 do\n    a[i] := 1.0\n  a[0]",
        Fault::Index { index: 4, len: 4 },
    );
    faults(
        "def main : f64 :=\n  let mut a := zeros 4\n  let mut s := 0.0\n  for i in 0..4 do\n    \
         a[i] := 1.0\n    s := s + a[i + 1]\n  s",
        Fault::Index { index: 4, len: 4 },
    );
}

/// A token read from a file is a secret, and all a program learns of
/// it is whether it is a given text.
#[test]
fn a_secret_file_is_matched_and_never_shown() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let path = dir.join("run-secret.txt");
    let path = path.to_str().expect("a UTF-8 path");
    let asks = format!(
        "def says (k : secret Str) (given : Str) : Str :=\n  \
           if secret.matches k given then \"yes\" else \"no\"\n\
         def main : Result Str IoError :=\n  \
           let k := (secret_file \"{path}\")?\n  \
           Ok (says k \"abc\")"
    );
    let shows = format!("def main : Result (secret Str) IoError := secret_file \"{path}\"");
    let _ = std::fs::remove_file(path);
    gives(&asks, "Err NotFound");
    gives(&shows, "Err NotFound");
    for (token, want) in [
        ("abc", "yes"),
        ("abd", "no"),
        ("ab", "no"),
        ("abcd", "no"),
        ("", "no"),
    ] {
        std::fs::write(path, token).unwrap();
        gives(&asks, &format!("Ok \"{want}\""));
        gives(&shows, "Ok <secret>");
    }
    // A variable of the environment is read the same way.
    let asks = |name: &str, value: &str| {
        format!(
            "def main : Result Bool IoError :=\n  \
               let k := (secret_env \"{name}\")?\n  Ok (secret.matches k \"{value}\")"
        )
    };
    gives(&asks("RUCHY_TEST_NO_SUCH_VARIABLE", ""), "Err NotFound");
    gives(&asks("", ""), "Err NotFound");
    gives(&asks("A=B", ""), "Err NotFound");
    // Cargo gives its tests this one.
    gives(&asks("CARGO_PKG_NAME", "ruchy"), "Ok true");
    for other in ["", "ruch", "ruchy ", "Ruchy"] {
        gives(&asks("CARGO_PKG_NAME", other), "Ok false");
    }
    gives(
        "def main : Result (secret Str) IoError := secret_env \"PATH\"",
        "Ok <secret>",
    );
    // What is not secret may stand where a secret is asked for.
    gives(
        "def main : (Bool, Bool) := (secret.matches \"a\" \"a\", secret.matches \"a\" \"b\")",
        "(true, false)",
    );
}
