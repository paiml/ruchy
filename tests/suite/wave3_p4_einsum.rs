//! Wave 3 Pillar 4: `einsum` transpilation + 100% `APRENDER` coverage assertion
//! (all 45 `aprender` built-ins transpiled to `#![forbid(unsafe_code)]` std-only Rust).

use crate::four::rust_agrees;

#[test]
fn all_45_aprender_builtins_are_transpiled() {
    for entry in ruchy::prelude::APRENDER {
        assert!(
            ruchy::rust::PRIMS.contains(&entry.name),
            "APRENDER built-in `{}` is missing from rust::PRIMS",
            entry.name
        );
    }
}

#[test]
fn einsum_contractions_and_errors_match_interpreter() {
    rust_agrees("def main : Result (Vec Nat ?, Vec f32 ?) TensorError := einsum \"ij,jk->ki\" [2, 2] [1.0, 2.0, 3.0, 4.0] [2, 2] [5.0, 6.0, 7.0, 8.0]\n");
    rust_agrees("def main : Result (Vec Nat ?, Vec f32 ?) TensorError := einsum \"ij,j->i\" [2, 3] [1.0, 2.0, 3.0, 4.0, 5.0, 6.0] [3] [1.0, 0.0, 2.0]\n");
    rust_agrees("def main : Result (Vec Nat ?, Vec f32 ?) TensorError := einsum \"i,i->\" [3] [1.0, 2.0, 3.0] [3] [4.0, 5.0, 6.0]\n");
    rust_agrees("def main : Result (Vec Nat ?, Vec f32 ?) TensorError := einsum \"ij,jk->iz\" [2, 2] [1.0, 2.0, 3.0, 4.0] [2, 2] [5.0, 6.0, 7.0, 8.0]\n");
    rust_agrees("def main : Result (Vec Nat ?, Vec f32 ?) TensorError := einsum \"ij,jk->ik\" [2, 2] [1.0, 2.0, 3.0, 4.0] [3, 2] [1.0, 2.0, 3.0, 4.0, 5.0, 6.0]\n");
}
