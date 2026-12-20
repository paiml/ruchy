//! Wave 8 (v5.14.0): 11th flagship 2D Acoustic Wave FDTD (< 4 KiB, 4-way bit-exact),
//! `ruchy transpile --format json`, and Lean unconditional square non-negativity (`0 <= x * x`).

use ruchy::check::check;
use ruchy::cli;
use ruchy::lower::lower;
use ruchy::parse::parse;
use ruchy::wasm::emit;
use std::process::Command;

#[test]
fn wave_2d_fdtd_11th_flagship_under_4kib_zero_wasi_four_way_bit_exact() {
    let src = std::fs::read_to_string("examples/wasm/wave_2d_fdtd.ruchy").unwrap();
    let prog = parse(&src).expect("parse");
    let checked = check(&prog).expect("check");
    let module = lower(&checked);
    let wasm = emit::emit_direct(&module, &["stencil"]).expect("direct wasm");
    assert!(
        wasm.len() < 4096,
        "wave_2d_fdtd.wasm should be < 4 KiB, got {} bytes",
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
            "examples/wasm/wave_2d_fdtd.ruchy".to_string(),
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
                "examples/wasm/wave_2d_fdtd.ruchy".to_string(),
            ],
            &mut vm_out,
            &mut vm_err,
        ),
        0
    );
    let vm_val: f64 = String::from_utf8(vm_out).unwrap().trim().parse().unwrap();

    let tmp = std::env::temp_dir().join("ruchy_w8_wave_2d.wasm");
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
    assert_eq!(vm_val.to_bits(), w_val.to_bits());
}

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
#[ignore = "requires RUCHY_LEAN=lean-4.15.0"]
fn lean_proves_unconditional_square_plus_one_div_for_any_signed_int() {
    let lean = std::env::var("RUCHY_LEAN").expect("RUCHY_LEAN must be set");
    assert!(!lean.is_empty());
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
    let tmp = std::env::temp_dir().join("ruchy_w8_lorentzian.ruchy");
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
    assert_eq!(code, 0, "prove failed: {stdout}");
    assert!(
        stdout.contains("\"status\":\"proven\",\"description\":\"Div\""),
        "expected unconditional Div on (x*x + 1) proven by Lean 4.15.0: {stdout}"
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

#[test]
fn ising_2d_12th_flagship_under_4kib_zero_wasi_four_way_bit_exact() {
    let src = std::fs::read_to_string("examples/wasm/ising_2d.ruchy").unwrap();
    let prog = parse(&src).expect("parse");
    let checked = check(&prog).expect("check");
    let module = lower(&checked);
    let wasm = emit::emit_direct(&module, &["local_field"]).expect("direct wasm");
    assert!(
        wasm.len() < 4096,
        "ising_2d.wasm should be < 4 KiB, got {} bytes",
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
            "examples/wasm/ising_2d.ruchy".to_string(),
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
                "examples/wasm/ising_2d.ruchy".to_string(),
            ],
            &mut vm_out,
            &mut vm_err,
        ),
        0
    );
    let vm_val = String::from_utf8(vm_out).unwrap();
    let tmp = std::env::temp_dir().join("ruchy_w8_ising_2d.wasm");
    std::fs::write(&tmp, &wasm).unwrap();
    let w_out = Command::new(wasmtime)
        .args(["--invoke", "main"])
        .arg(&tmp)
        .output()
        .expect("wasmtime");
    let _ = std::fs::remove_file(&tmp);
    assert!(w_out.status.success());
    assert_eq!(
        vm_val.trim(),
        String::from_utf8(w_out.stdout).unwrap().trim()
    );
}
