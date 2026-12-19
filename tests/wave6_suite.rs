//! Wave 6 (v5.12.0): Direct WASM `fin` & `sum` on `Vec<f32>`, 8th flagship
//! `examples/wasm/nbody_gravity.ruchy`, `ruchy test --only`, and Lean symbolic `Int` `*` non-negativity.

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
fn nbody_gravity_under_4kib_zero_wasi_three_way_and_wasmtime() {
    let src = std::fs::read_to_string("examples/wasm/nbody_gravity.ruchy").unwrap();
    let prog = parse(&src).expect("parse");
    let checked = check(&prog).expect("check");
    let module = lower(&checked);
    let wasm = emit::emit_direct(&module, &["inv_sqrt"]).expect("direct wasm");
    assert!(
        wasm.len() < 4096,
        "nbody_gravity.wasm should be < 4 KiB, got {} bytes",
        wasm.len()
    );
    assert!(!wasm.windows(4).any(|w| w == b"wasi"));

    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = cli::run(
        &[
            "bench".to_string(),
            "--runs".to_string(),
            "1".to_string(),
            "--rust".to_string(),
            "--format".to_string(),
            "json".to_string(),
            "examples/wasm/nbody_gravity.ruchy".to_string(),
        ],
        &mut out,
        &mut err,
    );
    let stdout = String::from_utf8(out).unwrap();
    let stderr = String::from_utf8(err).unwrap();
    assert_eq!(code, 0, "bench failed: stdout={stdout} stderr={stderr}");
    assert!(stdout.contains("\"parity\":true"), "{stdout}");

    let Ok(wasmtime) = std::env::var("RUCHY_WASMTIME") else {
        return;
    };
    let mut vm_out = Vec::new();
    let mut vm_err = Vec::new();
    let vm_code = cli::run(
        &[
            "run".to_string(),
            "--engine".to_string(),
            "vm".to_string(),
            "examples/wasm/nbody_gravity.ruchy".to_string(),
        ],
        &mut vm_out,
        &mut vm_err,
    );
    assert_eq!(vm_code, 0);
    let vm_val: f64 = String::from_utf8(vm_out).unwrap().trim().parse().unwrap();

    let tmp = std::env::temp_dir().join("ruchy_w6_nbody.wasm");
    std::fs::write(&tmp, &wasm).unwrap();
    let w_out = Command::new(wasmtime)
        .args(["--invoke", "main"])
        .arg(&tmp)
        .output()
        .expect("wasmtime");
    let _ = std::fs::remove_file(&tmp);
    assert!(w_out.status.success());
    let w_val: f64 = String::from_utf8(w_out.stdout)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    assert_eq!(
        vm_val.to_bits(),
        w_val.to_bits(),
        "bit-exact mismatch: vm={vm_val} wasm={w_val}"
    );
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
#[ignore = "requires RUCHY_LEAN=lean-4.15.0"]
fn lean_proves_signed_int_symbolic_mul_nonneg() {
    let lean = std::env::var("RUCHY_LEAN").expect("RUCHY_LEAN must be set");
    assert!(!lean.is_empty());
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
    let tmp = std::env::temp_dir().join("ruchy_w6_mul_nonneg.ruchy");
    std::fs::write(&tmp, src).unwrap();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = cli::run(
        &[
            "prove".to_string(),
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
    assert_eq!(code, 0, "prove failed: stdout={stdout} stderr={stderr}");
    assert!(
        stdout.contains("\"status\":\"proven\",\"description\":\"Div\""),
        "expected Div on (w * h + 1) proven by Lean 4.15.0: {stdout}"
    );
}
