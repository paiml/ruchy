//! Wave 3 Pillar 2: 100% `aprender-solve` BLAS-3 transpilation
//! (`syrk`, `syr2k`, `trmm`, `symm`, `trsm`) verified bit-exact against VM.

use crate::four::rust_agrees;

#[test]
fn blas3_syrk_syr2k_trmm_symm_and_trsm_match_interpreter() {
    rust_agrees("def main : Result (Vec f32 ?) SolveError := syrk [1.0, 2.0, 3.0, 4.0] 2 2 2.0 3.0 [1.0, 1.0, 1.0, 1.0]\n");
    rust_agrees("def main : Result (Vec f32 ?) SolveError := syrk [1.0, 2.0, 3.0] 2 2 2.0 3.0 [1.0, 1.0, 1.0, 1.0]\n");
    rust_agrees("def main : Result (Vec f32 ?) SolveError := syr2k [1.0, 2.0, 3.0, 4.0] [1.0, 0.0, 0.0, 1.0] 2 2 1.0 0.0 [0.0, 0.0, 0.0, 0.0]\n");
    rust_agrees("def main : Result (Vec f32 ?) SolveError := trmm [2.0, 9.0, 3.0, 4.0] 2 2 2.0 [1.0, 2.0, 3.0, 4.0]\n");
    rust_agrees("def main : Result (Vec f32 ?) SolveError := symm [1.0, 2.0, 2.0, 3.0] [1.0, 2.0] 2 1 2.0 1.0 [1.0, 1.0]\n");
    rust_agrees("def main : Result (Vec f32 ?) SolveError := trsm [2.0, 9.0, 3.0, 4.0] 2 2 Lower Stored [2.0, 4.0, 15.0, 22.0]\n");
    rust_agrees("def main : Result (Vec f32 ?) SolveError := trsm [0.0, 0.0, 0.0, 0.0] 2 1 Upper Stored [1.0, 1.0]\n");
}
