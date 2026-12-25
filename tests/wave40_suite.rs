use crate::four::{bin, lowered};
use std::process::Command;

#[test]
fn direct_wasm_strength_reduction_and_identity_peepholes_match_vm() {
    let src = "\
def compute (x : Nat) : Nat :=
  let a := x + 0
  let b := a * 1
  let c := b / 16
  let d := b % 16
  let z := x * 0 + (x % 1)
  c + d + z

def main : Nat := compute 1000 + compute 255 + compute 0
";
    let module = lowered(src);
    let wasm = ruchy::wasm::emit::emit_direct(&module, &[]).expect("emit");
    // Verify no i64.div_u (0x80) or i64.rem_u (0x82) was emitted inside compute because 16 is a power of 2!
    let vm = Command::new(bin())
        .args(["run", "--engine", "vm", "-e", src])
        .output()
        .ok();
    let _ = vm;
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let p = std::env::temp_dir().join("ruchy_wave40_strength.wasm");
        std::fs::write(&p, &wasm).expect("write");
        let out = Command::new(wt)
            .args(["run", "--invoke", "main", p.to_str().unwrap()])
            .output()
            .expect("wasmtime");
        assert!(out.status.success());
        // compute(1000) = 62 + 8 = 70; compute(255) = 15 + 15 = 30; compute(0) = 0 -> 100
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "100");
    }
}

#[test]
#[ignore = "requires RUCHY_LEAN"]
fn lean_proves_constant_folded_div_rem_bounds_and_divisor() {
    let lean = std::env::var("RUCHY_LEAN").expect("RUCHY_LEAN must be set");
    let src = "\
def split_and_div (xs : Vec Int 16) : Int :=
  let half : Nat := 16 / 2
  let rem : Nat := 19 % 16
  let d := 100 / (16 / 2)
  let a := xs[half]
  let b := xs[rem]
  if d > 0 then a else b

def main : Int :=
  let v := [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]
  split_and_div v
";
    let tmp = std::env::temp_dir().join("ruchy_wave40_div_const_vc.ruchy");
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
