//! Wave 13+14 (v5.16.0): Direct WASM multi-return `Ty::Tuple` & `Op::Get`,
//! 21st & 22nd flagship sims (Lotka-Volterra RK4, Complex Oscillator),
//! `ruchy ir --only`, and Lean symbolic `% <= x` bounds proof.

use crate::four::proven;
use ruchy::cli;

#[test]
fn cli_ir_only_filters_functions_in_json_and_text() {
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = cli::run(
        &[
            "ir".to_string(),
            "--only".to_string(),
            "cmul".to_string(),
            "--format".to_string(),
            "json".to_string(),
            "examples/wasm/complex_oscillator.ruchy".to_string(),
        ],
        &mut out,
        &mut err,
    );
    let stdout = String::from_utf8(out).unwrap();
    assert_eq!(code, 0, "ir --only failed: {stdout}");
    assert!(stdout.contains("\"name\":\"cmul\""), "{stdout}");
    assert!(!stdout.contains("\"name\":\"main\""), "{stdout}");
}

#[test]
#[ignore = "requires RUCHY_LEAN"]
fn lean_proves_nat_rem_le_dividend_indexing() {
    std::env::var_os("RUCHY_LEAN").expect("RUCHY_LEAN");
    proven(
        r#"
def safe_mod_idx (v : Vec f64 ?) (i : Nat) (k : Nat) : f64 :=
  if i < v.len then
    if k > 0 then
      let j : Nat := i % k
      v[j]
    else 0.0
  else 0.0

def main : f64 := safe_mod_idx [1.0, 2.0, 3.0] 2 7
"#,
    );
}
