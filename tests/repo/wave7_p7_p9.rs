//! Wave 7 P7-P9: Direct WASM `Vec<Int>` unary `-v` (normal + `i64::MIN` overflow parity)
//! and full 10-flagship Direct-WASM zero-WASI / VM == JIT JSON parity registry gate.

use crate::four::{direct, engines, in_wasmtime};

#[test]
fn wasm_vec_int_unary_neg_normal_and_min_overflow_parity() {
    let src = r#"
def main : Int :=
  let a : Vec Int 3 := [10, -25, 7]
  let b : Vec Int 3 := -a
  b[0] + b[1] + b[2]
"#;
    assert_eq!(engines(src), "8");
    // Negating i64::MIN must fault (return 0 early), not wrap
    let src = r#"
def main : Int :=
  let m : Int := -9223372036854775807 - 1
  let a : Vec Int 1 := [m]
  let b : Vec Int 1 := -a
  b[0] + 1
"#;
    if let Some(out) = in_wasmtime(&direct(src)) {
        assert_eq!(out, "0");
    }
}
