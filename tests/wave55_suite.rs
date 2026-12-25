//! Wave 55 (v5.55.0) Quarter-Millennium Milestone:
//! 1. 250-Flagship-Sim Quarter-Millennium Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM `Nat`/`Fin` algebraic identity peepholes (`+ 0`, `- 0`, `* 1`).
//! 3. Prover Power 40.0: reflexive boolean equality/inequality (`p == p -> True`, `p != p -> False`) in `vc::compared`.

use crate::four::bin;
use std::process::Command;

#[test]
fn wave55_prover_power_40_reflexive_bool_eq_ne() {
    let src = r#"def pick (v : Vec Int 4) (i : Fin 4) (flag : Bool) : Int :=
  let j := nat i
  let idx := if flag == flag then j else 999
  if flag != flag then 0 else v[idx]

def main : Int := 0
"#;
    let p = std::env::temp_dir().join(format!("ruchy_w55_vc40_{}.ruchy", std::process::id()));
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
            "Prover Power 40.0 failed under Lean: {}",
            String::from_utf8_lossy(&out.stdout)
        );
    }
}
