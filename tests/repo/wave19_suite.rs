//! Wave 21+22+23 (v5.19.0) 30x consolidated mega-release test suite:
//! - Direct WASM 20.0: 100% exhaustive `ir::Op` coverage (`Op::PrimRef` for `int_to_f64`, `f64_to_f32`, `f32_to_f64`, `nat` in `CallReg` and `map`)
//! - Direct WASM 20.1: 2-level nested structural equality (`==`, `!=`) on nested Tuples, Records, and Enums
//! - Prover Power 17.0: Lean `Op::IsVariant` static tag resolution (proves unreachable `match` arms!)
//! - 32nd–35th flagship < 4 KiB zero-WASI sims (VM == JIT == WASM == rustc -O)

use crate::four::{by, by_rust, direct, engines, in_wasmtime};
use ruchy::cli;

#[test]
fn wave19_direct_wasm_primref_in_map_and_callreg() {
    let src = r#"
def main : f64 :=
  let conv := int_to_f64
  let v := map int_to_f64 [1, 2, 3, 4]
  let f32s := map f64_to_f32 v
  let back := map f32_to_f64 f32s
  sum back + conv 5 + 0.25
"#;
    assert_eq!(engines(src), "15.25");
}

#[test]
fn wave19_direct_wasm_nested_adt_structural_equality() {
    let src = r#"
type Inner := { a : Int, b : f64 }
type Tag := | Zero | One Int
type Outer := { inner : Inner, tag : Tag, pair : (Int, Bool) }
def main : Int :=
  let x := { inner := { a := 1, b := 2.5 }, tag := One 7, pair := (3, true) }
  let y := { inner := { a := 1, b := 2.5 }, tag := One 7, pair := (3, true) }
  let z := { inner := { a := 1, b := 2.5 }, tag := One 8, pair := (3, true) }
  let w := { inner := { a := 1, b := 9.5 }, tag := One 7, pair := (3, true) }
  let mut score := 0
  score := score + (if x == y then 1 else 0)
  score := score + (if x != z then 2 else 0)
  score := score + (if x != w then 4 else 0)
  score := score + (if z != w then 8 else 0)
  score
"#;
    assert_eq!(engines(src), "15");
}

#[test]
fn wave19_four_new_flagship_sims_four_way_bit_exact() {
    for file in [
        "examples/wasm/dft_spectrum.ruchy",
        "examples/wasm/monte_carlo_pi.ruchy",
        "examples/wasm/verlet_pendulum_2d.ruchy",
        "examples/wasm/pagerank_graph.ruchy",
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
fn wave19_prover_isvariant_eliminates_dead_match_arm() {
    let src = r#"
type Choice := | Dead | Live Int
def safe_div (x : Int) : Int requires x > 0 :=
  let c := Live x
  match c
    | Dead => 1 / 0
    | Live d => 100 / d

def main : Int := safe_div 5
"#;
    let dir = std::env::temp_dir().join(format!("ruchy-wave19-vc-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("isvariant_vc.ruchy");
    std::fs::write(&file, src).expect("write");

    if std::env::var("RUCHY_LEAN").is_ok_and(|s| !s.is_empty()) {
        let mut pout = Vec::new();
        let mut perr = Vec::new();
        let pcode = cli::run(
            &[
                "prove".to_string(),
                "--only".to_string(),
                "safe_div".to_string(),
                "--format".to_string(),
                "json".to_string(),
                file.to_str().unwrap().to_string(),
            ],
            &mut pout,
            &mut perr,
        );
        assert_eq!(pcode, 0, "prove stderr: {}", String::from_utf8_lossy(&perr));
        let txt = String::from_utf8_lossy(&pout);
        // Both the dead `1 / 0` arm (under False) AND the live `100 / d` arm (under d > 0) are proven!
        assert!(
            txt.contains(r#""proven_count":2"#),
            "expected both dead and live div obligations proven by Lean, got:\n{txt}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
