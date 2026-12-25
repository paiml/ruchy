use crate::four::bin;
use std::process::Command;

#[test]
#[ignore = "requires RUCHY_LEAN"]
fn lean_proves_dead_branch_vacuously_via_literal_comparison_folding() {
    let lean = std::env::var("RUCHY_LEAN").expect("RUCHY_LEAN must be set");
    let src = "\
def pick_safe (xs : Vec Int 4) : Int :=
  if 16 / 2 == 8 then
    xs[2]
  else
    xs[99]

def main : Int :=
  let v := [10, 20, 30, 40]
  pick_safe v
";
    let tmp = std::env::temp_dir().join("ruchy_wave42_cmp_vc.ruchy");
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
