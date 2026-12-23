//! Functions as values, remainders of floats and long vectors in the module of
//! `ruchy wasm --direct`: what the interpreter gives, or refused by name.
//! Needs `RUCHY_WASMTIME` to run the modules; what is refused needs nothing.

use ruchy::ir::Module;
use ruchy::vm::{self, Engine};

const TWO: &str = "def up (x : Int) : Int := x + 1\n\
                   def down (x : Int) : Int := x - 1\n\
                   def ap (g : Int -> Int) (x : Int) : Int := g x\n";
const CLOSURE: &str = "direct WASM does not yet support a `fun` that uses variables around it \
                       as a value, only a call of it, `map` and `fold`";

fn module(src: &str) -> Module {
    let parsed = ruchy::parse::parse(src).unwrap_or_else(|e| panic!("{e}\n{src}"));
    let checked = ruchy::check::check(&parsed).unwrap_or_else(|e| panic!("{e}\n{src}"));
    ruchy::lower::lower(&checked)
}

/// What the module prints, if there is a `wasmtime` to run it.
fn in_wasm(name: &str, src: &str) -> Option<String> {
    let wasm = ruchy::wasm::emit_direct(&module(src), &[]);
    let wasm = wasm.unwrap_or_else(|e| panic!("{name}: {e}"));
    let wasmtime = std::env::var_os("RUCHY_WASMTIME");
    if wasmtime.is_none() && std::env::var_os("RUCHY_REQUIRE_WASMTIME").is_some() {
        panic!("RUCHY_WASMTIME is not set");
    }
    let file =
        std::env::temp_dir().join(format!("ruchy-values-{name}-{}.wasm", std::process::id()));
    std::fs::write(&file, wasm).expect("written");
    let ran = std::process::Command::new(wasmtime?)
        .args(["-W", "nan-canonicalization=n", "--invoke", "main"])
        .arg(&file)
        .output()
        .expect("wasmtime runs");
    std::fs::remove_file(&file).expect("removed");
    let err = String::from_utf8_lossy(&ran.stderr);
    assert!(ran.status.success(), "{name}: {err}");
    Some(String::from_utf8_lossy(&ran.stdout).trim().to_string())
}

/// The same as the interpreter, and that is `want`. The two write the same
/// float in different ways.
fn same(name: &str, src: &str, want: &str) {
    let given = vm::run_with(&module(src), &mut Vec::new(), Engine::Interpreter);
    assert_eq!(given.expect(name).to_string(), want, "{name}");
    let Some(got) = in_wasm(name, src) else {
        return;
    };
    if want.contains('.') {
        let bits = |text: &str| text.parse::<f64>().expect("a float").to_bits();
        assert_eq!(bits(&got), bits(want), "{name}: {got}");
    } else {
        assert_eq!(got, want, "{name}");
    }
}

fn refused(src: &str, want: &str) {
    let why = ruchy::wasm::emit_direct(&module(src), &[]).expect_err(src);
    assert!(why.contains(want), "{why}\n{src}");
}

#[test]
fn a_function_chosen_when_the_program_runs_is_the_right_one() {
    let pick = "def pick (c : Bool) (x : Int) : Int :=\n  let g := if c then up else down\n  g x\n";
    let main = "def main : Int := pick true 10 * 100 + pick false 10\n";
    same("if", &format!("{TWO}{pick}{main}"), "1109");
    let turns = "def main : Int :=\n  let mut g := up\n  let mut s := 5\n  for i in 0..3 do\n    \
                   s := s * 100 + g s\n    g := down\n  s\n";
    same("loop", &format!("{TWO}{turns}"), "5161604");
    let given =
        "def pick (c : Bool) (x : Int) : Int :=\n  let mut g := up\n  if c then\n    g := down\n  \
                   ap g x\n";
    same("given", &format!("{TWO}{given}{main}"), "911");
}

#[test]
fn a_fun_that_uses_nothing_around_it_is_a_value() {
    let kept = "def main : Int :=\n  let w := fun a => a + 1\n  ap w 3\n";
    same("kept", &format!("{TWO}{kept}"), "4");
    let typed = "def ap (g : Int -> f64) (x : Int) : f64 := g x\n\
                 def main : f64 := ap (fun x => int_to_f64 x) 3\n";
    same("typed", typed, "3.0");
    let turns = "def main : Int :=\n  let mut g := fun a => a + 1\n  let mut s := 5\n  for i in 0..2 do\n    \
                   s := s * 10 + g s\n    g := fun a => a * 2\n  s\n";
    same("again", &format!("{TWO}{turns}"), "672");
}

#[test]
fn a_fun_that_uses_variables_is_called_in_line_or_refused() {
    let call = "def f (k : Int) : Int :=\n  let w := fun a => a + k\n  w 3 * 10 + w 4\ndef main : Int := f 2\n";
    same("call", &format!("{TWO}{call}"), "56");
    let map =
        "def f (k : Int) : Int := fold (fun s a => s * 100 + a) 0 (map (fun a => a * k) [1, 2, 3])\ndef main : Int := f 5\n";
    same("map", map, "51015");
    let fold = "def f (k : Int) : Int := fold (fun s a => s * k + a) 0 [1, 2, 3]\ndef main : Int := f 10\n";
    same("fold", fold, "123");
    for body in [
        "ap (fun a => a + k) 3",
        "\n  let g := if k > 1 then (fun a => a + k) else up\n  g 3",
        "\n  let w := fun a => a + k\n  let t := (w, 1)\n  t.0 3",
        "\n  let w := fun a => a + k\n  let v := fun b => w b + 1\n  v 3",
    ] {
        let src = format!("{TWO}def f (k : Int) : Int := {body}\ndef main : Int := f 2\n");
        refused(&src, CLOSURE);
    }
    let picked =
        "def f (c : Bool) (x : f64) : f64 :=\n  let g := if c then sqrt_f64 else abs_f64\n  g x\n\
                  def main : f64 := f true 4.0\n";
    refused(picked, "built-in value `");
}

/// A `fun` has the value that a variable has when the `fun` is made.
#[test]
fn a_variable_that_changes_after_the_fun_is_not_read_again() {
    let number =
        "def f (n : Int) : Int :=\n  let mut k := n\n  let w := fun a => a + k\n  k := 100\n  \
                    w 3 + k\ndef main : Int := f 2\n";
    same("number", number, "105");
    let vector =
        "def f (n : Int) : Int :=\n  let mut v := [n, 1]\n  let w := fun a => a * 10 + v[0]\n  \
                    v[0] := 9\n  w 3 * 10 + v[0]\ndef main : Int := f 2\n";
    same("vector", vector, "329");
    let turns =
        "def f (n : Int) : Int :=\n  let mut k := n\n  let mut s := 0\n  for i in 0..3 do\n    \
                   let w := fun a => a * k + 1\n    k := k + 1\n    \
                   s := s * 100 + fold (fun t a => t + w a) 0 [1, 2]\n  s\ndef main : Int := f 2\n";
    refused(turns, CLOSURE);
    let mapped =
        "def f (n : Int) : Int :=\n  let mut k := n\n  let mut s := 0\n  for i in 0..3 do\n    \
                    let ys := map (fun a => a * k) [1, 2]\n    k := k + 1\n    \
                    s := s * 100 + ys[0] + ys[1]\n  s\ndef main : Int := f 2\n";
    same("mapped", mapped, "60912");
}

#[test]
fn the_remainder_of_floats_is_exact_or_refused() {
    let constant = |a: &str, b: &str| format!("def main : f64 := {a} % {b}\n");
    for (a, b, want) in [
        ("2.5", "0.1", 2.5 % 0.1),
        ("7.0", "0.7", 7.0 % 0.7),
        ("1e300", "7.5", 1e300 % 7.5),
    ] {
        same("rest", &constant(a, b), &format!("{want:?}"));
    }
    for ty in ["f64", "f32"] {
        let src = format!(
            "def rest (a : {ty}) (b : {ty}) : {ty} := a % b\ndef main : {ty} := rest 2.5 0.1\n"
        );
        refused(&src, "`%` on floats");
    }
}

/// A module with a fault gives 0. Without one the length would be the low 32
/// bits of the count.
#[test]
fn a_count_of_more_than_32_bits_is_a_fault() {
    let long = |of: &str, n: &str| {
        format!("def long (n : Nat) : Nat :=\n  let ⟨m, v⟩ := {of}\n  v.len\ndef main : Nat := long {n}\n")
    };
    for (of, name) in [
        ("zeros n", "zeros"),
        ("fill n 7", "fill"),
        ("fill n true", "bools"),
    ] {
        same(name, &long(of, "1000"), "1000");
        for n in ["4294967299", "536870913", "18446744073709551615"] {
            if let Some(got) = in_wasm(name, &long(of, n)) {
                assert_eq!(got, "0", "{of} {n}");
            }
        }
    }
}
