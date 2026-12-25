use crate::four::bin;
use std::process::Command;

#[test]
fn direct_wasm_tree_shaking_eliminates_dead_functions_byte_for_byte() {
    let base_src = "\
def live_helper (x : Int) : Int := x * 3 + 1
def main : Int := live_helper 13
";
    let bloated_src = "\
def live_helper (x : Int) : Int := x * 3 + 1
def dead_math (a : Int) (b : Int) : Int :=
  let mut s := a
  for i in 0..50 do
    s := s + b * i
  s
def dead_io : Result Nat IoError := print \"dead\"
def main : Int := live_helper 13
";
    let m1 = ruchy::lower::lower(
        &ruchy::check::check(&ruchy::parse::parse(base_src).expect("parse base"))
            .expect("check base"),
    );
    let m2 = ruchy::lower::lower(
        &ruchy::check::check(&ruchy::parse::parse(bloated_src).expect("parse bloated"))
            .expect("check bloated"),
    );
    let w1 = ruchy::wasm::emit::emit_direct(&m1, &[]).expect("emit base");
    let w2 = ruchy::wasm::emit::emit_direct(&m2, &[]).expect("emit bloated");
    assert_eq!(w1, w2, "dead functions must emit 0 bytes in direct WASM");
}

#[test]
#[ignore = "requires RUCHY_LEAN"]
fn lean_proves_tuple_param_and_call_return_bounds() {
    let lean = std::env::var("RUCHY_LEAN").expect("RUCHY_LEAN must be set");
    let src = "\
def make_pair : (Vec Int 8, Fin 8) :=
  let v := [10, 20, 30, 40, 50, 60, 70, 80]
  (v, fin v 3)

def read_param (p : (Vec Int 8, Fin 8)) : Int :=
  p.0[nat p.1]

def read_call : Int :=
  let p := make_pair
  p.0[nat p.1]

def main : Int := read_call
";
    let tmp = std::env::temp_dir().join("ruchy_wave37_tuple_vc.ruchy");
    std::fs::write(&tmp, src).expect("write");
    let out = Command::new(bin())
        .env("RUCHY_LEAN", &lean)
        .args(["prove", "--strict", tmp.to_str().unwrap()])
        .output()
        .expect("prove");
    assert!(
        out.status.success(),
        "Lean prove --strict failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}
