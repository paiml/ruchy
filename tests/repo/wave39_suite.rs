use crate::four::{lowered, proof_says};
use std::process::Command;

#[test]
fn direct_wasm_constant_if_eliminates_dead_branch() {
    let dead_branch_src = "\
def main : Int :=
  let flag := true && !false
  if flag then
    42
  else
    let mut s := 0
    for i in 0..100 do
      s := s + i * i + 7
    s
";
    let module = lowered(dead_branch_src);
    let wasm = ruchy::wasm::emit::emit_direct(&module, &[]).expect("emit");
    // Compare against an identical program with a dynamic condition so the dead loop is NOT folded:
    let dyn_src = "\
def pick (flag : Bool) : Int :=
  if flag then
    42
  else
    let mut s := 0
    for i in 0..100 do
      s := s + i * i + 7
    s
def main : Int := pick true
";
    let d_mod = ruchy::lower::lower(
        &ruchy::check::check(&ruchy::parse::parse(dyn_src).expect("parse dyn")).expect("check dyn"),
    );
    let d_wasm = ruchy::wasm::emit::emit_direct(&d_mod, &[]).expect("emit dyn");
    assert!(
        wasm.len() + 60 < d_wasm.len(),
        "constant-folded dead branch ({} B) must be >60 B smaller than dynamic ({} B)",
        wasm.len(),
        d_wasm.len()
    );
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let p = std::env::temp_dir().join("ruchy_wave39_const_if.wasm");
        std::fs::write(&p, &wasm).expect("write");
        let out = Command::new(wt)
            .args(["run", "--invoke", "main", p.to_str().unwrap()])
            .output()
            .expect("wasmtime");
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "42");
    }
}

#[test]
#[ignore = "requires RUCHY_LEAN"]
fn lean_proves_interprocedural_ensures_bounds_and_div_nonzero() {
    std::env::var_os("RUCHY_LEAN").expect("RUCHY_LEAN");
    let src = "\
def clamp_idx (x : Nat) (n : Nat) : Nat
  requires n > 0
  ensures result < n :=
  if x < n then x else n - 1

def pos_denom (x : Int) : Int
  ensures result > 0 :=
  if x > 0 then x else 1

def safe_read (xs : Vec Int 8) (x : Nat) : Int :=
  let i := clamp_idx x 8
  xs[i]

def safe_div (a : Int) (b : Int) : Int
  requires a >= 0 && a <= 1000 :=
  a / pos_denom b

def main : Int :=
  let v := [10, 20, 30, 40, 50, 60, 70, 80]
  safe_div (safe_read v 99) (-5)
";
    proof_says(src, "safe_read#0 an index is inside its vector: proven");
    proof_says(
        src,
        "safe_div#1 the divisor of a `/` is not zero, and the result fits: proven",
    );
}
