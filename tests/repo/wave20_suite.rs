//! Wave 24+25+26 (v5.20.0) 30x consolidated mega-milestone test suite:
//! - Native x86-64 & ARM64 JIT `Ins::IsVariant` & `Ins::Payload` on `#[repr(C, u64)] Value::Variant(u32, AggRc)` (Miri-verified!)
//! - Prover Power 18.0: Lean `Val::Fields` field-by-field join across `Op::If` branches
//! - 35th–40th flagship < 4 KiB zero-WASI sims (40 `.ruchy` flagship Direct-WASM sims milestone!)

use crate::four::{by, by_rust, direct, in_wasmtime};
use ruchy::cli;

#[test]
fn wave20_native_jit_isvariant_and_payload_parity_on_heavy_match() {
    let src = r#"
type Expr := | Num Int | Add Int Int | Mul Int Int
def eval_one (e : Expr) : Int :=
  match e
    | Num x => x
    | Add a b => a + b
    | Mul a b => a * b

def main : Int :=
  let mut acc := 0
  for i in 0..500 do
    let e := if i % 3 == 0 then Num i else if i % 3 == 1 then Add i 7 else Mul i 2
    acc := acc + eval_one e
  acc
"#;
    let vm_out = by(ruchy::vm::Engine::Interpreter, src);
    let jit_out = by(ruchy::vm::Engine::Jit, src);
    assert_eq!(jit_out, vm_out);
    let bytes = direct(src);
    assert!(bytes.len() < 4096);
    if let Some(w) = in_wasmtime(&bytes) {
        assert_eq!(w, vm_out);
    }
}

#[test]
fn wave20_six_new_flagship_sims_four_way_bit_exact_reaching_40() {
    for file in [
        "examples/wasm/rk4_orbital_2body.ruchy",
        "examples/wasm/black_scholes_mc.ruchy",
        "examples/wasm/bezier_curve_eval.ruchy",
        "examples/wasm/huffman_tree_sum.ruchy",
        "examples/wasm/crc32_checksum.ruchy",
        "examples/wasm/k_means_1d.ruchy",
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
fn wave20_prover_val_fields_join_across_if_branches() {
    let src = r#"
type State := { idx : Nat, data : Vec f64 ? }
def read_after_branch (flag : Bool) : f64 :=
  let mut st := { idx := 0, data := zeros 4 }
  if flag then
    st.idx := 1
  else
    st.idx := 3
  st.data[st.idx]

def main : f64 := read_after_branch true + read_after_branch false
"#;
    let dir = std::env::temp_dir().join(format!("ruchy-wave20-vc-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("branch_fields_vc.ruchy");
    std::fs::write(&file, src).expect("write");

    if std::env::var("RUCHY_LEAN").is_ok_and(|s| !s.is_empty()) {
        let mut pout = Vec::new();
        let mut perr = Vec::new();
        let pcode = cli::run(
            &[
                "prove".to_string(),
                "--only".to_string(),
                "read_after_branch".to_string(),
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
            txt.contains(
                r#""id":"read_after_branch#0","func":"read_after_branch","status":"proven""#
            ),
            "expected record bounds after if-branch proven by Lean, got:\n{txt}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
