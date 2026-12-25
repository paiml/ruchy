//! Wave 2 Pillar 2: `aprender-sparse` transpilation (`csr`, `sparse_identity`,
//! `sparse_dense`, `spmm`, `spgemm`) verified bit-exact against the interpreter.

use crate::four::rust_agrees;

#[test]
fn sparse_csr_identity_dense_spmm_and_spgemm_match_interpreter() {
    rust_agrees(
        "def main : Result Nat SparseError := csr 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0]\n",
    );
    rust_agrees(
        "def main : Result Nat SparseError := csr 2 3 [0, 3, 2] [0, 2, 1] [1.0, 2.0, 3.0]\n",
    );
    rust_agrees(
        "def main : Result (Vec Nat ?, Vec Nat ?, Vec f32 ?) SparseError := sparse_identity 2\n",
    );
    rust_agrees("def main : Result (Vec Nat ?, Vec Nat ?, Vec f32 ?) SparseError := sparse_identity 4294967296\n");
    rust_agrees("def main : Result (Vec f32 ?) SparseError := sparse_dense 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0]\n");
    rust_agrees("def main : Result (Vec f32 ?) SparseError := spmm 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] [1.0, 2.0, 3.0, 4.0, 5.0, 6.0] 2\n");
    rust_agrees("def main : Result (Vec f32 ?) SparseError := spmm 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] [1.0, 2.0, 3.0, 4.0, 5.0, 6.0] 3\n");
    rust_agrees("def main : Result (Vec Nat ?, Vec Nat ?, Vec f32 ?) SparseError := spgemm 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] 3 3 [0, 1, 2, 3] [0, 1, 2] [1.0, 1.0, 1.0]\n");
    rust_agrees("def main : Result (Vec Nat ?, Vec Nat ?, Vec f32 ?) SparseError := spgemm 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0]\n");
}
