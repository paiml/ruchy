use crate::four::bin;
use std::process::Command;

#[test]
fn direct_wasm_folds_integer_arithmetic_into_comparison_and_dead_branch() {
    let folded_src = "\
def main : Int :=
  let n := (16 / 2) + 4 - 2
  if n == 10 then
    99
  else
    let mut s := 0
    for i in 0..80 do
      s := s + i * 3 + 1
    s
";
    let dyn_src = "\
def pick (n : Int) : Int :=
  if n == 10 then
    99
  else
    let mut s := 0
    for i in 0..80 do
      s := s + i * 3 + 1
    s
def main : Int := pick 10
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
        w1.len() + 60 < w2.len(),
        "const-folded branch ({} B) must be >60 B smaller than dynamic ({} B)",
        w1.len(),
        w2.len()
    );
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let p = std::env::temp_dir().join("ruchy_wave41_fold.wasm");
        std::fs::write(&p, &w1).expect("write");
        let out = Command::new(wt)
            .args(["run", "--invoke", "main", p.to_str().unwrap()])
            .output()
            .expect("wasmtime");
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "99");
    }
}

#[test]
#[ignore = "requires RUCHY_LEAN"]
fn lean_proves_negated_literal_folding_bounds() {
    let lean = std::env::var("RUCHY_LEAN").expect("RUCHY_LEAN must be set");
    let src = "\
def neg_div (a : Int) : Int
  requires a >= 0 && a <= 100 :=
  let d := (-5) + 10
  a / d

def main : Int := neg_div 50
";
    let tmp = std::env::temp_dir().join("ruchy_wave41_neg_vc.ruchy");
    std::fs::write(&tmp, src).expect("write");
    let out = Command::new(bin())
        .env("RUCHY_LEAN", &lean)
        .args(["prove", tmp.to_str().unwrap()])
        .output()
        .expect("prove");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "Lean prove failed:\nstdout: {stdout}\nstderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        stdout.contains("neg_div#3 the divisor of a `/` is not zero, and the result fits: proven"),
        "expected neg_div#3 proven via negated literal folding:\n{stdout}"
    );
}
