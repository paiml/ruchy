//! Functions as values, remainders of floats and long vectors in the module of
//! `ruchy wasm --direct`: what the interpreter gives, or refused by name.
//! Needs `RUCHY_WASMTIME` to run the modules; what is refused needs nothing.

use crate::four::lowered;
use ruchy::types::Ty;
use ruchy::vm::{self, Engine, Fault};

const TWO: &str = "def up (x : Int) : Int := x + 1\n\
                   def down (x : Int) : Int := x - 1\n\
                   def ap (g : Int -> Int) (x : Int) : Int := g x\n";
const CLOSURE: &str = "direct WASM does not yet support a `fun` that uses variables around it \
                       as a value, only a call of it, `map` and `fold`";

/// What `main` of the module gives and what its `__ruchy_fault` is after it,
/// if there is a `wasmtime` to run it. No call is counted as in progress then.
fn in_wasm(name: &str, src: &str) -> Option<(String, String)> {
    let module = lowered(src);
    let wasm = ruchy::wasm::emit_direct(&module, &[]);
    let wasm = wasm.unwrap_or_else(|e| panic!("{name}: {e}"));
    let wasmtime = std::env::var_os("RUCHY_WASMTIME");
    if wasmtime.is_none() && std::env::var_os("RUCHY_REQUIRE_WASMTIME").is_some() {
        panic!("RUCHY_WASMTIME is not set");
    }
    let main = module.fns.iter().find(|f| f.name == "main").expect("main");
    // A float comes as its bits: a printed one does not tell the sign of a NaN.
    let (ty, out, bits) = match main.ret {
        Ty::F64 => ("f64", "i64", "i64.reinterpret_f64"),
        Ty::F32 => ("f32", "i32", "i32.reinterpret_f32"),
        Ty::Bool => ("i32", "i32", "i32.const 0 i32.or"),
        _ => ("i64", "i64", "i64.const 0 i64.or"),
    };
    let of = format!("ruchy-values-{name}-{}", std::process::id());
    let file = |ext: &str| std::env::temp_dir().join(format!("{of}.{ext}"));
    let (wasm_file, harness) = (file("wasm"), file("wat"));
    std::fs::write(&wasm_file, wasm).expect("written");
    let wat = format!(
        r#"(module
  (import "m" "main" (func $main (result {ty})))
  (import "m" "__ruchy_fault" (global $fault (mut i32)))
  (import "m" "__ruchy_depth" (global $depth (mut i32)))
  (func (export "check") (result {out} i32 i32)
    call $main {bits} (global.get $fault) (global.get $depth)))"#
    );
    std::fs::write(&harness, wat).expect("written");
    let ran = std::process::Command::new(wasmtime?)
        .args(["run", "-W", "nan-canonicalization=n", "--preload"])
        .arg(format!("m={}", wasm_file.display()))
        .args(["--invoke", "check"])
        .arg(&harness)
        .output()
        .expect("wasmtime runs");
    for file in [&wasm_file, &harness] {
        std::fs::remove_file(file).expect("removed");
    }
    let err = String::from_utf8_lossy(&ran.stderr);
    assert!(ran.status.success(), "{name}: {err}");
    let out = String::from_utf8_lossy(&ran.stdout);
    let [value, fault, "0"] = out.lines().collect::<Vec<_>>()[..] else {
        panic!("{name}: a value, a fault and a depth of 0, not {out}");
    };
    Some((value.to_string(), fault.to_string()))
}

/// The interpreter ends with a fault, and the module with the number of it.
fn faults(name: &str, src: &str) {
    let given = vm::run_with(&lowered(src), &mut Vec::new(), Engine::Interpreter);
    let want = match given.expect_err(name) {
        Fault::Overflow => 1,
        Fault::DivideByZero => 2,
        Fault::Index { .. } => 3,
        Fault::Depth => 4,
        Fault::Requires(_) | Fault::Ensures(_) => 6,
        Fault::Registers => 7,
        other => panic!("{name}: {other}"),
    };
    if let Some(got) = in_wasm(name, src) {
        assert_eq!(got, ("0".to_string(), want.to_string()), "{name}");
    }
}

/// The same as the interpreter, and that is `want`. The two write the same
/// float in different ways.
fn same(name: &str, src: &str, want: &str) {
    let given = vm::run_with(&lowered(src), &mut Vec::new(), Engine::Interpreter);
    assert_eq!(given.expect(name).to_string(), want, "{name}");
    let Some((got, fault)) = in_wasm(name, src) else {
        return;
    };
    assert_eq!(fault, "0", "{name}");
    if want.contains('.') || want == "NaN" {
        let want = want.parse::<f64>().expect("a float").to_bits();
        assert_eq!(got, (want as i64).to_string(), "{name}");
    } else {
        assert_eq!(got, want, "{name}");
    }
}

fn refused(src: &str, want: &str) {
    let why = ruchy::wasm::emit_direct(&lowered(src), &[]).expect_err(src);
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

/// A module with a fault gives 0.
#[test]
fn a_function_chosen_in_a_contract_is_the_right_one() {
    let program = |contract: &str| {
        format!(
            "{TWO}def f (c : Bool) (x : Int) : Int\n  {contract} := x\ndef main : Int := f true 10\n"
        )
    };
    let holds = [
        "requires (if c then up else down) x > 10",
        "ensures (if c then up else down) result > 10",
        "requires (if c then (fun a => a * 2) else (fun a => a * 0)) x > 10",
        "requires fold (fun s a => s + a) 0 (map (if c then up else down) [x]) > 10",
    ];
    for (i, contract) in holds.iter().enumerate() {
        same(&format!("holds{i}"), &program(contract), "10");
    }
    let broken = [
        "requires (if c then down else up) x > 10",
        "ensures (if c then down else up) result > 10",
    ];
    for (i, contract) in broken.iter().enumerate() {
        faults(&format!("broken{i}"), &program(contract));
    }
    refused(
        &program("requires (if c then (fun a => a + x) else up) 1 > 10"),
        CLOSURE,
    );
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
                // 5: no memory for so many.
                assert_eq!(got, ("0".to_string(), "5".to_string()), "{of} {n}");
            }
        }
    }
}

/// A value has one owner: a write to a vector or a record is not seen where it
/// was stored, handed on or taken from before.
#[test]
fn a_write_changes_no_other_value() {
    for (name, src, want) in SHARED {
        same(name, src, want);
    }
}

/// Each keeps a value in a second place and writes to one of the two.
const SHARED: &[(&str, &str, &str)] = &[
    (
        "tuple_in_loop",
        "def f (n : Nat) (c : Bool) : Int :=
  let mut v := [1, 2]
  let mut t := ([0, 0], 1)
  let mut s := 0
  for i in 0..n do
    v[1] := v[1] + 1
    v[0] := v[0] + 10
    s := s * 100 + t.0[0] + t.0[1]
    if c then
      t := (v, 2)
    else ()
  s * 100 + t.0[0]
def main : Int := f 3 true\n",
        "142531",
    ),
    (
        "vector_in_loop",
        "def f (n : Nat) : Int :=
  let mut v := [1, 2]
  let mut o := [[0, 0], [0, 0], [0, 0]]
  for i in 0..3 do
    v[0] := v[0] + 10
    o[i] := v
  o[0][0] * 10000 + o[1][0] * 100 + o[2][0]
def main : Int := f 3\n",
        "112131",
    ),
    (
        "tuple",
        "def f (n : Int) : Int :=
  let mut v := [n, 2]
  let t := (v, 2)
  v[0] := 50
  t.0[0] * 100 + v[0]
def main : Int := f 7\n",
        "750",
    ),
    (
        "element",
        "def f (n : Int) : Int :=
  let mut v := [n, 2]
  let mut o := [[0, 0], [0, 0]]
  o[0] := v
  v[0] := 50
  o[0][0] * 100 + v[0]
def main : Int := f 7\n",
        "750",
    ),
    (
        "list",
        "def f (n : Int) : Int :=
  let mut v := [n, 2]
  let o := [v, v]
  v[0] := 50
  o[0][0] * 100 + v[0]
def main : Int := f 7\n",
        "750",
    ),
    (
        "taken_out",
        "def f (n : Int) : Int :=
  let o := [[n, 2], [3, 4]]
  let mut u := o[0]
  u[0] := 50
  o[0][0] * 100 + u[0]
def main : Int := f 7\n",
        "750",
    ),
    (
        "field",
        "type R := { xs : Vec Int 2, k : Int }
def f (n : Int) : Int :=
  let mut v := [n, 2]
  let mut r : R := { xs := v, k := 1 }
  v[0] := 50
  r.xs := v
  v[0] := 60
  r.xs[0] * 100 + v[0]
def main : Int := f 7\n",
        "5060",
    ),
    (
        "variant",
        "type O := | N | S (Vec Int 2)
def f (n : Int) : Int :=
  let mut v := [n, 2]
  let o := S v
  v[0] := 50
  match o
    | N => 0
    | S w => w[0] * 100 + v[0]
def main : Int := f 7\n",
        "750",
    ),
    (
        "moved",
        "def f (n : Int) : Int :=
  let mut o := [[n, 2], [3, 4]]
  let p := o
  o[0][0] := 50
  p[0][0] * 100 + o[0][0]
def main : Int := f 7\n",
        "750",
    ),
    (
        "part",
        "def g (n : Int) : Int :=
  let mut v := [n, 2]
  let mut t := (v, 2)
  let u := t
  let mut a := t.0
  a[0] := 9
  v[0] := 50
  t.0[0] * 10000 + u.0[0] * 100 + a[0]
def main : Int := g 7\n",
        "70709",
    ),
    (
        "returned",
        "def id (v : Vec Int 2) : Vec Int 2 := v
def f (n : Int) : Int :=
  let v := [n, 2]
  let mut w := id v
  w[0] := 50
  v[0] * 100 + w[0]
def main : Int := f 7\n",
        "750",
    ),
    (
        "fold_result",
        "def f (n : Int) : Int :=
  let v := [n, 2]
  let mut w := fold (fun acc x => if x > 5 then [x, x] else acc) v [1, 2, 3]
  w[0] := 50
  v[0] * 100 + w[0]
def main : Int := f 7\n",
        "750",
    ),
    (
        "fold_first",
        "def f (n : Int) : Int :=
  let mut v := [n, 2]
  let r := fold (fun acc x => if x > 5 then [x, x] else acc) v [1, 2, 3]
  v[0] := 50
  r[0] * 100 + v[0]
def main : Int := f 7\n",
        "750",
    ),
    (
        "fill",
        "def f (n : Int) (m : Nat) : Int :=
  let mut v := [n, 2]
  let ⟨k, o⟩ := fill m v
  v[0] := 50
  let mut s := 0
  for i in 0..k do
    s := s * 100 + o[i][0]
  s * 100 + v[0]
def main : Int := f 7 2\n",
        "70750",
    ),
    (
        "record_returned",
        "type P := { x : Int, k : Int }
def idp (p : P) : P := p
def f (n : Int) : Int :=
  let p : P := { x := n, k := 1 }
  let mut q := idp p
  q.x := 50
  p.x * 100 + q.x
def main : Int := f 7\n",
        "750",
    ),
    (
        "record",
        "type P := { x : Int, k : Int }
def f (n : Int) : Int :=
  let mut p : P := { x := n, k := 1 }
  let t := (p, 1)
  let mut o := [p, p]
  p.x := 50
  o[1] := p
  p.x := 60
  t.0.x * 1000000 + o[0].x * 10000 + o[1].x * 100 + p.x
def main : Int := f 7\n",
        "7075060",
    ),
    (
        "inside_record",
        "type R := { xs : Vec Int 2, k : Int }
def f (n : Int) : Int :=
  let mut r : R := { xs := [n, 2], k := 1 }
  let q := r
  r.xs[0] := 50
  q.xs[0] * 100 + r.xs[0]
def main : Int := f 7\n",
        "750",
    ),
    (
        "by_value",
        "def ap (g : Vec Int 2 -> Vec Int 2) (v : Vec Int 2) : Int :=
  let mut w := g v
  w[0] := 50
  v[0] * 100 + w[0]
def id (v : Vec Int 2) : Vec Int 2 := v
def main : Int := ap id [7, 2]\n",
        "750",
    ),
    (
        "recursive",
        "def two (v : Vec Int 2) (n : Nat) : Vec Int 2 := if n == 0 then v else two v (n - 1)
def f (n : Int) : Int :=
  let v := [n, 2]
  let mut w := two v 3
  w[0] := 50
  v[0] * 100 + w[0]
def main : Int := f 7\n",
        "750",
    ),
    (
        "mapped",
        "def f (n : Int) (m : Nat) : Int :=
  let v := [n, 2]
  let o := map (fun x => v) [1, 2]
  let mut w := o[0]
  w[0] := 50
  v[0] * 10000 + o[1][0] * 100 + w[0]
def main : Int := f 7 2\n",
        "70750",
    ),
    (
        "used_by_a_fun",
        "def f (n : Int) : Int :=
  let v := [n, 2]
  let w := fun a => v[0] + a
  let mut u := v
  u[0] := 50
  w 1 * 100 + u[0]
def main : Int := f 7\n",
        "850",
    ),
    (
        "element_of_a_map",
        "def set (v : Vec Int 2) : Int :=
  let mut u := v
  u[0] := 50
  u[0]
def f (n : Int) : Int :=
  let o := [[n, 2], [3, 4]]
  let s := map set o
  o[0][0] * 100 + s[0]
def main : Int := f 7\n",
        "750",
    ),
    (
        "part_returned_from_dead_tuple",
        "type P := { x : Int, k : Int }
def first (t : (P, Int)) : P := t.0
def f (n : Int) : Int :=
  let p : P := { x := n, k := 1 }
  let t := (p, 2)
  let mut q := first t
  q.x := 50
  p.x * 100 + q.x
def main : Int := f 7\n",
        "750",
    ),
    (
        "fold_returns_captured_vec",
        "def f (n : Int) : Int :=
  let u := [n, 2]
  let v := [1, 2]
  let mut w := fold (fun acc x => u) v [1, 2]
  w[0] := 50
  u[0] * 100 + w[0]
def main : Int := f 7\n",
        "750",
    ),
    (
        "fold_returns_element_vec",
        "def f (n : Int) : Int :=
  let xs := [[1, 2], [n, 4]]
  let mut w := fold (fun acc x => x) [0, 0] xs
  w[0] := 50
  xs[1][0] * 100 + w[0]
def main : Int := f 7\n",
        "750",
    ),
    (
        "idp_in_loop_when_arg_still_live",
        "type P := { x : Int, k : Int }
def idp (p : P) : P := p
def f (n : Int) : Int :=
  let p : P := { x := n, k := 1 }
  let mut s := 0
  for i in 0..3 do
    let mut q := idp p
    q.x := 50
    s := s * 10 + p.x
  s
def main : Int := f 7\n",
        "777",
    ),
    (
        "idp_on_aliased_branch_in_loop",
        "type P := { x : Int, k : Int }
def idp (p : P) : P := p
def f (n : Int) : Int :=
  let mut q : P := { x := n, k := 1 }
  let mut saved : P := { x := 0, k := 0 }
  for i in 0..2 do
    if i == 1 then
      let mut r := idp q
      r.x := 50
    else
      saved := q
  saved.x * 100 + q.x
def main : Int := f 7\n",
        "707",
    ),
    (
        "fold_param_fn_interprocedural",
        "type P := { x : Int, k : Int }
def mk_p (n : Int) : P := { x := n, k := 1 }
def run_fold (g : Int -> P) : P :=
  fold (fun acc x => g x) { x := 0, k := 0 } [7, 7]
def main : Int :=
  let mut w := run_fold mk_p
  w.x := 50
  w.x * 10 + w.k\n",
        "501",
    ),
    (
        "fold_over_vec_of_fns",
        "type P := { x : Int, k : Int }
def mk_p (n : Int) : P := { x := n, k := 1 }
def main : Int :=
  let fs := [mk_p]
  let mut w := fold (fun acc h => h 7) { x := 0, k := 0 } fs
  w.x := 50
  w.x * 10 + w.k\n",
        "501",
    ),
];

/// Capturing closures nested in `fold`, passed to a helper, or stored in a vector
/// are refused by Direct WASM rather than silently aliasing captured records.
#[test]
fn capturing_closures_in_fold_are_refused() {
    for src in [
        "type P := { x : Int, k : Int }
def f (n : Int) : Int :=
  let p : P := { x := n, k := 1 }
  let g := fun x => p
  let mut w := fold (fun acc x => g x) { x := 0, k := 0 } [1, 2]
  w.x := 50
  p.x * 100 + w.x
def main : Int := f 7\n",
        "type P := { x : Int, k : Int }
def run_fold (g : Int -> P) : P :=
  fold (fun acc x => g x) { x := 0, k := 0 } [1, 2]
def f (n : Int) : Int :=
  let p : P := { x := n, k := 1 }
  let mut w := run_fold (fun x => p)
  w.x := 50
  p.x * 100 + w.x
def main : Int := f 7\n",
        "type P := { x : Int, k : Int }
def f (n : Int) : Int :=
  let p : P := { x := n, k := 1 }
  let g := fun x => p
  let mut w := fold (fun acc h => h 0) { x := 0, k := 0 } [g]
  w.x := 50
  p.x * 100 + w.x
def main : Int := f 7\n",
    ] {
        refused(src, CLOSURE);
    }
}

/// The memory is never freed, so a write in a loop must not copy each time.
#[test]
fn a_value_with_one_owner_is_written_in_place() {
    for (name, src, want) in OWNED {
        same(name, src, want);
    }
}

/// Each needs more than the 4 MiB of the module if a write copies too often.
const OWNED: &[(&str, &str, &str)] = &[
    (
        "made_by_a_helper",
        "type P := { x : Int, y : Int }
def mk (n : Int) : P :=
  let mut p : P := { x := n, y := 0 }
  p.y := 1
  p
def main : Int :=
  let mut q := mk 0
  for i in 0..270000 do
    q.x := q.x + 1
  q.x\n",
        "270000",
    ),
    (
        "changed_by_a_helper",
        "type P := { x : Int, y : Int }
def step (p : P) : P :=
  let mut q := p
  q.y := q.y + 1
  q
def main : Int :=
  let p : P := { x := 0, y := 0 }
  let mut q := step p
  for i in 0..270000 do
    q.x := q.x + 1
  q.x * 100 + p.x * 10 + p.y\n",
        "27000000",
    ),
    (
        "kept_by_fold",
        "type P := { x : Int, y : Int }
def main : Int :=
  let p : P := { x := 0, y := 0 }
  let mut q := fold (fun acc x => if x > 1 then acc else acc) p [1, 2]
  for i in 0..270000 do
    q.x := q.x + 1
  q.x * 100 + p.x\n",
        "27000000",
    ),
    (
        "long_vector",
        "def mk (n : Nat) : Vec Int ? :=
  let ⟨k, z⟩ := zeros n
  let mut v := map (fun x => 0) z
  for i in 0..n do
    v[i] := 1
  v
def main : Int :=
  let mut v := mk 180000
  v[0] := 5
  v[0] * 10 + v[1]\n",
        "51",
    ),
    (
        "copied_once",
        "type P := { x : Int, y : Int }
def main : Int :=
  let p : P := { x := 0, y := 7 }
  let mut q := p
  for i in 0..270000 do
    q.x := q.x + 1
  q.x * 100 + p.x + q.y\n",
        "27000007",
    ),
    (
        "returned_unchanged",
        "type P := { x : Int, y : Int }
def idp (p : P) : P := p
def main : Int :=
  let mut s := 0
  for i in 0..170000 do
    let p : P := { x := 1, y := 0 }
    let mut q := idp p
    q.x := q.x + 1
    s := s + q.x
  s\n",
        "340000",
    ),
    (
        "returned_unchanged_rebound",
        "type P := { x : Int, y : Int, z : Int }
def idp (p : P) : P := p
def main : Int :=
  let mut q : P := { x := 0, y := 1, z := 2 }
  for i in 0..180000 do
    q := idp q
    q.x := q.x + 1
  q.x\n",
        "180000",
    ),
    (
        "long_vector_from_fold",
        "def mk (n : Nat) : Vec Int ? :=
  let ⟨k, z⟩ := zeros n
  let mut v := map (fun x => 0) z
  for i in 0..n do
    v[i] := 1
  v
def main : Int :=
  let v := mk 180000
  let mut w := fold (fun acc x => if x > 5 then [x] else acc) v [1, 2, 3]
  w[0] := 5
  w[0] * 10 + w[1]\n",
        "51",
    ),
    (
        "record_in_loop",
        "type P := { x : Int, y : Int }
def mk (n : Int) : P := { x := n, y := 0 }
def main : Int :=
  let mut s := 0
  for i in 0..3 do
    let mut q := mk 0
    for j in 0..100000 do
      q.x := q.x + 1
    s := s + q.x
  s\n",
        "300000",
    ),
    (
        "shared_record_in_loop",
        "type P := { x : Int, y : Int }
def main : Int :=
  let p : P := { x := 0, y := 7 }
  let mut s := 0
  for i in 0..3 do
    let mut q := p
    for j in 0..100000 do
      q.x := q.x + 1
    s := s + q.x
  s * 100 + p.x + p.y\n",
        "30000007",
    ),
];

/// A contract runs in the registers of its function: what it writes is its
/// own, not the caller's and not what is returned.
#[test]
fn a_contract_changes_nothing_that_is_held_elsewhere() {
    let clause = |of: &str, set: &str| {
        format!("if true then\n      let mut u := {of}\n      {set}\n    else false")
    };
    let vector = "u[0] := 99\n      u[0] == 99";
    let record = "u.x := 99\n      u.x == 99";
    let given = format!(
        "def mk (n : Int) : Vec Int 2 := [n, 2]\n\
         def f (v : Vec Int 2) : Int\n    requires {} := v[0]\n\
         def main : Int :=\n  let xs := mk 7\n  let a := f xs\n  xs[0] * 100 + a\n",
        clause("v", vector)
    );
    same("given", &given, "707");
    let part = format!(
        "type P := {{ x : Int, y : Int }}\n\
         def f (p : P) : Int\n    requires {} := p.x\n\
         def main : Int :=\n  let p : P := {{ x := 7, y := 1 }}\n  let a := f p\n  p.x * 100 + a\n",
        clause("p", record)
    );
    same("part", &part, "707");
    let result = format!(
        "def f (n : Int) : Vec Int 2\n    ensures {} := [n, 2]\n\
         def main : Int := (f 7)[0]\n",
        clause("result", vector)
    );
    same("result", &result, "7");
    let result = format!(
        "type P := {{ x : Int, y : Int }}\n\
         def f (n : Int) : P\n    ensures {} := {{ x := n, y := 1 }}\n\
         def main : Int := (f 7).x\n",
        clause("result", record)
    );
    same("result-part", &result, "7");
    let own = "def f (x : Int) : Int\n    requires if true then\n      let mut v := [x, 2]\n      \
               let w := v\n      v[0] := 99\n      w[0] == 99\n    else false := x\n\
               def main : Int := f 7\n";
    faults("own", own);
}

/// Two variants of one type can have different fields: `None` is at the very
/// end of the memory here, and nothing after it is read.
#[test]
fn fields_are_compared_only_of_the_same_variant() {
    let src = "type Box := { v : Option Int, tag : Int }\n\
               def main : Int :=\n  let a : Box := { v := Some 42, tag := 0 }\n  \
                 let mut b : Box := { v := Some 0, tag := 0 }\n  \
                 let c : Box := { v := Some 42, tag := 0 }\n  let ⟨k, pad⟩ := fill 8176 0\n  \
                 b.v := None\n  \
                 (if a == b then 10 else 0) + (if a == c then 1 else 0) + pad[0]\n";
    same("apart", src, "1");
}

/// The registers of the calls in progress are counted where they can be too
/// many before `MAX_CALL_DEPTH` is reached, and only there.
#[test]
fn too_many_registers_are_a_fault() {
    let wide = |calls: &str, n: u32| {
        let row = vec!["0"; 200].join(", ");
        let rows: String = (0..50)
            .map(|k| format!("    let v{k} := [{row}]\n"))
            .collect();
        format!(
            "def f (n : Int) : Int :=\n  if false then\n{rows}    0\n  else\n    \
             if n == 0 then 0 else {calls}\ndef main : Int := f {n}\n"
        )
    };
    same("room", &wide("1 + f (n - 1)", 1500), "1500");
    faults("full", &wide("1 + f (n - 1)", 1700));
    // What a call held is free again after it.
    same(
        "again",
        &wide("1 + 0 * f (n / 100) + f (n - 1)", 1500),
        "1500",
    );
    let globals = |src: &str| {
        let wasm = ruchy::wasm::emit_direct(&lowered(src), &[]).expect("a module");
        let at = wasm.windows(4).position(|w| w[0] == 6 && w[3] == 0x7f);
        wasm[at.expect("the section of the globals") + 2]
    };
    assert_eq!(globals(&wide("1 + f (n - 1)", 1)), 4);
    assert_eq!(globals(&wide("1", 1)), 3);
    assert_eq!(
        globals(
            "def f (n : Int) : Int := if n == 0 then 0 else f (n - 1)\ndef main : Int := f 9\n"
        ),
        3
    );
}

/// With no memory left for its result, `threefry` ends as any other operation.
#[test]
fn a_fault_in_a_helper_ends_the_call() {
    let src = "def main : Nat :=\n  let k : Vec Nat 4 := [1, 2, 3, 4]\n  \
               let ⟨n, pad⟩ := zeros 524280\n  let out := threefry k k\n  out.len\n";
    if let Some(got) = in_wasm("helper", src) {
        assert_eq!(got, ("0".to_string(), "5".to_string()));
    }
}

/// A module has some names for itself, and no module has two of one name.
#[test]
fn a_name_the_module_has_is_no_name_to_export() {
    let src = "def memory : Int := 42\ndef main : Int := memory\n";
    same("memory", src, "42");
    let why = ruchy::wasm::emit_direct(&lowered(src), &["memory"]).expect_err(src);
    assert!(why.contains("`memory`"), "{why}");
}
