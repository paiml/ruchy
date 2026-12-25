//! Wave 2 Pillar 1: 100% aprender-fft transpilation (`fft2`, `fft3`, `ifft3`, `fft_batched`)
//! verified bit-exact against the interpreter (including error variants).

use crate::four::rust_agrees;

#[test]
fn fft2_fft3_ifft3_and_fft_batched_match_interpreter() {
    rust_agrees("def main : Result (Vec f32 ?, Vec f32 ?) FftError := fft2 [1.0, 2.0, 3.0, 4.0] [0.0, 0.0, 0.0, 0.0] 2 2\n");
    rust_agrees("def main : Result (Vec f32 ?, Vec f32 ?) FftError := fft2 [1.0, 2.0, 3.0, 4.0] [0.0, 0.0, 0.0, 0.0] 2 4\n");
    rust_agrees("def main : Result (Vec f32 ?, Vec f32 ?) FftError := fft3 [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0] [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0] 2 2 2\n");
    rust_agrees("def main : Result (Vec f32 ?, Vec f32 ?) FftError := ifft3 [36.0, -4.0, -8.0, 0.0, -16.0, 0.0, 0.0, 0.0] [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0] 2 2 2\n");
    rust_agrees("def main : Result (Vec f32 ?, Vec f32 ?) FftError := fft_batched [1.0, 2.0, 3.0, 4.0] [0.0, 0.0, 0.0, 0.0] 2 2 false\n");
    rust_agrees("def main : Result (Vec f32 ?, Vec f32 ?) FftError := fft_batched [1.0, 2.0, 3.0] [0.0, 0.0, 0.0] 3 1 false\n");
}
