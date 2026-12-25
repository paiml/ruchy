use crate::four::bin;
use std::process::Command;

#[test]
#[ignore = "requires RUCHY_LEAN"]
fn lean_proves_symbolic_self_cancel_and_reflexive_dead_branch() {
    let lean = std::env::var("RUCHY_LEAN").expect("RUCHY_LEAN must be set");
    let src = "\
def self_safe (xs : Vec Int 4) (x : Nat) : Int :=
  let zero := x - x
  if x != x then
    xs[99]
  else
    xs[zero]

def main : Int :=
  let v := [10, 20, 30, 40]
  self_safe v 7
";
    let tmp = std::env::temp_dir().join("ruchy_wave44_refl_vc.ruchy");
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
