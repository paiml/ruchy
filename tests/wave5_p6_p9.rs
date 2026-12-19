//! Wave 5 P6-P9: Direct WASM unary `-v` on `Vec<f64>`/`Vec<f32>` + 7th flagship
//! `examples/wasm/boids_1d.ruchy`, Lean signed `Int` `/` bounds, and `ruchy lean --format json`.

use ruchy::check::check;
use ruchy::cli;
use ruchy::lower::lower;
use ruchy::parse::parse;
use ruchy::wasm::emit;
use std::process::Command;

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
fn boids_1d_compiles_under_4kib_zero_wasi_and_passes_three_way_bench() {
    let src = std::fs::read_to_string("examples/wasm/boids_1d.ruchy").unwrap();
    let prog = parse(&src).expect("parse");
    let checked = check(&prog).expect("check");
    let module = lower(&checked);
    let wasm = emit::emit_direct(&module, &["step"]).expect("direct wasm");
    assert!(
        wasm.len() < 4096,
        "boids_1d.wasm should be < 4 KiB, got {} bytes",
        wasm.len()
    );
    assert!(
        !wasm.windows(4).any(|w| w == b"wasi"),
        "boids_1d.wasm must have zero WASI imports"
    );

    let mut out = Vec::new();
    let mut err = Vec::new();
    let args = vec![
        "bench".to_string(),
        "--runs".to_string(),
        "1".to_string(),
        "--rust".to_string(),
        "--format".to_string(),
        "json".to_string(),
        "examples/wasm/boids_1d.ruchy".to_string(),
    ];
    let code = cli::run(&args, &mut out, &mut err);
    let stdout = String::from_utf8(out).unwrap();
    let stderr = String::from_utf8(err).unwrap();
    assert_eq!(code, 0, "bench failed: stdout={stdout} stderr={stderr}");
    assert!(stdout.contains("\"parity\":true"), "{stdout}");
}

#[test]
fn boids_1d_wasm_matches_interpreter_under_wasmtime() {
    let Ok(wasmtime) = std::env::var("RUCHY_WASMTIME") else {
        return;
    };
    let src = std::fs::read_to_string("examples/wasm/boids_1d.ruchy").unwrap();
    let prog = parse(&src).expect("parse");
    let checked = check(&prog).expect("check");
    let module = lower(&checked);
    let wasm = emit::emit_direct(&module, &["step"]).expect("direct wasm");

    let mut vm_out = Vec::new();
    let mut vm_err = Vec::new();
    let code = cli::run(
        &[
            "run".to_string(),
            "--engine".to_string(),
            "vm".to_string(),
            "examples/wasm/boids_1d.ruchy".to_string(),
        ],
        &mut vm_out,
        &mut vm_err,
    );
    assert_eq!(code, 0, "vm failed: {}", String::from_utf8_lossy(&vm_err));
    let vm_val: f64 = String::from_utf8(vm_out).unwrap().trim().parse().unwrap();

    let tmp = std::env::temp_dir().join("ruchy_w5_boids_1d.wasm");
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
    assert_eq!(
        vm_val.to_bits(),
        w_val.to_bits(),
        "bit-exact f64 mismatch: vm={vm_val} wasm={w_val}"
    );
}

#[test]
#[ignore = "requires RUCHY_LEAN=lean-4.15.0"]
fn signed_int_symbolic_div_bounds_proven_by_lean() {
    let lean = std::env::var("RUCHY_LEAN").expect("RUCHY_LEAN must be set");
    assert!(!lean.is_empty());
    let src = r#"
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
"#;
    let tmp = std::env::temp_dir().join("ruchy_w5_p7_signed_div.ruchy");
    std::fs::write(&tmp, src).unwrap();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let args = vec![
        "prove".to_string(),
        "--format".to_string(),
        "json".to_string(),
        tmp.to_string_lossy().into_owned(),
    ];
    let code = cli::run(&args, &mut out, &mut err);
    let _ = std::fs::remove_file(&tmp);
    let stdout = String::from_utf8(out).unwrap();
    let stderr = String::from_utf8(err).unwrap();
    assert_eq!(code, 0, "prove failed: stdout={stdout} stderr={stderr}");
    assert!(
        stdout.contains("\"checked_count\":0") && stdout.contains("\"all_proven\":true"),
        "expected all obligations proven for signed Int symbolic /: {stdout}"
    );
}
