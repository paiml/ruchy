//! Wave 2 Pillar 3: `aprender-tensor` transpilation (`tensor`, `reshape`,
//! `matmul`, `batch_matmul`, `outer`, `trace`) verified bit-exact against VM.

use crate::four::rust_agrees;

#[test]
fn tensor_reshape_matmul_batch_matmul_outer_and_trace_match_interpreter() {
    rust_agrees(
        "def main : Result (Vec f32 ?) TensorError := tensor [2, 2] [1.0, 2.0, 3.0, 4.0]\n",
    );
    rust_agrees(
        "def main : Result (Vec f32 ?) TensorError := tensor [2, 3] [1.0, 2.0, 3.0, 4.0]\n",
    );
    rust_agrees(
        "def main : Result (Vec f32 ?) TensorError := reshape [2, 2] [1.0, 2.0, 3.0, 4.0] [4]\n",
    );
    rust_agrees(
        "def main : Result (Vec f32 ?) TensorError := reshape [2, 2] [1.0, 2.0, 3.0, 4.0] [3]\n",
    );
    rust_agrees("def main : Result (Vec Nat ?, Vec f32 ?) TensorError := matmul [2, 2] [1.0, 2.0, 3.0, 4.0] [2, 2] [5.0, 6.0, 7.0, 8.0]\n");
    rust_agrees("def main : Result (Vec Nat ?, Vec f32 ?) TensorError := matmul [2, 2] [1.0, 2.0, 3.0, 4.0] [1, 4] [5.0, 6.0, 7.0, 8.0]\n");
    rust_agrees("def main : Result (Vec Nat ?, Vec f32 ?) TensorError := batch_matmul [1, 2, 2] [1.0, 2.0, 3.0, 4.0] [1, 2, 2] [5.0, 6.0, 7.0, 8.0]\n");
    rust_agrees("def main : Result (Vec Nat ?, Vec f32 ?) TensorError := outer [2] [1.0, 2.0] [3] [3.0, 4.0, 5.0]\n");
    rust_agrees("def main : Result f32 TensorError := trace [2, 2] [1.0, 2.0, 3.0, 4.0]\n");
    rust_agrees("def main : Result f32 TensorError := trace [1, 4] [1.0, 2.0, 3.0, 4.0]\n");
}
