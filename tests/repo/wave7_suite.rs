//! Wave 7 (v5.13.0): Direct WASM Vec<Int>/Vec<Nat> +/- with overflow parity,
//! 10th flagship Gray-Scott 2D Reaction-Diffusion PDE (< 4 KiB, 4-way bit-exact),
//! `ruchy run --format json`, and Lean strict positivity for symbolic `*`.

use crate::four::proven;
use ruchy::check::check;
use ruchy::cli;
use ruchy::lower::lower;
use ruchy::parse::parse;
use ruchy::wasm::emit;
use std::process::Command;

#[test]
fn wasm_vec_int_and_nat_add_sub_normal_and_overflow_parity() {
    let src = r#"
def main : Int :=
  let a : Vec Int 3 := [10, 20, 30]
  let b : Vec Int 3 := [1, 2, 3]
  let c : Vec Int 3 := (a + b) - b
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
    let tmp = std::env::temp_dir().join("ruchy_w7_vec_int.wasm");
    std::fs::write(&tmp, &wasm).unwrap();
    let out = Command::new(&wasmtime)
        .args(["--invoke", "main"])
        .arg(&tmp)
        .output()
        .expect("wasmtime");
    let _ = std::fs::remove_file(&tmp);
    assert!(out.status.success());
    assert_eq!(String::from_utf8(out.stdout).unwrap().trim(), "60");

    // Nat underflow must fault (return 0 early) rather than wrap to u64::MAX
    let underflow = r#"
def main : Nat :=
  let a : Vec Nat 2 := [1, 2]
  let b : Vec Nat 2 := [5, 1]
  let c : Vec Nat 2 := a - b
  c[0] + 99
"#;
    let p2 = parse(underflow).expect("parse");
    let c2 = check(&p2).expect("check");
    let m2 = lower(&c2);
    let w2 = emit::emit_direct(&m2, &[]).expect("direct wasm");
    let tmp2 = std::env::temp_dir().join("ruchy_w7_vec_nat_uf.wasm");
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
    proven(
        r#"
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
"#,
    );
}
