//! Wave 13+14 (v5.16.0): Direct WASM multi-return `Ty::Tuple` & `Op::Get`,
//! 21st & 22nd flagship sims (Lotka-Volterra RK4, Complex Oscillator),
//! `ruchy ir --only`, and Lean `4.15.0` symbolic `% <= x` bounds proof.

use ruchy::check::check;
use ruchy::cli;
use ruchy::lower::lower;
use ruchy::parse::parse;
use ruchy::wasm::emit;
use std::path::Path;
use std::process::Command;

#[test]
fn tuple_sims_21_and_22_under_4kib_zero_wasi_four_way_bit_exact() {
    for path in [
        "examples/wasm/lotka_volterra.ruchy",
        "examples/wasm/complex_oscillator.ruchy",
    ] {
        let src = std::fs::read_to_string(path).unwrap();
        let prog = parse(&src).expect("parse");
        let checked = check(&prog).expect("check");
        let module = lower(&checked);
        let wasm = emit::emit_direct(&module, &[]).expect("direct wasm");
        assert!(
            wasm.len() < 4096,
            "{path} should be < 4 KiB, got {} bytes",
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
                path.to_string(),
            ],
            &mut out,
            &mut err,
        );
        let stdout = String::from_utf8(out).unwrap();
        assert_eq!(code, 0, "bench failed for {path}: {stdout}");
        assert!(stdout.contains("\"parity\":true"), "{stdout}");

        let Ok(wasmtime) = std::env::var("RUCHY_WASMTIME") else {
            continue;
        };
        let mut vm_out = Vec::new();
        let mut vm_err = Vec::new();
        assert_eq!(
            cli::run(
                &[
                    "run".to_string(),
                    "--engine".to_string(),
                    "vm".to_string(),
                    path.to_string(),
                ],
                &mut vm_out,
                &mut vm_err,
            ),
            0
        );
        let vm_val: f64 = String::from_utf8(vm_out).unwrap().trim().parse().unwrap();
        let tmp = std::env::temp_dir().join(format!(
            "ruchy_w13_{}.wasm",
            Path::new(path).file_stem().unwrap().to_string_lossy()
        ));
        std::fs::write(&tmp, &wasm).unwrap();
        let w_out = Command::new(&wasmtime)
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
            "bit-exact mismatch on {path}: vm={vm_val} wasm={w_val}"
        );
    }
}

#[test]
fn cli_ir_only_filters_functions_in_json_and_text() {
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = cli::run(
        &[
            "ir".to_string(),
            "--only".to_string(),
            "cmul".to_string(),
            "--format".to_string(),
            "json".to_string(),
            "examples/wasm/complex_oscillator.ruchy".to_string(),
        ],
        &mut out,
        &mut err,
    );
    let stdout = String::from_utf8(out).unwrap();
    assert_eq!(code, 0, "ir --only failed: {stdout}");
    assert!(stdout.contains("\"name\":\"cmul\""), "{stdout}");
    assert!(!stdout.contains("\"name\":\"main\""), "{stdout}");
}

#[test]
#[ignore = "requires RUCHY_LEAN=lean-4.15.0"]
fn lean_proves_nat_rem_le_dividend_indexing() {
    let lean = std::env::var("RUCHY_LEAN").expect("RUCHY_LEAN must be set");
    assert!(!lean.is_empty());
    let src = r#"
def safe_mod_idx (v : Vec f64 ?) (i : Nat) (k : Nat) : f64 :=
  if i < v.len then
    if k > 0 then
      let j : Nat := i % k
      v[j]
    else 0.0
  else 0.0

def main : f64 := safe_mod_idx [1.0, 2.0, 3.0] 2 7
"#;
    let tmp = std::env::temp_dir().join("ruchy_w13_rem_le.ruchy");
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
        stdout.contains("\"checked_count\":0") && stdout.contains("\"all_proven\":true"),
        "expected 100% proven for v[i % k] when i < v.len and k > 0: {stdout}"
    );
}
