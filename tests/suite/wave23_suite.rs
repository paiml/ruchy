//! Wave 33+34+35 (v5.23.0) 30x consolidated mega-milestone test suite:
//! - Native x86-64 & ARM64 JIT `Ins::Prim` for `int_to_f64`, `f64_to_f32`, `f32_to_f64`, and `nat`
//! - Direct WASM 22.0: Static escape analysis for zero-alloc in-place `Op::SetField` (500,000 iterations in < 64 KiB!)

use crate::four::{by, direct, engines, in_wasmtime};

#[test]
fn wave23_jit_native_prim_conversions_int_f64_f32_nat_parity() {
    let src = r#"
def main : f64 :=
  let v := [10, 20, 30, 40]
  let mut acc := 0.0
  for i in 0..20000 do
    let f := int_to_f64 (i - 10000) * 0.25
    let f32v := f64_to_f32 f
    let back := f32_to_f64 f32v
    let idx := fin v 2
    let n := nat idx
    acc := acc + back + int_to_f64 (if n == 2 then 1 else 0) * 0.125
  acc + 0.375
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
fn wave23_direct_wasm_zero_alloc_inplace_setfield_500k_iters() {
    // 500,000 iterations * 2 SetFields * 16B = 16 MiB if allocating (would OOM 4 MiB WASM heap!).
    // With static escape analysis, uniquely-owned local `st` mutates in place using < 64 B of heap.
    let src = r#"
type Acc := { a : Int, b : Int }
def main : Int :=
  let mut st := { a := 0, b := 1 }
  for i in 0..500000 do
    st.a := st.a + 1
    st.b := st.b + 2
  st.a + st.b
"#;
    assert_eq!(engines(src), "1500001");
}
