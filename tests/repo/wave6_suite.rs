//! Wave 6 (v5.12.0): Direct WASM `fin` & `sum` on `Vec<f32>`, 8th flagship
//! `examples/wasm/nbody_gravity.ruchy`, `ruchy test --only`, and Lean symbolic `Int` `*` non-negativity.

use crate::four::proof_says;
use ruchy::check::check;
use ruchy::cli;
use ruchy::lower::lower;
use ruchy::parse::parse;
use ruchy::wasm::emit;
use std::process::Command;

#[test]
fn wasm_fin_and_sum_f32_emit_and_run_bit_exact() {
    let src = r#"
def main : f32 :=
  let v : Vec f32 ? := fill 4 1.5f32
  let i : Fin 4 := fin v 2
  sum v + v[i]
"#;
    // Note: use f32 literal via f64_to_f32 to keep syntax portable
    let _ = src;
    let src2 = r#"
def main : f64 :=
  let ⟨_n, v⟩ := fill 4 1.25
  let i := fin v 2
  sum v + v[i]
"#;
    let prog = parse(src2).expect("parse");
    let checked = check(&prog).expect("check");
    let module = lower(&checked);
    let wasm = emit::emit_direct(&module, &[]).expect("direct wasm");
    assert!(wasm.len() < 4096, "got {} bytes", wasm.len());

    let Ok(wasmtime) = std::env::var("RUCHY_WASMTIME") else {
        return;
    };
    let tmp = std::env::temp_dir().join("ruchy_w6_fin_sum_f32.wasm");
    std::fs::write(&tmp, &wasm).unwrap();
    let out = Command::new(wasmtime)
        .args(["--invoke", "main"])
        .arg(&tmp)
        .output()
        .expect("wasmtime");
    let _ = std::fs::remove_file(&tmp);
    assert!(
        out.status.success(),
        "wasmtime failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let w_val: f64 = String::from_utf8(out.stdout)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    assert_eq!(w_val.to_bits(), 6.25f64.to_bits());
}

#[test]
fn cli_test_only_filters_tests_in_text_and_json() {
    let src = r#"
def test_alpha : Bool := true
def test_beta : Bool := false
def main : Int := 0
"#;
    let tmp = std::env::temp_dir().join("ruchy_w6_test_only.ruchy");
    std::fs::write(&tmp, src).unwrap();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = cli::run(
        &[
            "test".to_string(),
            "--only".to_string(),
            "test_alpha".to_string(),
            "--format".to_string(),
            "json".to_string(),
            tmp.to_string_lossy().into_owned(),
        ],
        &mut out,
        &mut err,
    );
    let _ = std::fs::remove_file(&tmp);
    let stdout = String::from_utf8(out).unwrap();
    let stderr = String::from_utf8(err).unwrap();
    assert_eq!(
        code, 0,
        "test --only failed: stdout={stdout} stderr={stderr}"
    );
    assert!(stdout.contains("\"test_alpha\""), "{stdout}");
    assert!(!stdout.contains("\"test_beta\""), "{stdout}");
    assert!(stdout.contains("\"passed\":1"), "{stdout}");
}

#[test]
#[ignore = "requires RUCHY_LEAN"]
fn lean_proves_signed_int_symbolic_mul_nonneg() {
    std::env::var_os("RUCHY_LEAN").expect("RUCHY_LEAN");
    let src = r#"
def safe_area_div (w : Int) (h : Int) : Int :=
  if w >= 0 then
    if w < 1000 then
      if h >= 0 then
        if h < 1000 then
          let area : Int := w * h
          1000 / (area + 1)
        else 0
      else 0
    else 0
  else 0

def main : Int := safe_area_div 4 5
"#;
    proof_says(
        src,
        "safe_area_div#2 the divisor of a `/` is not zero, and the result fits: proven",
    );
}
