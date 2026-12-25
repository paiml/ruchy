use crate::four::bin;
use std::process::Command;

#[test]
fn direct_wasm_f64_constant_folding_is_bit_exact_and_smaller() {
    let folded_src = "\
def main : f64 :=
  let dt := 0.01
  let h := 0.5 * dt
  let w := dt / 6.0
  let beta := 8.0 / 3.0
  h + w + beta
";
    let dyn_src = "\
def calc (dt : f64) (a : f64) (b : f64) : f64 :=
  let h := 0.5 * dt
  let w := dt / 6.0
  let beta := a / b
  h + w + beta
def main : f64 := calc 0.01 8.0 3.0
";
    let m1 = ruchy::lower::lower(
        &ruchy::check::check(&ruchy::parse::parse(folded_src).expect("parse")).expect("check"),
    );
    let m2 = ruchy::lower::lower(
        &ruchy::check::check(&ruchy::parse::parse(dyn_src).expect("parse")).expect("check"),
    );
    let w1 = ruchy::wasm::emit::emit_direct(&m1, &[]).expect("emit folded");
    let w2 = ruchy::wasm::emit::emit_direct(&m2, &[]).expect("emit dyn");
    assert!(
        w1.len() < w2.len(),
        "f64-folded module ({} B) must be smaller than dynamic ({} B)",
        w1.len(),
        w2.len()
    );
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let p1 = std::env::temp_dir().join("ruchy_wave43_f64_folded.wasm");
        let p2 = std::env::temp_dir().join("ruchy_wave43_f64_dyn.wasm");
        std::fs::write(&p1, &w1).expect("write");
        std::fs::write(&p2, &w2).expect("write");
        let o1 = Command::new(&wt)
            .args(["run", "--invoke", "main", p1.to_str().unwrap()])
            .output()
            .expect("wasmtime1");
        let o2 = Command::new(&wt)
            .args(["run", "--invoke", "main", p2.to_str().unwrap()])
            .output()
            .expect("wasmtime2");
        assert!(o1.status.success() && o2.status.success());
        let f1: f64 = String::from_utf8_lossy(&o1.stdout).trim().parse().unwrap();
        let f2: f64 = String::from_utf8_lossy(&o2.stdout).trim().parse().unwrap();
        assert_eq!(
            f1.to_bits(),
            f2.to_bits(),
            "f64 folding must be IEEE-754 bit-exact"
        );
    }
}

#[test]
#[ignore = "requires RUCHY_LEAN"]
fn lean_proves_negated_constant_bool_dead_branch_vacuously() {
    let lean = std::env::var("RUCHY_LEAN").expect("RUCHY_LEAN must be set");
    let src = "\
def pick_not (xs : Vec Int 4) : Int :=
  if !(16 / 2 == 8) then
    xs[99]
  else
    xs[1]

def main : Int :=
  let v := [10, 20, 30, 40]
  pick_not v
";
    let tmp = std::env::temp_dir().join("ruchy_wave43_not_vc.ruchy");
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
