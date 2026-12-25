//! Wave 5 P6-P9: Direct WASM unary `-v` on `Vec<f64>`/`Vec<f32>` + 7th flagship
//! `examples/wasm/boids_1d.ruchy`, Lean signed `Int` `/` bounds, and `ruchy lean --format json`.

use crate::four::proven;
use ruchy::cli;

#[test]
fn lean_format_json_reports_obligations_and_source() {
    let mut out = Vec::new();
    let mut err = Vec::new();
    let args = vec![
        "lean".to_string(),
        "--format".to_string(),
        "json".to_string(),
        "examples/wasm/boids_1d.ruchy".to_string(),
    ];
    let code = cli::run(&args, &mut out, &mut err);
    let stdout = String::from_utf8(out).unwrap();
    let stderr = String::from_utf8(err).unwrap();
    assert_eq!(code, 0, "lean --format json failed: {stderr}");
    assert!(
        stdout.contains("\"file\":\"examples/wasm/boids_1d.ruchy\""),
        "{stdout}"
    );
    assert!(stdout.contains("\"obligations\":"), "{stdout}");
    assert!(stdout.contains("\"lean\":"), "{stdout}");
}

#[test]
#[ignore = "requires RUCHY_LEAN"]
fn signed_int_symbolic_div_bounds_proven_by_lean() {
    std::env::var_os("RUCHY_LEAN").expect("RUCHY_LEAN");
    proven(
        r#"
def safe_div_step (x : Int) (y : Int) : Int :=
  if x >= 0 then
    if x < 1000000 then
      if y > 0 then
        let q : Int := x / y
        100 / (q + 1)
      else 0
    else 0
  else 0

def main : Int := safe_div_step 10 3
"#,
    );
}
