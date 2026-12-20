//! Milestone 2 Gate (Fable52-vetted):
//! 1. `src/vc_contract.rs`: Lean 4.15.0 proves `Kind::Ensures` at every `Op::Ret` and
//!    `Kind::Requires` at every `Op::Call` (so `ruchy prove --strict` passes on contracted programs).
//! 2. Falsification: mutated `ensures` MUST fail `ruchy prove --strict`.
//! 3. `rect_mul_step` bilinear 2D tensor indexing (`xs[i * cols + j]` for `xs := zeros (rows * cols)`)
//!    is 100% Lean-proven; mutating `i < rows` to `i <= rows` MUST fail Lean!
//! 4. Pure YAML `export: true` main-less module compiles to `< 1 KiB` zero-WASI Direct WASM
//!    and runs exported `init` / `step` functions in `wasmtime`.

use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_ruchy")
}

#[test]
fn m2_proves_requires_and_ensures_under_strict_lean() {
    let Ok(lean) = std::env::var("RUCHY_LEAN") else {
        return;
    };
    let src = r#"
def clamp_inc (x : Int) : Int requires x >= 0 && x <= 100 ensures result >= 1 && result <= 101 := x + 1

def main : Int := clamp_inc 41
"#;
    let path = std::env::temp_dir().join(format!("ruchy_m2_strict_{}.ruchy", std::process::id()));
    std::fs::write(&path, src).unwrap();
    let out = Command::new(bin())
        .env("RUCHY_LEAN", &lean)
        .args(["prove", "--strict", path.to_str().unwrap()])
        .output()
        .expect("prove --strict");
    let _ = std::fs::remove_file(&path);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "expected `ruchy prove --strict` to prove requires + ensures + arith:\n{stdout}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        stdout.contains("0 checked at run time"),
        "expected 0 checked obligations, got:\n{stdout}"
    );
}

#[test]
fn m2_falsification_mutated_ensures_rejected_by_strict_lean() {
    let Ok(lean) = std::env::var("RUCHY_LEAN") else {
        return;
    };
    let bad = r#"
def bad_inc (x : Int) : Int requires x >= 0 && x <= 100 ensures result >= 50 := x + 1

def main : Int := bad_inc 10
"#;
    let path = std::env::temp_dir().join(format!("ruchy_m2_bad_{}.ruchy", std::process::id()));
    std::fs::write(&path, bad).unwrap();
    let out = Command::new(bin())
        .env("RUCHY_LEAN", &lean)
        .args(["prove", "--strict", path.to_str().unwrap()])
        .output()
        .expect("prove --strict");
    let _ = std::fs::remove_file(&path);
    assert!(
        !out.status.success(),
        "mutated ensures MUST fail `ruchy prove --strict`, got:\n{}",
        String::from_utf8_lossy(&out.stdout)
    );
}

#[test]
fn m2_rect_index_in_bounds_2d_tensor_proven_and_falsified() {
    let Ok(lean) = std::env::var("RUCHY_LEAN") else {
        return;
    };
    let good = r#"
def mat_get (rows : Nat) (cols : Nat) (i : Nat) (j : Nat) : f64 requires rows <= 1000 && cols <= 1000 && i < rows && j < cols :=
  let n : Nat := rows * cols
  let xs := zeros n
  xs[i * cols + j]
"#;
    let p_good =
        std::env::temp_dir().join(format!("ruchy_m2_rect_ok_{}.ruchy", std::process::id()));
    std::fs::write(&p_good, good).unwrap();
    let out = Command::new(bin())
        .env("RUCHY_LEAN", &lean)
        .args(["prove", p_good.to_str().unwrap()])
        .output()
        .expect("prove");
    let _ = std::fs::remove_file(&p_good);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("an index is inside its vector: proven"),
        "2D tensor index `i * cols + j < rows * cols` should be Lean-proven, got:\n{stdout}"
    );

    // Falsification: mutate `i < rows` to `i <= rows` -> Lean MUST NOT prove bounds!
    let bad = good.replace("i < rows", "i <= rows");
    let p_bad =
        std::env::temp_dir().join(format!("ruchy_m2_rect_bad_{}.ruchy", std::process::id()));
    std::fs::write(&p_bad, bad).unwrap();
    let out_bad = Command::new(bin())
        .env("RUCHY_LEAN", &lean)
        .args(["prove", p_bad.to_str().unwrap()])
        .output()
        .expect("prove bad");
    let _ = std::fs::remove_file(&p_bad);
    let stdout_bad = String::from_utf8_lossy(&out_bad.stdout);
    assert!(
        stdout_bad.contains("an index is inside its vector: checked at run time"),
        "mutated `i <= rows` MUST NOT be proven, got:\n{stdout_bad}"
    );
}

#[test]
fn m2_yaml_export_true_mainless_direct_wasm_module() {
    let yaml_src = r#"def: init
total: true
export: true
returns: Int
body: 10
---
def: step
total: true
export: true
args:
  state: Int
  input: Int
returns: Int
body: |
  state + input * 2
"#;
    let ast = ruchy::yaml::parse(yaml_src).expect("yaml parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
    let wasm = ruchy::wasm::emit::emit_direct(&module, &[]).expect("emit_direct");
    assert!(
        wasm.len() < 1024,
        "expected < 1 KiB wasm, got {}",
        wasm.len()
    );
    assert!(!wasm.windows(4).any(|w| w == b"wasi"), "zero WASI");

    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let wp =
            std::env::temp_dir().join(format!("ruchy_m2_yaml_exp_{}.wasm", std::process::id()));
        std::fs::write(&wp, &wasm).unwrap();
        let out_init = Command::new(&wt)
            .args(["run", "--invoke", "init", wp.to_str().unwrap()])
            .output()
            .expect("wasmtime init");
        assert!(out_init.status.success());
        assert_eq!(String::from_utf8_lossy(&out_init.stdout).trim(), "10");

        let out_step = Command::new(&wt)
            .args(["run", "--invoke", "step", wp.to_str().unwrap(), "10", "6"])
            .output()
            .expect("wasmtime step");
        let _ = std::fs::remove_file(&wp);
        assert!(out_step.status.success());
        assert_eq!(String::from_utf8_lossy(&out_step.stdout).trim(), "22");
    }
}
