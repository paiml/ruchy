//! Wave 18+19+20 (v5.18.0) 30x consolidated mega-release test suite:
//! - Direct WASM 19.0: Core WASM 1.0 MVP `SEC_TABLE` + `SEC_ELEM` + `call_indirect` for dynamic `Ty::Fn` parameters
//! - Direct WASM 19.1: Native capturing closures (`Op::Closure`) in `Op::CallReg`, `map`, and `fold`
//! - Prover Power 16.0: Lean `Val::Variant` propagation through `Op::Variant` + `match` / `Op::Payload`
//! - 28th–31st flagship < 4 KiB zero-WASI sims (30 `.ruchy` flagship Direct-WASM sims milestone!)

use crate::four::{by, by_rust, direct, engines, in_wasmtime};
use ruchy::cli;

#[test]
fn wave18_direct_wasm_call_indirect_and_dynamic_map_fold() {
    let src = r#"
def apply_twice (f : Int -> Int) (x : Int) : Int := f (f x)
def run_map_fold (f : Int -> Int) (g : Int -> Int -> Int) (xs : Vec Int 4) : Int :=
  fold g 0 (map f xs)
def inc (x : Int) : Int := x + 3
def dbl (x : Int) : Int := x * 2
def add (a : Int) (b : Int) : Int := a + b
def main : Int :=
  apply_twice inc 10 + apply_twice dbl 5 + run_map_fold dbl add [1, 2, 3, 4]
"#;
    assert_eq!(engines(src), "56");
}

#[test]
fn wave18_direct_wasm_capturing_closures_in_callreg_map_fold() {
    let src = r#"
def main : Int :=
  let scale := 5
  let bias := 2
  let f := fun x => x * scale + bias
  let ys := map (fun x => x * scale - bias) [1, 2, 3, 4]
  let total_y := fold (fun acc x => acc + x + bias) 0 ys
  f 10 + total_y
"#;
    assert_eq!(engines(src), "102");
}

#[test]
fn wave18_four_new_flagship_sims_four_way_bit_exact() {
    for file in [
        "examples/wasm/simpson_quadrature.ruchy",
        "examples/wasm/bisection_root.ruchy",
        "examples/wasm/spring_cloth_1d.ruchy",
        "examples/wasm/matrix_2d_stencil.ruchy",
    ] {
        let src = std::fs::read_to_string(file).expect(file);
        let vm_out = by(ruchy::vm::Engine::Interpreter, &src);
        let jit_out = by(ruchy::vm::Engine::Jit, &src);
        let rs_out = by_rust(&src);
        let bytes = direct(&src);
        assert!(
            bytes.len() < 4096,
            "{file} wasm size {} >= 4096",
            bytes.len()
        );
        assert!(!bytes.windows(4).any(|w| w == b"wasi"));
        assert_eq!(jit_out, vm_out, "{file} JIT != VM");
        assert_eq!(rs_out, vm_out, "{file} rustc -O != VM");
        if let Some(w) = in_wasmtime(&bytes) {
            assert_eq!(w, vm_out, "{file} WASM != VM");
        }
    }
}

#[test]
fn wave18_prover_val_variant_through_match_payload() {
    let src = r#"
type MaybeBuf := | Empty | Ready (Vec f64 ?) Nat
def read_wrapped (i : Nat) : f64 requires i < 4 :=
  let wrapped := Ready (zeros 4) i
  match wrapped
    | Empty => 0.0
    | Ready buf idx => buf[idx]

def main : f64 := read_wrapped 2
"#;
    let dir = std::env::temp_dir().join(format!("ruchy-wave18-vc-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("variant_vc.ruchy");
    std::fs::write(&file, src).expect("write");

    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = cli::run(
        &[
            "lean".to_string(),
            "--only".to_string(),
            "read_wrapped".to_string(),
            file.to_str().unwrap().to_string(),
        ],
        &mut out,
        &mut err,
    );
    assert_eq!(code, 0, "lean stderr: {}", String::from_utf8_lossy(&err));
    let lean_out = String::from_utf8_lossy(&out);
    assert!(
        lean_out.contains("read_wrapped"),
        "expected Lean theorem for variant payload bounds:\n{lean_out}"
    );

    if std::env::var("RUCHY_LEAN").is_ok_and(|s| !s.is_empty()) {
        let mut pout = Vec::new();
        let mut perr = Vec::new();
        let pcode = cli::run(
            &[
                "prove".to_string(),
                "--only".to_string(),
                "read_wrapped".to_string(),
                "--format".to_string(),
                "json".to_string(),
                file.to_str().unwrap().to_string(),
            ],
            &mut pout,
            &mut perr,
        );
        assert_eq!(pcode, 0, "prove stderr: {}", String::from_utf8_lossy(&perr));
        let txt = String::from_utf8_lossy(&pout);
        assert!(
            txt.contains(r#""id":"read_wrapped#1","func":"read_wrapped","status":"proven""#),
            "expected variant payload bounds proven by Lean, got:\n{txt}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
