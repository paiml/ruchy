//! Wave 27+28+29 (v5.21.0) 30x consolidated mega-milestone test suite:
//! - Native x86-64 & ARM64 JIT in-place COW `Ins::SetField` (strong == 1 && weak == 1) + shared-COW deopt parity
//! - Native x86-64 & ARM64 JIT `BinOp::Eq | BinOp::Ne` on `Kind::Bool`
//! - Prover Power 19.0: Lean `Val::Variant` branch join across `Op::If`
//! - 41st–45th flagship < 4 KiB zero-WASI sims (45 `.ruchy` flagship Direct-WASM sims!)

use crate::four::{by, by_rust, direct, in_wasmtime};
use ruchy::cli;

#[test]
fn wave21_jit_setfield_unique_and_shared_cow_plus_bool_eq_ne() {
    let src = r#"
type Box2 := { a : Int, b : Bool }
def main : Int :=
  let mut unique := { a := 0, b := true }
  for i in 0..200 do
    unique.a := unique.a + i
    unique.b := (unique.b == (i % 2 == 0)) != false
  let alias := unique
  unique.a := unique.a + 1000
  let bonus := if unique.b == alias.b && unique.a != alias.a then 1 else 0
  alias.a + unique.a + bonus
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
fn wave21_five_new_flagship_sims_four_way_bit_exact_reaching_45() {
    for file in [
        "examples/wasm/gaussian_elim_3x3.ruchy",
        "examples/wasm/newton_raphson_sys.ruchy",
        "examples/wasm/prime_sieve_count.ruchy",
        "examples/wasm/runge_kutta_sir_age.ruchy",
        "examples/wasm/bellman_ford_path.ruchy",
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
fn wave21_prover_val_variant_branch_join_across_if() {
    let src = r#"
type Wrapped := | Empty | Ready (Vec f64 ?) Nat
def read_joined (flag : Bool) : f64 :=
  let v := zeros 4
  let w := if flag then Ready v 1 else Ready v 3
  match w
    | Empty => 0.0
    | Ready buf idx => buf[idx]

def main : f64 := read_joined true + read_joined false
"#;
    let dir = std::env::temp_dir().join(format!("ruchy-wave21-vc-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("variant_join_vc.ruchy");
    std::fs::write(&file, src).expect("write");

    if std::env::var("RUCHY_LEAN").is_ok_and(|s| !s.is_empty()) {
        let mut pout = Vec::new();
        let mut perr = Vec::new();
        let pcode = cli::run(
            &[
                "prove".to_string(),
                "--only".to_string(),
                "read_joined".to_string(),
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
            txt.contains(r#""id":"read_joined#0","func":"read_joined","status":"proven""#),
            "expected variant bounds after if-branch join proven by Lean, got:\n{txt}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
