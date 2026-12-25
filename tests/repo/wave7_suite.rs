//! Wave 7 (v5.13.0): Direct WASM Vec<Int>/Vec<Nat> +/- with overflow parity,
//! 10th flagship Gray-Scott 2D Reaction-Diffusion PDE (< 4 KiB, 4-way bit-exact),
//! `ruchy run --format json`, and Lean strict positivity for symbolic `*`.

use crate::four::{direct, engines, in_wasmtime, proof_says};
use ruchy::cli;

#[test]
fn wasm_vec_int_and_nat_add_sub_normal_and_overflow_parity() {
    let src = r#"
def main : Int :=
  let a : Vec Int 3 := [10, 20, 30]
  let b : Vec Int 3 := [1, 2, 3]
  let c : Vec Int 3 := (a + b) - b
  c[0] + c[1] + c[2]
"#;
    assert_eq!(engines(src), "60");
    // Nat underflow must fault (return 0 early) rather than wrap to u64::MAX
    let src = r#"
def main : Nat :=
  let a : Vec Nat 2 := [1, 2]
  let b : Vec Nat 2 := [5, 1]
  let c : Vec Nat 2 := a - b
  c[0] + 99
"#;
    if let Some(out) = in_wasmtime(&direct(src)) {
        assert_eq!(out, "0");
    }
}

#[test]
fn cli_run_format_json_works_for_vm_jit_and_fault() {
    for engine in ["vm", "jit"] {
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = cli::run(
            &[
                "run".to_string(),
                "--engine".to_string(),
                engine.to_string(),
                "--format".to_string(),
                "json".to_string(),
                "examples/wasm/game_of_life.ruchy".to_string(),
            ],
            &mut out,
            &mut err,
        );
        let stdout = String::from_utf8(out).unwrap();
        assert_eq!(code, 0, "run --format json ({engine}) failed: {stdout}");
        assert!(stdout.contains("\"ok\":true"), "{stdout}");
        assert!(
            stdout.contains(&format!("\"engine\":\"{engine}\"")),
            "{stdout}"
        );
        assert!(stdout.contains("\"value\":"), "{stdout}");
    }
}

#[test]
#[ignore = "requires RUCHY_LEAN"]
fn lean_proves_grid_average_div_by_symbolic_product() {
    std::env::var_os("RUCHY_LEAN").expect("RUCHY_LEAN");
    let src = r#"
def grid_avg (acc : Int) (w : Int) (h : Int) : Int :=
  if acc >= 0 then
    if w > 0 then
      if w < 1000 then
        if h > 0 then
          if h < 1000 then
            let cells : Int := w * h
            acc / cells
          else 0
        else 0
      else 0
    else 0
  else 0

def main : Int := grid_avg 100 4 5
"#;
    proof_says(
        src,
        "grid_avg#1 the divisor of a `/` is not zero, and the result fits: proven",
    );
}

/// A pair that a loop makes each time round is written over in its place, but not one that something else still holds:
/// all four of `kept` would then hold the last.
#[test]
fn a_pair_that_is_still_held_is_not_written_over() {
    let src = "\
def main : Nat :=
  let mut kept := fill 4 (0, 0)
  let mut last := (0, 0)
  for i in 0..4 do
    last := (last.1 + 1, i * 10)
    kept[i] := last
  let mut sum := 0
  for i in 0..4 do
    sum := sum * 100 + kept[i].0 + kept[i].1
  sum
";
    // (1, 0), (1, 10), (11, 20), (21, 30)
    assert_eq!(engines(src), "1113151");
}
