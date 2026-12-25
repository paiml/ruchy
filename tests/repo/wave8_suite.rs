//! Wave 8 (v5.14.0): 11th flagship 2D Acoustic Wave FDTD (< 4 KiB, 4-way bit-exact),
//! `ruchy transpile --format json`, and Lean unconditional square non-negativity (`0 <= x * x`).

use crate::four::{direct, engines, in_wasmtime, proof_says};
use ruchy::cli;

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
    let src = r#"
def lorentzian (x : Int) : Int :=
  if x > -10000 then
    if x < 10000 then
      let sq : Int := x * x
      1000000 / (sq + 1)
    else 0
  else 0

def main : Int := lorentzian (-7)
"#;
    proof_says(
        src,
        "lorentzian#3 the divisor of a `/` is not zero, and the result fits: proven",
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
    assert_eq!(engines(src), "-23");
    // Signed i64 overflow on Vec<Int> * must fault (return 0 early)
    let src = r#"
def main : Int :=
  let a : Vec Int 1 := [9223372036854775807]
  let b : Vec Int 1 := [2]
  let c : Vec Int 1 := a * b
  c[0] + 1
"#;
    if let Some(out) = in_wasmtime(&direct(src)) {
        assert_eq!(out, "0");
    }
}
