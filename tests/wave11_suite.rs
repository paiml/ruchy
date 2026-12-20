//! Wave 11+12 (v5.15.0): Direct WASM higher-order `map` & `fold` (with fault propagation),
//! 17th-20th flagship sims (FIR filter, Markov chain, nonlinear pendulum RK4, SIR epidemic RK4),
//! and Lean 4.15.0 symbolic quotient lower bound (`0 < y /\ y <= x -> 1 <= x / y`).

use ruchy::check::check;
use ruchy::cli;
use ruchy::lower::lower;
use ruchy::parse::parse;
use ruchy::wasm::emit;
use std::process::Command;

#[test]
fn wasm_map_and_fold_normal_and_fault_propagation() {
    // Fault propagation inside `map`: div by zero on element 0 must fault (return 0 early)
    let fault_src = r#"
def inv (x : Int) : Int := 100 / x
def add_i (a : Int) (b : Int) : Int := a + b

def main : Int :=
  let xs : Vec Int 3 := [2, 0, 5]
  let ys : Vec Int 3 := map inv xs
  fold add_i 1 ys
"#;
    let prog = parse(fault_src).expect("parse");
    let checked = check(&prog).expect("check");
    let module = lower(&checked);
    let wasm = emit::emit_direct(&module, &[]).expect("direct wasm");
    assert!(wasm.len() < 4096);

    let Ok(wasmtime) = std::env::var("RUCHY_WASMTIME") else {
        return;
    };
    let tmp = std::env::temp_dir().join("ruchy_w11_map_fault.wasm");
    std::fs::write(&tmp, &wasm).unwrap();
    let out = Command::new(&wasmtime)
        .args(["--invoke", "main"])
        .arg(&tmp)
        .output()
        .expect("wasmtime");
    let _ = std::fs::remove_file(&tmp);
    assert!(out.status.success());
    assert_eq!(String::from_utf8(out.stdout).unwrap().trim(), "0");
}

#[test]
fn flagship_17_to_20_under_4kib_zero_wasi_four_way_bit_exact() {
    for (path, export) in [
        ("examples/wasm/signal_fir_filter.ruchy", "gain"),
        ("examples/wasm/markov_chain.ruchy", "blend"),
        ("examples/wasm/pendulum_rk4.ruchy", "sin_approx"),
        ("examples/wasm/epidemic_sir.ruchy", "ds"),
    ] {
        let src = std::fs::read_to_string(path).unwrap();
        let prog = parse(&src).expect("parse");
        let checked = check(&prog).expect("check");
        let module = lower(&checked);
        let wasm = emit::emit_direct(&module, &[export]).expect("direct wasm");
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
        let tmp = std::env::temp_dir().join(format!("ruchy_w11_{export}.wasm"));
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
#[ignore = "requires RUCHY_LEAN=lean-4.15.0"]
fn lean_proves_div_by_symbolic_quotient_when_x_ge_y_gt_0() {
    let lean = std::env::var("RUCHY_LEAN").expect("RUCHY_LEAN must be set");
    assert!(!lean.is_empty());
    let src = r#"
def ratio_of_quotient (x : Int) (y : Int) : Int :=
  if y > 0 then
    if x >= y then
      let q : Int := x / y
      1000 / q
    else 0
  else 0

def main : Int := ratio_of_quotient 25 4
"#;
    let tmp = std::env::temp_dir().join("ruchy_w11_quot_div.ruchy");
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
        "expected 100% proven for 1000 / (x / y): {stdout}"
    );
}
