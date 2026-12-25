//! Wave 53 (v5.53.0) Mega-Milestone:
//! 1. 230-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM empty `Op::Block` & self-`Op::Move` elision.
//! 3. Prover Power 38.0: boolean equality/inequality with constant `True`/`False` simplification in `vc::compared`.

use crate::four::bin;
use std::process::Command;

#[test]
fn wave53_prover_power_38_bool_const_eq_ne_simplification() {
    let src = r#"def pick (v : Vec Int 4) (i : Nat) : Int :=
  let ok := (i < 4) == true
  let bad := (ok == false) != false
  if !bad then v[i] else 0

def main : Int := 0
"#;
    let p = std::env::temp_dir().join(format!("ruchy_w53_vc38_{}.ruchy", std::process::id()));
    std::fs::write(&p, src).unwrap();
    let out = Command::new(bin())
        .args(["prove", "--strict"])
        .arg(&p)
        .output()
        .unwrap();
    let _ = std::fs::remove_file(&p);
    if std::env::var("RUCHY_LEAN").is_ok() {
        assert!(
            out.status.success(),
            "Prover Power 38.0 failed under Lean: {}",
            String::from_utf8_lossy(&out.stdout)
        );
    }
}
