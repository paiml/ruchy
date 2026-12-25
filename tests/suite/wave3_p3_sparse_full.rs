//! Wave 3 Pillar 3: 100% `aprender-sparse` transpilation (`masked`,
//! `observed_counts`, `filter_columns`, `column_means`, `sparse_column_means`,
//! `knn_graph`) verified bit-exact against VM.

use crate::four::rust_agrees;

#[test]
fn all_masked_sparse_and_knn_graph_match_interpreter() {
    rust_agrees("def main : Result Nat SparseError := masked 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] [0, 1, 2] [1, 0]\n");
    rust_agrees("def main : Result Nat SparseError := masked 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] [0, 1, 1] [0]\n");
    rust_agrees("def main : Result (Vec Nat ?) SparseError := observed_counts 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] [0, 1, 2] [1, 0]\n");
    rust_agrees("def main : Result (Vec Nat ?, Vec Nat ?, Vec Nat ?, Vec f32 ?, Vec Nat ?, Vec Nat ?) SparseError := filter_columns 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] [0, 1, 2] [1, 0] 1\n");
    rust_agrees("def main : Result (Vec f64 ?) SparseError := column_means 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] [0, 1, 2] [1, 0]\n");
    rust_agrees("def main : Result (Vec f64 ?) SparseError := column_means 1 2 [0, 1] [0] [5.0] [0, 1] [1]\n");
    rust_agrees("def main : Result (Vec f64 ?) SparseError := sparse_column_means 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0]\n");
    rust_agrees("def main : Result (Vec Nat ?, Vec Nat ?, Vec f32 ?) KnnError := knn_graph [0.0, 1.0, 3.0, 7.0] 4 1 1\n");
    rust_agrees("def main : Result (Vec Nat ?, Vec Nat ?, Vec f32 ?) KnnError := knn_graph [0.0, 1.0, 3.0, 7.0] 4 1 4\n");
}
