//! The planted tests of R10: programs that do fault. Each is reported,
//! with the place named, and the place is never said to be proven.
//!
//! The language has no shift, so there is no oversized shift to plant.

use ruchy::cli::{run, FAULTED, OK, REJECTED};
use std::path::PathBuf;
use std::process::Command;

/// A file holding `src`, in a directory of this test run.
fn file(name: &str, src: &str) -> String {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let path = dir.join(format!("planted-{name}.ruchy"));
    std::fs::write(&path, src).unwrap_or_else(|e| panic!("{e}"));
    path.to_string_lossy().into_owned()
}

/// The exit status, standard output and standard error of a command.
fn ruchy(args: &[&str]) -> (u8, String, String) {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let status = run(&args, &mut out, &mut err);
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap_or_default();
    (status, text(out), text(err))
}

/// A planted fault: a name, the program, the fault of the run, and the
/// line of `prove` for the place that faults, less its verdict. The
/// count of calls in progress is no place of `prove`: for `deep` the
/// line is that of the sum the function that recurs makes.
type Planted = (&'static str, &'static str, &'static str, &'static str);

const MIN: &str = "(0 - 9223372036854775807 - 1)";

/// With the faulting value given to a function, and written out where
/// it is used: a prover that reads literals must not be misled by them.
fn planted() -> Vec<(&'static str, String, &'static str, &'static str)> {
    let fits = "the result of integer arithmetic does not fit";
    let calls = "more than 100000 calls in progress";
    let each: Vec<Planted> = vec![
        (
            "overflow",
            "def grow (x : Int) : Int := x * x\ndef main : Int := grow 9223372036854775807\n",
            fits,
            "grow#0 the result of a `*` fits",
        ),
        (
            "overflow-lit",
            "def main : Int := 9223372036854775807 + 1\n",
            fits,
            "main#0 the result of a `+` fits",
        ),
        (
            "index",
            "def at (v : Vec Int 3) (i : Nat) : Int := v[i]\ndef main : Int := at [1, 2, 3] 7\n",
            "index 7 is outside a vector of length 3",
            "at#0 an index is inside its vector",
        ),
        (
            "index-lit",
            "def main : Int := [1, 2, 3][7]\n",
            "index 7 is outside a vector of length 3",
            "main#0 an index is inside its vector",
        ),
        (
            "min",
            "def q (a : Int) (b : Int) : Int := a / b\ndef main : Int := q MIN (0 - 1)\n",
            fits,
            "q#0 the divisor of a `/` is not zero, and the result fits",
        ),
        (
            "min-lit",
            "def main : Int := MIN / (0 - 1)\n",
            fits,
            "main#3 the divisor of a `/` is not zero, and the result fits",
        ),
        (
            "min-rem",
            "def main : Int := MIN % (0 - 1)\n",
            fits,
            "main#3 the divisor of a `%` is not zero, and the result fits",
        ),
        (
            "zero",
            "def main : Int := 5 % (3 - 3)\n",
            "division by zero",
            "main#1 the divisor of a `%` is not zero, and the result fits",
        ),
        (
            "negate",
            "def n (x : Int) : Int := -x\ndef main : Int := n MIN\n",
            fits,
            "n#0 the result of a negation fits",
        ),
        (
            "below-zero",
            "def less (a : Nat) (b : Nat) : Nat := a - b\ndef main : Nat := less 1 2\n",
            fits,
            "less#0 the result of a `-` fits",
        ),
        (
            "loops",
            "total def spin (n : Nat) : Nat := spin (n + 1)\ndef main : Nat := spin 0\n",
            calls,
            "spin#0 the function ends",
        ),
        (
            "deep",
            "def down (n : Int) : Int := if n == 0 then 0 else 1 + down (n - 1)\n\
             def main : Int := down 1000000\n",
            calls,
            "down#1 the result of a `+` fits",
        ),
        (
            "requires",
            "def small (n : Nat) : Bool requires n <= 5 := n <= 3\n\
             def f (n : Nat) : Nat requires small n := n\n\
             def main : Nat := if small 2 then f 9 else 0\n",
            "a `requires` of `small` does not hold",
            "small#0 `requires` 1 holds at each call",
        ),
        (
            "deep-requires",
            "def down (n : Nat)PARAMS : Nat requires n == 0 || (down (n - 1)NEXT == 0USED) := 0\n\
             def main : Nat := down 1000000ZEROS\n",
            calls,
            "down#0 `requires` 1 holds at each call",
        ),
        (
            "deep-ensures",
            "def down (n : Nat)PARAMS : Nat ensures n == 0 || (down (n - 1)NEXT == 0USED) := 0\n\
             def main : Nat := down 1000000ZEROS\n",
            calls,
            "down#0 `ensures` 1 holds at each return",
        ),
    ];
    // Parameters that are used after the call, so that each call in progress
    // takes stack: a program that needs a big one must get it.
    let many = |one: &str| {
        (0..12).fold(String::new(), |all, i| {
            all + &one.replace('#', &i.to_string())
        })
    };
    let with = |(name, src, fault, place): Planted| {
        let src = src
            .replace("MIN", MIN)
            .replace("PARAMS", &many(" (a# : Nat)"));
        let src = src
            .replace("NEXT", &many(" (a# + 1)"))
            .replace("USED", &many(" && a# < 2000000"));
        (name, src.replace("ZEROS", &many(" 0")), fault, place)
    };
    each.into_iter().map(with).collect()
}

/// Every planted program faults when run, `prove` lists the place, and
/// `--strict` refuses the program. With no Lean nothing is proven.
#[test]
fn each_planted_fault_is_reported() {
    for (name, src, fault, place) in planted() {
        let f = file(name, &src);
        let (status, out, err) = ruchy(&["run", &f]);
        assert_eq!((status, out.as_str()), (FAULTED, ""), "{name}");
        assert_eq!(err, format!("{f}: fault: {fault}\n"), "{name}");
        let (status, out, _) = ruchy(&["prove", &f]);
        assert_eq!(status, OK, "{name}");
        let line = format!("{place}: checked at run time");
        assert!(out.lines().any(|l| l == line), "{name}: {out}");
        assert_eq!(ruchy(&["prove", "--strict", &f]).0, REJECTED, "{name}");
    }
}

/// The emitted Rust of a planted program ends as its run does.
#[test]
fn each_planted_fault_is_in_the_rust() {
    let build = |(name, src, fault, _): (&str, String, &str, &str)| {
        let f = file(&format!("rust-{name}"), &src);
        let bin = format!("{f}.bin");
        let args = ["build", &f, "-o", &bin];
        let (status, _, err) = ruchy(&args);
        assert_eq!((status, err.as_str()), (OK, ""), "{name}");
        let done = Command::new(&bin).output().unwrap();
        assert_eq!(done.status.code(), Some(FAULTED.into()), "{name}: {done:?}");
        let err = String::from_utf8_lossy(&done.stderr);
        assert!(
            err.ends_with(&format!(": fault: {fault}\n")),
            "{name}: {err}"
        );
    };
    std::thread::scope(|s| {
        for plant in planted() {
            s.spawn(move || build(plant));
        }
    });
}

/// With Lean looking for a proof of each place: the place that faults
/// is still checked at run time, and `--strict` still refuses. Set
/// `RUCHY_LEAN` to name the binary of Lean.
#[test]
#[ignore = "needs RUCHY_LEAN to name the binary of Lean"]
fn no_planted_fault_is_proven() {
    assert!(std::env::var_os("RUCHY_LEAN").is_some(), "RUCHY_LEAN");
    for (name, src, _, place) in planted() {
        let f = file(&format!("lean-{name}"), &src);
        let (status, out, err) = ruchy(&["prove", &f]);
        assert_eq!(status, OK, "{name}: {err}");
        assert!(out.contains("proofs checked by Lean"), "{name}: {out}");
        let line = format!("{place}: checked at run time");
        assert!(out.lines().any(|l| l == line), "{name}: {out}");
        assert_eq!(ruchy(&["prove", "--strict", &f]).0, REJECTED, "{name}");
        assert_eq!(ruchy(&["run", &f]).0, FAULTED, "{name}");
    }
}

/// A call of a built-in that breaks what the built-in requires, with
/// Lean looking. Where the list of built-ins says the run reports the
/// call (a test of that list runs it; this one does not), every line
/// of `prove` that names the built-in says checked at run time, but
/// the last of them, which lists it with what is taken as given.
#[test]
#[ignore = "needs RUCHY_LEAN to name the binary of Lean"]
fn no_call_that_breaks_what_a_built_in_requires_is_proven() {
    assert!(std::env::var_os("RUCHY_LEAN").is_some(), "RUCHY_LEAN");
    let mut ran = 0;
    for e in ruchy::prelude::APRENDER {
        if e.breaks.1.starts_with("refused:") {
            continue;
        }
        let f = file(&format!("breaks-{}", e.name), e.breaks.0);
        let (status, out, err) = ruchy(&["prove", &f]);
        assert_eq!(status, OK, "{}: {err}", e.name);
        let named = format!("`{}`", e.name);
        let mut lines: Vec<&str> = out.lines().filter(|l| l.contains(&named)).collect();
        let given = lines.pop().unwrap_or_default();
        let start = "taken as given: the reading of the source into IR, and ";
        assert!(given.starts_with(start), "{}: {out}", e.name);
        assert!(!lines.is_empty(), "{}: {out}", e.name);
        for line in lines {
            assert!(
                line.ends_with(": checked at run time"),
                "{}: {line}",
                e.name
            );
        }
        ran += 1;
    }
    assert!(ran > 0);
}
