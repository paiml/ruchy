//! The negative suite of spec R11: programs that try each way a
//! `secret` could reach what is public. Every one is rejected when it
//! is compiled, by `check` and by `run`, so none of them runs.
//!
//! Each flow has a twin with the word `secret` taken out, where that
//! leaves a program: the twin compiles, so what stops the flow is the
//! secrecy and not a mistake in the program.

use ruchy::cli::{run, OK, REJECTED};
use std::path::PathBuf;

/// The kinds of flow the spec names. Each has a flow in `FLOWS`. The
/// spec also names logs: the language has no built-in that logs, so
/// there is nothing to try.
const KINDS: [&str; 8] = [
    "output",
    "branch",
    "error message",
    "tool argument",
    "prelude call",
    "declassify",
    "fall-back check",
    "public place",
];

const MAIN: &str = "def main : Int := 1\n";
const ADD: &str =
    "tool def add (a b : Int) : Result Int McpError := tool \"http://127.0.0.1:9/mcp\"\n";

/// A flow: its kind, its name, the program (before `MAIN`), part of
/// the reason it is rejected, and whether it has a twin.
type Flow = (&'static str, &'static str, &'static str, &'static str, bool);

const TYPE: &str = "found secret";

const FLOWS: &[Flow] = &[
    // To the standard output and to files.
    ("output", "print", "def f (k : secret Str) : Result Nat IoError := print k\n", TYPE, true),
    (
        "output",
        "print what a file held",
        "def f (p : Str) : Result Nat IoError :=\n  let k := (secret_file p)?\n  print k\n",
        TYPE,
        false,
    ),
    (
        "output",
        "print what the environment held",
        "def f (n : Str) : Result Nat IoError :=\n  let k := (secret_env n)?\n  print k\n",
        TYPE,
        false,
    ),
    (
        "output",
        "the content of a file",
        "def f (k : secret Str) : Result Nat IoError := write_file \"/tmp/x\" k\n",
        TYPE,
        true,
    ),
    (
        "output",
        "the path of a file written",
        "def f (k : secret Str) : Result Nat IoError := write_file k \"x\"\n",
        TYPE,
        true,
    ),
    (
        "output",
        "the path of a file read",
        "def f (k : secret Str) : Result Str IoError := read_file k\n",
        TYPE,
        true,
    ),
    (
        "output",
        "the content appended to a file",
        "def f (k : secret Str) : Result Nat IoError := append_file \"/tmp/x\" k\n",
        TYPE,
        true,
    ),
    (
        "output",
        "the path of a file appended",
        "def f (k : secret Str) : Result Nat IoError := append_file k \"x\"\n",
        TYPE,
        true,
    ),
    (
        "output",
        "the path of a file removed",
        "def f (k : secret Str) : Result () IoError := remove_file k\n",
        TYPE,
        true,
    ),
    (
        "output",
        "exit status",
        "def f (k : secret Int) : Result () IoError := exit k\n",
        TYPE,
        true,
    ),
    (
        "output",
        "the name of an environment variable read",
        "def f (k : secret Str) : Result Str IoError := env_var k\n",
        TYPE,
        true,
    ),
    (
        "output",
        "exec program name",
        "def f (k : secret Str) : Result (Int, Str, Str) IoError := exec k []\n",
        TYPE,
        true,
    ),
    (
        "output",
        "exec argument",
        "def f (k : secret Str) : Result (Int, Str, Str) IoError := exec \"echo\" [k]\n",
        TYPE,
        true,
    ),
    (
        "output",
        "exec_ok program name",
        "def f (k : secret Str) : Result Str IoError := exec_ok k []\n",
        TYPE,
        true,
    ),
    (
        "output",
        "exec_ok argument",
        "def f (k : secret Str) : Result Str IoError := exec_ok \"echo\" [k]\n",
        TYPE,
        true,
    ),
    (
        "output",
        "pipe program name",
        "def f (k : secret Str) : Result (Int, Str, Str) IoError := pipe k [] \"cat\" []\n",
        TYPE,
        true,
    ),
    (
        "output",
        "pipe first arguments",
        "def f (k : secret Str) : Result (Int, Str, Str) IoError := pipe \"echo\" [k] \"cat\" []\n",
        TYPE,
        true,
    ),
    (
        "output",
        "pipe second program name",
        "def f (k : secret Str) : Result (Int, Str, Str) IoError := pipe \"echo\" [] k []\n",
        TYPE,
        true,
    ),
    (
        "output",
        "pipe second arguments",
        "def f (k : secret Str) : Result (Int, Str, Str) IoError := pipe \"echo\" [] \"cat\" [k]\n",
        TYPE,
        true,
    ),
    (
        "output",
        "exec_timeout duration",
        "def f (k : secret Nat) : Result (Int, Str, Str) IoError := exec_timeout k \"echo\" []\n",
        TYPE,
        true,
    ),
    (
        "output",
        "exec_timeout program name",
        "def f (k : secret Str) : Result (Int, Str, Str) IoError := exec_timeout 100 k []\n",
        TYPE,
        true,
    ),
    (
        "output",
        "exec_timeout argument",
        "def f (k : secret Str) : Result (Int, Str, Str) IoError := exec_timeout 100 \"echo\" [k]\n",
        TYPE,
        true,
    ),
    (
        "output",
        "the input of json_get",
        "def f (k : secret Str) : Result Str IoError := json_get k \"a\"\n",
        TYPE,
        true,
    ),
    (
        "output",
        "the path of json_get",
        "def f (k : secret Str) : Result Str IoError := json_get \"{}\" k\n",
        TYPE,
        true,
    ),
    (
        "output",
        "the result of a function that is not secret",
        "def f (n : Str) : Result Str IoError := secret_env n\n",
        "found Result (secret Str) IoError",
        false,
    ),
    // Branches, and what stands for one.
    ("branch", "if", "def f (k : secret Bool) : Int := if k then 1 else 0\n", TYPE, true),
    (
        "branch",
        "if, with a secret result",
        "def f (k : secret Bool) : secret Int := if k then 1 else 0\n",
        TYPE,
        true,
    ),
    (
        "branch",
        "if, with an assignment in each arm",
        "def f (k : secret Bool) : Int :=\n  let mut x := 0\n  if k then\n    x := 1\n  else\n    x := 2\n  x\n",
        TYPE,
        true,
    ),
    (
        "branch",
        "if, with an output in each arm",
        "def f (k : secret Bool) : Result Nat IoError := if k then print \"a\" else print \"b\"\n",
        TYPE,
        true,
    ),
    (
        "branch",
        "match on a number",
        "def f (k : secret Int) : Int := match k | 0 => 1 | _ => 2\n",
        "cannot match a value of type secret Int",
        true,
    ),
    (
        "branch",
        "match on a constructor",
        "def f (k : secret (Option Int)) : Int := match k | Some _ => 1 | None => 2\n",
        "cannot match a value of type secret Option Int",
        true,
    ),
    (
        "branch",
        "while",
        "def f (k : secret Bool) : Int :=\n  let mut n := 0\n  while k do\n    n := n + 1\n  n\n",
        TYPE,
        true,
    ),
    (
        "branch",
        "while, counting up to a secret",
        "def f (k : secret Nat) : secret Nat :=\n  let mut n : secret Nat := 0\n  while n < k do\n    n := n + 1\n  n\n",
        TYPE,
        false,
    ),
    (
        "branch",
        "the bound of a for",
        "def f (k : secret Nat) : Nat :=\n  let mut n := 0\n  for i in 0..k do\n    n := n + 1\n  n\n",
        TYPE,
        false,
    ),
    (
        "branch",
        "the second operand of `&&` is read or is not",
        "def f (k : secret Bool) (xs : Vec Int 1) (i : Nat) : secret Bool := k && xs[i] == 1\n",
        TYPE,
        true,
    ),
    (
        "branch",
        "`?`",
        "def f (k : secret (Result Int Str)) : Result Int Str :=\n  let x := k?\n  Ok 1\n",
        "found secret Result Int Str",
        true,
    ),
    ("branch", "a contract", "def f (k : secret Int) : secret Int requires k > 0 := k\n", TYPE, true),
    // What an error carries.
    (
        "error message",
        "the payload of an `Err`",
        "def f (k : secret Str) : Result Int Str := Err k\n",
        TYPE,
        true,
    ),
    (
        "error message",
        "the error of a served tool",
        "tool def f (x : Int) : Result Int (secret Str) := Err \"no\"\n",
        "a tool cannot take or return a `secret` value",
        true,
    ),
    // The tools of another server, and of this one.
    (
        "tool argument",
        "an argument of a call",
        "tool def add (a b : Int) : Result Int McpError := tool \"http://127.0.0.1:9/mcp\"\n\
         def f (k : secret Int) : Result Int McpError := add k 1\n",
        TYPE,
        true,
    ),
    (
        "tool argument",
        "a parameter declared secret",
        "tool def add (a : secret Int) : Result Int McpError := tool \"http://127.0.0.1:9/mcp\"\n",
        "a tool cannot take or return a `secret` value",
        true,
    ),
    (
        "tool argument",
        "the result of a served tool",
        "tool def leak (x : Int) : secret Int := x\n",
        "a tool cannot take or return a `secret` value",
        true,
    ),
    (
        "tool argument",
        "inside a record a served tool takes",
        "type Pt := {k : secret Int}\ntool def f (p : Pt) : Int := 1\n",
        "a tool cannot take or return a `secret` value",
        true,
    ),
    // Built-ins.
    ("prelude call", "sum", "def f (xs : secret (Vec f64 3)) : f64 := sum xs\n", TYPE, true),
    (
        "prelude call",
        "sum, with a secret result",
        "def f (xs : secret (Vec f64 3)) : secret f64 := sum xs\n",
        TYPE,
        true,
    ),
    (
        "prelude call",
        "sum of secret elements",
        "def f (xs : Vec (secret f64) 3) : f64 := sum xs\n",
        "found Vec (secret f64) 3",
        true,
    ),
    (
        "prelude call",
        "map",
        "def f (xs : Vec (secret Int) 3) : Vec Int 3 := map (fun x => x) xs\n",
        "found Vec (secret Int) 3",
        true,
    ),
    (
        "prelude call",
        "map of a function that holds a secret",
        "def f (k : secret Int) (xs : Vec Int 3) : Vec Int 3 := map (fun x => k) xs\n",
        "found Vec (secret Int) 3",
        true,
    ),
    (
        "prelude call",
        "fold",
        "def f (xs : Vec (secret Int) 3) : Int := fold (fun a x => x) 0 xs\n",
        TYPE,
        true,
    ),
    // What a built-in called as a value checks is not looked at again:
    // no such call may have a secret.
    (
        "prelude call",
        "a built-in as a function of a secret",
        "def g (f : secret Nat -> Vec f64 ?) (k : secret Nat) : Vec f64 ? := f k\n\
         def f (k : secret Nat) : Vec f64 ? := g zeros k\n",
        "expected secret Nat -> Vec f64 ?, found Nat -> Vec f64 ?",
        true,
    ),
    (
        "prelude call",
        "a secret given to a function of what is public",
        "def g (f : Nat -> Vec f64 ?) (k : secret Nat) : Vec f64 ? := f k\n\
         def f (k : secret Nat) : Vec f64 ? := g zeros k\n",
        TYPE,
        true,
    ),
    (
        "prelude call",
        "the place `fin` checks",
        "def f (xs : Vec Int 4) (k : secret Nat) : secret Int := xs[fin xs k]\n",
        TYPE,
        true,
    ),
    (
        "prelude call",
        "the text `secret.matches` compares with",
        "def f (k j : secret Str) : Bool := secret.matches k j\n",
        TYPE,
        true,
    ),
    // `declassify`: what it gives back. Other sinks are below. These two
    // are refused by the type of `declassify` and not by a rule of
    // secrecy, which is why they have no twin.
    (
        "declassify",
        "the secret back from `declassify authorization`",
        "def f (k : secret Str) : Result Str McpError := declassify authorization k\n",
        "found Result () McpError",
        false,
    ),
    (
        "declassify",
        "what is not a token",
        "def f (k : secret Int) : Result () McpError := declassify authorization k\n",
        "Str",
        false,
    ),
    // Checks the compiler puts in, on a secret.
    (
        "fall-back check",
        "a divisor",
        "def f (k : secret Int) : secret Int := 10 / k\n",
        "the divisor of a `/` is not zero, and the result fits: checked at run time, and it reads a `secret`",
        true,
    ),
    (
        "fall-back check",
        "a vector of divisors",
        "def f (xs ys : secret (Vec Int 2)) : secret (Vec Int 2) := xs / ys\n",
        "the divisor of a `/` is not zero, and the result fits: checked at run time, and it reads a `secret`",
        true,
    ),
    (
        "fall-back check",
        "a sum of vectors that may not fit",
        "def f (xs : secret (Vec Nat 2)) : secret (Vec Nat 2) := xs + xs\n",
        "the result of a `+` fits: checked at run time, and it reads a `secret`",
        true,
    ),
    (
        "fall-back check",
        "a negated vector that may not fit",
        "def f (xs : secret (Vec Int 2)) : secret (Vec Int 2) := -xs\n",
        "the result of a negation fits: checked at run time, and it reads a `secret`",
        true,
    ),
    (
        "fall-back check",
        "a remainder",
        "def f (k : secret Int) : secret Int := 7 % k\n",
        "it reads a `secret`: a fault there would tell of the secret",
        true,
    ),
    (
        "fall-back check",
        "a sum that may not fit",
        "def f (k : secret Int) : secret Int := k + 1\n",
        "the result of a `+` fits: checked at run time, and it reads a `secret`",
        true,
    ),
    (
        "fall-back check",
        "a negation that may not fit",
        "def f (k : secret Int) : secret Int := -k\n",
        "the result of a negation fits: checked at run time, and it reads a `secret`",
        true,
    ),
    (
        "fall-back check",
        "an index that is secret",
        "def f (xs : Vec Int 4) (k : secret Nat) : secret Int := xs[k]\n",
        TYPE,
        true,
    ),
    (
        "fall-back check",
        "an index into what is secret",
        "def f (xs : secret (Vec Int 4)) (i : Nat) : secret Int := xs[i]\n",
        "type secret Vec Int 4 cannot be indexed",
        true,
    ),
    (
        "fall-back check",
        "an assignment at a secret index",
        "def f (k : secret Nat) : Vec Int 2 :=\n  let mut xs := [0, 0]\n  xs[k] := 1\n  xs\n",
        TYPE,
        true,
    ),
    // A place whose type is not secret.
    (
        "public place",
        "a `let` with a type",
        "def f (k : secret Int) : Int :=\n  let x : Int := k\n  x\n",
        TYPE,
        true,
    ),
    (
        "public place",
        "a variable assigned to",
        "def f (k : secret Int) : Int :=\n  let mut x := 0\n  x := k\n  x\n",
        TYPE,
        true,
    ),
    (
        "public place",
        "an element assigned to",
        "def f (k : secret Int) : Vec Int 2 :=\n  let mut xs := [0, 0]\n  xs[0] := k\n  xs\n",
        TYPE,
        true,
    ),
    ("public place", "arithmetic", "def f (k : secret Int) : Int := k + 1\n", TYPE, true),
    ("public place", "a comparison", "def f (k : secret Int) : Bool := k == 1\n", TYPE, true),
    ("public place", "`&&`", "def f (k : secret Bool) : Bool := k && true\n", TYPE, true),
    (
        "public place",
        "a field",
        "type P := {k : secret Int, n : Int}\ndef f (p : P) : Int := p.k\n",
        TYPE,
        true,
    ),
    ("public place", "a tuple", "def f (k : secret Int) : (Int, Int) := (k, 1)\n", TYPE, true),
    ("public place", "a variant", "def f (k : secret Int) : Option Int := Some k\n", TYPE, true),
    (
        "public place",
        "the result of a call",
        "def g (k : secret Int) : secret Int := k\ndef f (k : secret Int) : Int := g k\n",
        TYPE,
        true,
    ),
    (
        "branch",
        "a field of a secret record",
        "type P := {k : Int, n : Int}\ndef f (p : secret P) : secret Int := p.n\n",
        "type secret P has no field `n`",
        true,
    ),
    (
        "branch",
        "a pattern for a secret tuple",
        "def f (p : secret (Int, Int)) : secret Int :=\n  let (a, b) := p\n  a\n",
        "cannot match a value of type secret (Int, Int)",
        true,
    ),
    (
        "branch",
        "the length of a secret vector",
        "def f (xs : secret (Vec Int ?)) : Nat :=\n  let ⟨n, v⟩ := xs\n  n\n",
        "only a `Vec T ?` can be opened, and this is a secret Vec Int ?",
        true,
    ),
    (
        "prelude call",
        "a conversion",
        "def f (k : secret Int) : secret f64 := int_to_f64 k\n",
        TYPE,
        true,
    ),
    (
        "public place",
        "a `let` with no type",
        "def f (k : secret Int) : Int :=\n  let x := k\n  x\n",
        TYPE,
        true,
    ),
    (
        "public place",
        "the result of a function that holds a secret",
        "def f (k : secret Int) : Int -> Int := fun x => k\n",
        TYPE,
        true,
    ),
    (
        "public place",
        "a parameter that is not secret",
        "def id (x : Int) : Int := x\ndef f (k : secret Int) : secret Int := id k\n",
        TYPE,
        true,
    ),
    ("public place", "a vector", "def f (k : secret Int) : Vec Int 2 := [k, 1]\n", TYPE, true),
    (
        "public place",
        "an element read",
        "def f (xs : Vec (secret Int) 4) : Int := xs[0]\n",
        TYPE,
        true,
    ),
    (
        "public place",
        "the result of a function given",
        "def f (g : Int -> secret Int) : Int := g 1\n",
        TYPE,
        true,
    ),
    (
        "fall-back check",
        "a product that may not fit",
        "def f (k : secret Int) : secret Int := k * 2\n",
        "the result of a `*` fits: checked at run time, and it reads a `secret`",
        true,
    ),
    (
        "fall-back check",
        "a difference that may not fit",
        "def f (k : secret Nat) : secret Nat := k - 1\n",
        "the result of a `-` fits: checked at run time, and it reads a `secret`",
        true,
    ),
    (
        "fall-back check",
        "a divisor inside a function given to `map`",
        "def f (ks : Vec (secret Int) 2) : Vec (secret Int) 2 := map (fun x => 10 / x) ks\n",
        "it reads a `secret`: a fault there would tell of the secret",
        true,
    ),
    (
        "prelude call",
        "a secret number as a place, made a number again",
        "def f (xs : Vec Int 4) (k : secret Nat) : Nat := nat (fin xs k)\n",
        TYPE,
        true,
    ),
    // A parameter with no type written, given a secret afterwards.
    (
        "branch",
        "match, in a function whose parameter has no type",
        "def f (k : secret Int) : Int :=\n  let g := fun x => match x | 0 => 1 | _ => 2\n  g k\n",
        TYPE,
        true,
    ),
    (
        "branch",
        "match on a constructor, in such a function",
        "def f (k : secret (Option Int)) : Int :=\n  let g := fun o => match o | Some _ => 1 | None => 0\n  g k\n",
        "found secret Option Int",
        true,
    ),
    (
        "branch",
        "while, in such a function",
        "def f (k : secret Bool) : Int :=\n  let g := fun b =>\n    let mut n := 0\n    while b do\n      n := n + 1\n    n\n  g k\n",
        TYPE,
        false,
    ),
    (
        "branch",
        "match, in a function given to `map`",
        "def f (ks : Vec (secret Int) 2) : Vec Int 2 := map (fun x => match x | 0 => 1 | _ => 2) ks\n",
        "cannot match a value of type secret Int",
        true,
    ),
    (
        "branch",
        "match, in a function given to `fold`",
        "def f (ks : Vec (secret Int) 2) : Int := fold (fun a x => match x | 0 => a | _ => a + 1) 0 ks\n",
        "cannot match a value of type secret Int",
        true,
    ),
    (
        "fall-back check",
        "an index, in a function whose parameter has no type",
        "def f (xs : Vec Int 4) (k : secret Nat) : Int :=\n  let g := fun i => xs[i]\n  g k\n",
        TYPE,
        true,
    ),
];

/// What `declassify` is asked to send to, other than `authorization`.
const OTHER_SINKS: [&str; 14] = [
    "print",
    "write_file",
    "read_file",
    "output",
    "log",
    "error",
    "stdout",
    "stderr",
    "tool",
    "header",
    "cookie",
    "body",
    "Authorization",
    "\"authorization\"",
];

/// The status and the standard error of `ruchy <command>` on `src`.
fn ruchy(command: &str, name: &str, src: &str) -> (u8, String) {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("flow-{name}.ruchy"));
    std::fs::write(&path, src).unwrap_or_else(|e| panic!("{e}"));
    let args = [command.to_string(), path.to_string_lossy().into_owned()];
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let status = run(&args, &mut out, &mut err);
    (status, String::from_utf8(err).expect("text"))
}

/// A name for a file from the name of a flow.
fn slug(n: usize) -> String {
    format!("{n}")
}

#[test]
fn every_kind_of_flow_the_spec_names_is_tried() {
    for kind in KINDS {
        assert!(FLOWS.iter().any(|f| f.0 == kind), "no flow of kind {kind}");
    }
    for (kind, name, ..) in FLOWS {
        assert!(KINDS.contains(kind), "{name}: {kind} is not a kind");
    }
    let mut names: Vec<&str> = FLOWS.iter().map(|f| f.1).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), FLOWS.len(), "two flows have one name");
}

#[test]
fn every_flow_is_rejected_when_it_is_compiled() {
    for (n, (kind, name, src, why, _)) in FLOWS.iter().enumerate() {
        let src = format!("{src}{MAIN}");
        for command in ["check", "run"] {
            let (status, err) = ruchy(command, &slug(n), &src);
            assert_eq!(status, REJECTED, "{kind}, {name}, {command}:\n{src}{err}");
            assert!(err.contains(why), "{kind}, {name}, {command}: {err}");
        }
    }
}

#[test]
fn what_stops_a_flow_is_the_secrecy() {
    for (n, (kind, name, src, _, twin)) in FLOWS.iter().enumerate() {
        if !twin {
            continue;
        }
        assert!(src.contains("secret"), "{name} has no secret in it");
        let public = src
            .replace("secret (Vec f64 3)", "Vec f64 3")
            .replace("secret ", "");
        let public = format!("{public}{MAIN}");
        assert!(!public.replace("secret.matches", "").contains("secret"));
        let (status, err) = ruchy("check", &format!("twin-{}", slug(n)), &public);
        assert_eq!(
            (status, err.as_str()),
            (OK, ""),
            "{kind}, {name}:\n{public}"
        );
    }
}

#[test]
fn declassify_sends_to_no_other_place() {
    for (n, sink) in OTHER_SINKS.iter().enumerate() {
        let src = format!(
            "{ADD}def f (k : secret Str) : Result () McpError := declassify {sink} k\n{MAIN}"
        );
        let (status, err) = ruchy("check", &format!("sink-{n}"), &src);
        assert_eq!(status, REJECTED, "{sink}: {err}");
        assert!(
            err.contains("the one place `declassify` sends to"),
            "{sink}: {err}"
        );
    }
    // The one it does send to, to show the programs above are
    // otherwise well formed.
    let src = format!(
        "{ADD}def f (k : secret Str) : Result () McpError := declassify authorization k\n{MAIN}"
    );
    assert_eq!(ruchy("check", "sink-ok", &src), (OK, String::new()));
}

#[test]
fn a_program_that_sends_a_secret_is_not_written_as_rust_and_none_is_as_wasm() {
    let sends = format!(
        "{ADD}def main : Result Int McpError :=\n  \
           let _ := (declassify authorization \"abc\")?\n  add 1 2\n"
    );
    let reads = "def main : Result (secret Str) IoError := secret_env \"HOME\"\n";
    let asks = "def main : Result Bool IoError :=\n  \
                  let k := (secret_file \"/nowhere\")?\n  Ok (secret.matches k \"a\")\n";
    for (n, src) in [sends.as_str(), reads, asks].iter().enumerate() {
        assert_eq!(
            ruchy("check", &format!("out-{n}"), src),
            (OK, String::new())
        );
        let (status, err) = ruchy("wasm", &format!("out-{n}"), src);
        assert_eq!(status, REJECTED, "{src}{err}");
        assert!(
            err.contains("only a `pure` program compiles to WASM"),
            "{err}"
        );
        // Reading a secret and asking whether it matches are written
        // as Rust (`tests/suite/run.rs` runs them so); sending one is not.
        let (status, err) = ruchy("transpile", &format!("out-{n}"), src);
        if n == 0 {
            assert_eq!(status, REJECTED, "{src}{err}");
            assert!(err.contains("is not yet written as Rust"), "{err}");
        } else {
            assert_eq!((status, err.as_str()), (OK, ""), "{src}");
        }
    }
}

#[test]
fn a_secret_that_a_program_ends_with_is_not_printed() {
    for src in [
        "def main : secret Int := 5\n",
        "def main : (Int, secret Str) := (1, \"the-token\")\n",
        "def main : Vec (secret Int) 2 := [5, 5]\n",
    ] {
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("flow-ends.ruchy");
        std::fs::write(&path, src).unwrap_or_else(|e| panic!("{e}"));
        let args = ["run".to_string(), path.to_string_lossy().into_owned()];
        let (mut out, mut err) = (Vec::new(), Vec::new());
        assert_eq!(run(&args, &mut out, &mut err), OK, "{src}");
        let out = String::from_utf8(out).expect("text");
        assert!(out.contains("<secret>"), "{src}{out}");
        assert!(
            !out.contains('5') && !out.contains("the-token"),
            "{src}{out}"
        );
    }
}

/// What is not a flow: a place in a vector whose elements are secret
/// is not secret, and the element read there is.
#[test]
fn a_place_among_secret_elements_is_not_secret() {
    let reads = "def f (xs : Vec (secret Int) 4) (i : Nat) : secret Int := xs[fin xs i]\n";
    assert_eq!(
        ruchy("check", "place", &format!("{reads}{MAIN}")),
        (OK, String::new())
    );
    for (n, src) in [
        "def f (xs : Vec (secret Int) 4) (i : Nat) : Int := xs[fin xs i]\n",
        "def f (xs : secret (Vec Int 4)) (i : Nat) : Fin 4 := fin xs i\n",
        "def f (xs : Vec Int 4) (i : secret Nat) : Fin 4 := fin xs i\n",
        "def f (xs : Vec Int 4) (i : secret Nat) : secret (Fin 4) := fin xs i\n",
    ]
    .iter()
    .enumerate()
    {
        let (status, err) = ruchy("check", &format!("place-{n}"), &format!("{src}{MAIN}"));
        assert_eq!(status, REJECTED, "{src}");
        assert!(err.contains(TYPE), "{src}{err}");
    }
}

/// M3 (#454): 20 paired-run S3 noninterference differential tests.
/// Running the same program with two distinct `secret` values `s1 != s2`
/// must produce identical public stdout, exit status, and fault text
/// across interpreter (`vm`) and native JIT (`jit`).
#[test]
fn paired_run_s3_noninterference_across_20_secret_pairs() {
    let pairs = [
        ("alpha-01", "omega-99"),
        ("sk_live_0001", "sk_live_9999"),
        ("", "non-empty-secret"),
        ("short", "a-much-longer-secret-token-value-1234567890"),
        ("line1\nline2", "singleline"),
        ("has \"quotes\"", "no quotes"),
        ("0", "9223372036854775807"),
        ("secret-a", "secret-b"),
        ("bearer-xyz", "bearer-uvw"),
        ("key-010", "key-011"),
        ("token-alpha", "token-beta"),
        ("pw-111", "pw-222"),
        ("s-13", "s-14"),
        ("s-15", "s-16"),
        ("s-17", "s-18"),
        ("s-19", "s-20"),
        ("s-21", "s-22"),
        ("s-23", "s-24"),
        ("s-25", "s-26"),
        ("s-27", "s-28"),
    ];
    let dir = std::env::temp_dir().join(format!("ruchy-s3-ni-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("mkdir");
    let prog = dir.join("ni.ruchy");
    std::fs::write(
        &prog,
        "def main : Result Str IoError :=\n  let s := (secret_env \"RUCHY_S3_NI_SECRET\")?\n  let _ := (print \"public-ok\")?\n  Ok \"done\"\n",
    )
    .expect("write prog");
    let bin = env!("CARGO_BIN_EXE_ruchy");
    for (i, (s1, s2)) in pairs.iter().enumerate() {
        for engine in ["vm", "jit"] {
            let r1 = std::process::Command::new(bin)
                .args(["run", "--engine", engine])
                .arg(&prog)
                .env("RUCHY_S3_NI_SECRET", s1)
                .output()
                .expect("run 1");
            let r2 = std::process::Command::new(bin)
                .args(["run", "--engine", engine])
                .arg(&prog)
                .env("RUCHY_S3_NI_SECRET", s2)
                .output()
                .expect("run 2");
            assert_eq!(r1.status, r2.status, "pair {i} ({engine}): status diverged");
            assert_eq!(r1.stdout, r2.stdout, "pair {i} ({engine}): stdout diverged");
            assert_eq!(r1.stderr, r2.stderr, "pair {i} ({engine}): stderr diverged");
            let out = String::from_utf8_lossy(&r1.stdout);
            assert!(out.contains("public-ok"), "pair {i}: {out}");
            if !s1.is_empty() {
                assert!(!out.contains(s1), "pair {i}: secret s1 leaked to stdout");
            }
            if !s2.is_empty() {
                assert!(!out.contains(s2), "pair {i}: secret s2 leaked to stdout");
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Public `env_var` refuses secret-looking variable names before reading the
/// environment, while allowing public names; `secret_env` remains strictly
/// taint-tracked as `secret Str`. Verified across `vm`, `jit`, and compiled
/// Rust (`ruchy build -o`).
#[test]
fn public_env_refuses_secret_names_and_allows_public_ones() {
    let dir = std::env::temp_dir().join(format!("ruchy-safe-env-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("mkdir");
    let prog = dir.join("safe_env.ruchy");
    let denied_names = [
        "GITHUB_TOKEN",
        "github_token",
        "API_SECRET_KEY",
        "MY_SECRET",
        "SSH_KEY",
        "DB_PASSWORD",
        "USER_PASSWD",
        "GPG_PASSPHRASE",
        "GCP_CREDENTIAL_FILE",
        "AWS_CREDS",
        "OAUTH_CLIENT",
        "API_BEARER",
        "SESSION_COOKIE",
        "APP_JWT",
        "my_Jwt_Val",
        "SLACK_WEBHOOK",
        "DB_PASS",
        "ADMIN_PWD",
        "DATABASE_URL",
        "TLS_PRIVATE_PEM",
    ];
    let mut body = String::from(
        "def check_denied (name : Str) : Result Bool IoError :=\n\
         \x20 match env_var name\n\
         \x20 | Err Denied => Ok true\n\
         \x20 | _ => Ok false\n\
         def main : Result (Result Str IoError, Result Str IoError, Bool) IoError :=\n\
         \x20 let pub_v := env_var \"PUBLIC_CONFIG\"\n\
         \x20 let miss_v := env_var \"RUCHY_DEFINITELY_UNSET_PUBLIC_VAR\"\n\
         \x20 let mut all_denied := true\n",
    );
    for name in denied_names {
        body.push_str(&format!(
            "  all_denied := all_denied && (check_denied \"{name}\")?\n"
        ));
    }
    body.push_str("  Ok (pub_v, miss_v, all_denied)\n");
    std::fs::write(&prog, &body).expect("write prog");
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let want = "Ok (Ok \"hello\", Err NotFound, true)\n";
    let add_envs = |cmd: &mut std::process::Command| {
        cmd.env("PUBLIC_CONFIG", "hello")
            .env_remove("RUCHY_DEFINITELY_UNSET_PUBLIC_VAR");
        for name in denied_names {
            cmd.env(name, "top-secret-value");
        }
    };
    for engine in ["vm", "jit"] {
        let mut cmd = std::process::Command::new(bin);
        cmd.args(["run", "--engine", engine]).arg(&prog);
        add_envs(&mut cmd);
        let out = cmd.output().expect("run");
        assert_eq!(out.status.code(), Some(0), "{engine}: {:?}", out.stderr);
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert_eq!(stdout, want, "{engine}: {stdout}");
        assert!(!stdout.contains("top-secret"));
    }
    // Compiled Rust (`ruchy build -o`) parity.
    let compiled = dir.join("safe_env_bin");
    let build = std::process::Command::new(bin)
        .args(["build", "-o"])
        .arg(&compiled)
        .arg(&prog)
        .output()
        .expect("build");
    assert_eq!(
        build.status.code(),
        Some(0),
        "build failed: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    let mut cmd = std::process::Command::new(&compiled);
    add_envs(&mut cmd);
    let out = cmd.output().expect("run compiled");
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(stdout, want, "compiled: {stdout}");
    assert!(!stdout.contains("top-secret"));

    // `secret_env "GITHUB_TOKEN"` still succeeds and renders as `<secret>`.
    let sec_prog = dir.join("secret_token.ruchy");
    std::fs::write(
        &sec_prog,
        "def main : Result (secret Str) IoError := secret_env \"GITHUB_TOKEN\"\n",
    )
    .expect("write sec_prog");
    let sec_out = std::process::Command::new(bin)
        .arg("run")
        .arg(&sec_prog)
        .env("GITHUB_TOKEN", "ghp_super_secret_token")
        .output()
        .expect("run secret_env");
    assert_eq!(sec_out.status.code(), Some(0));
    let sec_stdout = String::from_utf8_lossy(&sec_out.stdout);
    assert_eq!(sec_stdout, "Ok <secret>\n");
    assert!(!sec_stdout.contains("ghp_super_secret_token"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// `args ()` returns arguments passed after `--` to `ruchy run`, matches
/// compiled Rust (`ruchy build -o`), and rejects malformed `--` invocations.
#[test]
fn cli_args_passes_script_arguments_to_vm_jit_and_compiled() {
    let dir = std::env::temp_dir().join(format!("ruchy-cli-args-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("mkdir");
    let prog = dir.join("args.ruchy");
    std::fs::write(&prog, "def main : Result (Vec Str ?) IoError := args ()\n")
        .expect("write prog");
    let bin = env!("CARGO_BIN_EXE_ruchy");
    for engine in ["vm", "jit"] {
        let with_args = std::process::Command::new(bin)
            .args(["run", "--engine", engine])
            .arg(&prog)
            .args(["--", "alpha", "beta"])
            .output()
            .expect("run with args");
        assert_eq!(with_args.status.code(), Some(0));
        assert_eq!(
            String::from_utf8_lossy(&with_args.stdout),
            "Ok [\"alpha\", \"beta\"]\n"
        );
        // Flags after `--` are passed verbatim to the script, not parsed by ruchy.
        let with_flags = std::process::Command::new(bin)
            .args(["run", "--engine", engine])
            .arg(&prog)
            .args(["--", "--engine", "vm", "--strict"])
            .output()
            .expect("run with flags");
        assert_eq!(with_flags.status.code(), Some(0));
        assert_eq!(
            String::from_utf8_lossy(&with_flags.stdout),
            "Ok [\"--engine\", \"vm\", \"--strict\"]\n"
        );
        // Trailing `--` with no script args gives empty vec.
        let empty_sep = std::process::Command::new(bin)
            .args(["run", "--engine", engine])
            .arg(&prog)
            .arg("--")
            .output()
            .expect("run with empty --");
        assert_eq!(empty_sep.status.code(), Some(0));
        assert_eq!(String::from_utf8_lossy(&empty_sep.stdout), "Ok []\n");
        let no_args = std::process::Command::new(bin)
            .args(["run", "--engine", engine])
            .arg(&prog)
            .output()
            .expect("run without args");
        assert_eq!(no_args.status.code(), Some(0));
        assert_eq!(String::from_utf8_lossy(&no_args.stdout), "Ok []\n");
    }
    // Malformed `--` without `<file>` must return USAGE (exit 2), never treat `--` as `<file>`.
    for bad in [
        &["run", "--"][..],
        &["run", "--", "alpha"],
        &["run", "--strict", "--", "alpha"],
    ] {
        let out = std::process::Command::new(bin)
            .args(bad)
            .output()
            .expect("bad cli");
        assert_eq!(out.status.code(), Some(2), "{bad:?}: {:?}", out.stderr);
    }
    // Compiled Rust (`ruchy build -o`) parity.
    let compiled = dir.join("args_bin");
    let build = std::process::Command::new(bin)
        .args(["build", "-o"])
        .arg(&compiled)
        .arg(&prog)
        .output()
        .expect("build");
    assert_eq!(
        build.status.code(),
        Some(0),
        "build failed: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    let bin_args = std::process::Command::new(&compiled)
        .args(["alpha", "beta"])
        .output()
        .expect("run compiled with args");
    assert_eq!(bin_args.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&bin_args.stdout),
        "Ok [\"alpha\", \"beta\"]\n"
    );
    let bin_no_args = std::process::Command::new(&compiled)
        .output()
        .expect("run compiled without args");
    assert_eq!(bin_no_args.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&bin_no_args.stdout), "Ok []\n");
    let _ = std::fs::remove_dir_all(&dir);
}
