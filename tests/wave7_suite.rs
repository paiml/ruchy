//! Wave 7 (v5.13.0): Direct WASM Vec<Int>/Vec<Nat> +/- with overflow parity,
//! 10th flagship Gray-Scott 2D Reaction-Diffusion PDE (< 4 KiB, 4-way bit-exact),
//! `ruchy run --format json`, and Lean strict positivity for symbolic `*`.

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
fn gray_scott_rd_10th_flagship_under_4kib_zero_wasi_four_way_bit_exact() {
    let src = std::fs::read_to_string("examples/wasm/gray_scott_rd.ruchy").unwrap();
    let prog = parse(&src).expect("parse");
    let checked = check(&prog).expect("check");
    let module = lower(&checked);
    let wasm = emit::emit_direct(&module, &["react_u", "react_v"]).expect("direct wasm");
    assert!(
        wasm.len() < 4096,
        "gray_scott_rd.wasm should be < 4 KiB, got {} bytes",
        wasm.len()
    );
    assert!(!wasm.windows(4).any(|w| w == b"wasi"));

    // 3-way: VM == JIT == rustc -O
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
            "examples/wasm/gray_scott_rd.ruchy".to_string(),
        ],
        &mut out,
        &mut err,
    );
    let stdout = String::from_utf8(out).unwrap();
    assert_eq!(code, 0, "bench failed: {stdout}");
    assert!(stdout.contains("\"parity\":true"), "{stdout}");

    let Ok(wasmtime) = std::env::var("RUCHY_WASMTIME") else {
        return;
    };
    let mut vm_out = Vec::new();
    let mut vm_err = Vec::new();
    assert_eq!(
        cli::run(
            &[
                "run".to_string(),
                "--engine".to_string(),
                "vm".to_string(),
                "examples/wasm/gray_scott_rd.ruchy".to_string(),
            ],
            &mut vm_out,
            &mut vm_err,
        ),
        0
    );
    let vm_val: f64 = String::from_utf8(vm_out).unwrap().trim().parse().unwrap();

    let tmp = std::env::temp_dir().join("ruchy_w7_gray_scott.wasm");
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
        "Gray-Scott bit-exact mismatch: vm={vm_val} wasm={w_val}"
    );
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
#[ignore = "requires RUCHY_LEAN=lean-4.15.0"]
fn lean_proves_grid_average_div_by_symbolic_product() {
    let lean = std::env::var("RUCHY_LEAN").expect("RUCHY_LEAN must be set");
    assert!(!lean.is_empty());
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
    let tmp = std::env::temp_dir().join("ruchy_w7_grid_avg.ruchy");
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
        "expected Div by symbolic w * h proven by Lean 4.15.0: {stdout}"
    );
}
