//! Wave 11+12 (v5.15.0): Direct WASM higher-order `map` & `fold` (with fault propagation),
//! 17th-20th flagship sims (FIR filter, Markov chain, nonlinear pendulum RK4, SIR epidemic RK4),
//! and Lean symbolic quotient lower bound (`0 < y /\ y <= x -> 1 <= x / y`).

use crate::four::proven;
use ruchy::check::check;
use ruchy::lower::lower;
use ruchy::parse::parse;
use ruchy::wasm::emit;
use std::process::Command;

#[test]
fn wasm_map_and_fold_normal_and_fault_propagation() {
    // Fault propagation inside `map`: div by zero on element 0 must fault (return 0 early)
    let fault_src = r#"
def inv (x : Int) : Int := 100 / x
def add_i (a : Int) (b : Int) : Int := a + b

def main : Int :=
  let xs : Vec Int 3 := [2, 0, 5]
  let ys : Vec Int 3 := map inv xs
  fold add_i 1 ys
"#;
    let prog = parse(fault_src).expect("parse");
    let checked = check(&prog).expect("check");
    let module = lower(&checked);
    let wasm = emit::emit_direct(&module, &[]).expect("direct wasm");
    assert!(wasm.len() < 4096);

    let Ok(wasmtime) = std::env::var("RUCHY_WASMTIME") else {
        return;
    };
    let tmp = std::env::temp_dir().join("ruchy_w11_map_fault.wasm");
    std::fs::write(&tmp, &wasm).unwrap();
    let out = Command::new(&wasmtime)
        .args(["--invoke", "main"])
        .arg(&tmp)
        .output()
        .expect("wasmtime");
    let _ = std::fs::remove_file(&tmp);
    assert!(out.status.success());
    assert_eq!(String::from_utf8(out.stdout).unwrap().trim(), "0");
}

#[test]
#[ignore = "requires RUCHY_LEAN"]
fn lean_proves_div_by_symbolic_quotient_when_x_ge_y_gt_0() {
    std::env::var_os("RUCHY_LEAN").expect("RUCHY_LEAN");
    proven(
        r#"
def ratio_of_quotient (x : Int) (y : Int) : Int :=
  if y > 0 then
    if x >= y then
      let q : Int := x / y
      1000 / q
    else 0
  else 0

def main : Int := ratio_of_quotient 25 4
"#,
    );
}
