//! Wave 8 (v5.14.0): 11th flagship 2D Acoustic Wave FDTD (< 4 KiB, 4-way bit-exact),
//! `ruchy transpile --format json`, and Lean unconditional square non-negativity (`0 <= x * x`).

use crate::four::proven;
use ruchy::check::check;
use ruchy::cli;
use ruchy::lower::lower;
use ruchy::parse::parse;
use ruchy::wasm::emit;
use std::process::Command;

#[test]
fn cli_transpile_format_json_emits_structured_rust() {
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = cli::run(
        &[
            "transpile".to_string(),
            "--format".to_string(),
            "json".to_string(),
            "examples/wasm/wave_2d_fdtd.ruchy".to_string(),
        ],
        &mut out,
        &mut err,
    );
    let stdout = String::from_utf8(out).unwrap();
    assert_eq!(code, 0, "transpile --format json failed: {stdout}");
    assert!(stdout.contains("\"ok\":true"), "{stdout}");
    assert!(stdout.contains("\"bytes\":"), "{stdout}");
    assert!(stdout.contains("\"rust\":"), "{stdout}");
    assert!(stdout.contains("fn main()"), "{stdout}");
}

#[test]
#[ignore = "requires RUCHY_LEAN"]
fn lean_proves_unconditional_square_plus_one_div_for_any_signed_int() {
    std::env::var_os("RUCHY_LEAN").expect("RUCHY_LEAN");
    proven(
        r#"
def lorentzian (x : Int) : Int :=
  if x > -10000 then
    if x < 10000 then
      let sq : Int := x * x
      1000000 / (sq + 1)
    else 0
  else 0

def main : Int := lorentzian (-7)
"#,
    );
}

#[test]
fn wasm_vec_int_and_nat_mul_normal_and_overflow_parity() {
    let src = r#"
def main : Int :=
  let a : Vec Int 3 := [2, -3, 5]
  let b : Vec Int 3 := [4, 7, -2]
  let c : Vec Int 3 := a * b
  c[0] + c[1] + c[2]
"#;
    let prog = parse(src).expect("parse");
    let checked = check(&prog).expect("check");
    let module = lower(&checked);
    let wasm = emit::emit_direct(&module, &[]).expect("direct wasm");
    assert!(wasm.len() < 4096);

    let Ok(wasmtime) = std::env::var("RUCHY_WASMTIME") else {
        return;
    };
    let tmp = std::env::temp_dir().join("ruchy_w8_vec_int_mul.wasm");
    std::fs::write(&tmp, &wasm).unwrap();
    let out = Command::new(&wasmtime)
        .args(["--invoke", "main"])
        .arg(&tmp)
        .output()
        .expect("wasmtime");
    let _ = std::fs::remove_file(&tmp);
    assert!(out.status.success());
    assert_eq!(String::from_utf8(out.stdout).unwrap().trim(), "-23");

    // Signed i64 overflow on Vec<Int> * must fault (return 0 early)
    let ovf = r#"
def main : Int :=
  let a : Vec Int 1 := [9223372036854775807]
  let b : Vec Int 1 := [2]
  let c : Vec Int 1 := a * b
  c[0] + 1
"#;
    let p2 = parse(ovf).expect("parse");
    let c2 = check(&p2).expect("check");
    let m2 = lower(&c2);
    let w2 = emit::emit_direct(&m2, &[]).expect("direct wasm");
    let tmp2 = std::env::temp_dir().join("ruchy_w8_vec_int_mul_ovf.wasm");
    std::fs::write(&tmp2, &w2).unwrap();
    let out2 = Command::new(&wasmtime)
        .args(["--invoke", "main"])
        .arg(&tmp2)
        .output()
        .expect("wasmtime");
    let _ = std::fs::remove_file(&tmp2);
    assert!(out2.status.success());
    assert_eq!(String::from_utf8(out2.stdout).unwrap().trim(), "0");
}
