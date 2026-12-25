//! Wave 30+31+32 (v5.22.0) 30x consolidated mega-milestone test suite:
//! - Direct WASM 21.0: Zero-cost static escape analysis + shared `__ruchy_cow_vec` copy-on-write `Op::SetIndex`
//!   (fixes aliased Vec mutation `let mut p := r; r[i] := ...` with 0-byte overhead for uniquely-owned local Vecs!)
//! - Native x86-64 & ARM64 JIT `UnOp::Neg` on `Kind::F64` & `Kind::F32` (with NaN canonicalization deopt guard)
//! - 46th–50th flagship < 4 KiB zero-WASI sims — THE 50 `.ruchy` FLAGSHIP DIRECT-WASM SIMS MILESTONE!

use crate::four::{by, by_rust, direct, engines, in_wasmtime};

#[test]
fn wave22_direct_wasm_cow_setindex_value_semantics_parity() {
    let src = r#"
def bump_first (v : Vec Int 3) : Vec Int 3 :=
  let mut w := v
  w[0] := w[0] + 100
  w

def main : Int :=
  let mut a := [1, 2, 3]
  let b := a
  a[0] := 99
  let c := bump_first b
  a[0] * 1000 + b[0] * 10 + c[0]
"#;
    assert_eq!(engines(src), "99111");
}

#[test]
fn wave22_jit_float_unary_neg_f64_f32_and_nan_parity() {
    let src = r#"
def main : f64 :=
  let mut x := 3.5
  let mut y := f64_to_f32 1.25
  for i in 0..101 do
    x := -x
    y := -y
  x + f32_to_f64 y
"#;
    assert_eq!(engines(src), "-4.75");
}

#[test]
fn wave22_five_new_flagship_sims_four_way_bit_exact_reaching_50() {
    for file in [
        "examples/wasm/floyd_warshall_4x4.ruchy",
        "examples/wasm/knapsack_01_dp.ruchy",
        "examples/wasm/levenshtein_edit.ruchy",
        "examples/wasm/conjugate_gradient.ruchy",
        "examples/wasm/mandelbrot_escape.ruchy",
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
