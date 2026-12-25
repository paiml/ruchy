//! Wave 9+10 (v5.14.0): Direct WASM Vec<Int>/Vec<Nat> `/` & `%` + Vec<T> `==`/`!=`,
//! 13th & 14th flagship sims (Lattice Boltzmann 1D, Kalman 1D), `lean --only`,
//! and Lean both-negative product positivity (`x < 0 /\ y < 0 -> 0 < x * y`).

use crate::four::proof_says;
use ruchy::check::check;
use ruchy::cli;
use ruchy::lower::lower;
use ruchy::parse::parse;
use ruchy::wasm::emit;
use std::process::Command;

#[test]
fn wasm_vec_div_rem_and_structural_eq_ne_parity() {
    let src = r#"
def main : Int :=
  let a : Vec Int 3 := [20, 17, 100]
  let b : Vec Int 3 := [4, 5, 9]
  let q : Vec Int 3 := a / b
  let r : Vec Int 3 := a % b
  let ok1 : Bool := q == [5, 3, 11]
  let ok2 : Bool := r != [0, 0, 0]
  if ok1 then (if ok2 then q[0] + r[1] + r[2] else -1) else -2
"#;
    let prog = parse(src).expect("parse");
    let checked = check(&prog).expect("check");
    let module = lower(&checked);
    let wasm = emit::emit_direct(&module, &[]).expect("direct wasm");
    assert!(wasm.len() < 4096);

    let Ok(wasmtime) = std::env::var("RUCHY_WASMTIME") else {
        return;
    };
    let tmp = std::env::temp_dir().join("ruchy_w9_div_eq.wasm");
    std::fs::write(&tmp, &wasm).unwrap();
    let out = Command::new(&wasmtime)
        .args(["--invoke", "main"])
        .arg(&tmp)
        .output()
        .expect("wasmtime");
    let _ = std::fs::remove_file(&tmp);
    assert!(out.status.success());
    assert_eq!(String::from_utf8(out.stdout).unwrap().trim(), "8");

    // Div by zero in Vec<Int> must fault (return 0 early)
    let div0 = r#"
def main : Int :=
  let a : Vec Int 2 := [10, 20]
  let b : Vec Int 2 := [2, 0]
  let c : Vec Int 2 := a / b
  c[0] + 99
"#;
    let p2 = parse(div0).expect("parse");
    let c2 = check(&p2).expect("check");
    let m2 = lower(&c2);
    let w2 = emit::emit_direct(&m2, &[]).expect("direct wasm");
    let tmp2 = std::env::temp_dir().join("ruchy_w9_div0.wasm");
    std::fs::write(&tmp2, &w2).unwrap();
    let out2 = Command::new(&wasmtime)
        .args(["--invoke", "main"])
        .arg(&tmp2)
        .output()
        .expect("wasmtime");
    let _ = std::fs::remove_file(&tmp2);
    assert!(out2.status.success());
    assert_eq!(String::from_utf8(out2.stdout).unwrap().trim(), "0");
}

#[test]
fn cli_lean_only_filters_obligations_in_json() {
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = cli::run(
        &[
            "lean".to_string(),
            "--only".to_string(),
            "kalman_gain".to_string(),
            "--format".to_string(),
            "json".to_string(),
            "examples/wasm/kalman_1d.ruchy".to_string(),
        ],
        &mut out,
        &mut err,
    );
    let stdout = String::from_utf8(out).unwrap();
    assert_eq!(code, 0, "lean --only failed: {stdout}");
    assert!(stdout.contains("\"obligations\":0"), "{stdout}");
}

#[test]
#[ignore = "requires RUCHY_LEAN"]
fn lean_proves_both_negative_product_div_nonzero() {
    std::env::var_os("RUCHY_LEAN").expect("RUCHY_LEAN");
    let src = r#"
def neg_quad (a : Int) (b : Int) : Int :=
  if a < 0 then
    if a > -1000 then
      if b < 0 then
        if b > -1000 then
          let p : Int := a * b
          1000 / p
        else 0
      else 0
    else 0
  else 0

def main : Int := neg_quad (-4) (-5)
"#;
    proof_says(
        src,
        "neg_quad#3 the divisor of a `/` is not zero, and the result fits: proven",
    );
}

#[test]
#[ignore = "requires RUCHY_LEAN"]
fn lean_proves_mixed_sign_product_div_nonzero() {
    std::env::var_os("RUCHY_LEAN").expect("RUCHY_LEAN");
    let src = r#"
def mixed_quad (a : Int) (b : Int) : Int :=
  if a < 0 then
    if a > -1000 then
      if b > 0 then
        if b < 1000 then
          let p : Int := a * b
          1000 / p
        else 0
      else 0
    else 0
  else 0

def main : Int := mixed_quad (-4) 5
"#;
    proof_says(
        src,
        "mixed_quad#2 the divisor of a `/` is not zero, and the result fits: proven",
    );
}
