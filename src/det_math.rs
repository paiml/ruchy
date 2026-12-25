//! Deterministic, zero-`libm`, zero-FMA IEEE-754 math (`exp_f64`, `ln_f64`,
//! `sqrt_f64`, `sqrt_f32`, `is_finite_f64`, `is_finite_f32`).
//!
//! Every operation uses only IEEE-754 `+`, `-`, `*`, `/`, `sqrt`, and bit-casts
//! so VM, x86-64 JIT, ARM64 JIT, Direct WASM, and transpiled Rust produce
//! bit-identical results across architectures.

// The emitted text has its constants as numbers, and four of its functions
// are used here by a test only.
#![allow(clippy::approx_constant, clippy::excessive_precision)]
#![cfg_attr(not(test), allow(dead_code))]

mod by_hand;
pub use by_hand::*;

/// Standalone Rust source for transpiled programs using `exp_f64` / `ln_f64`.
pub(crate) const RUNTIME_DET_MATH: &str = concat!("\n", include_str!("det_math/emitted.rs"));

// The same text as code of this crate: what the interpreter computes with is
// what a transpiled program gets. The four functions of `by_hand` that `ruchy
// replace` writes have a body of their own; a test holds them to the text.
include!("det_math/emitted.rs");

#[cfg(test)]
mod tests {
    use super::*;

    /// The functions with a body of their own give the bits of the emitted.
    #[test]
    fn what_is_written_twice_is_the_same() {
        let mut given = vec![0.0, 5.0e-324, 1.0e-300, 1.0e-4, 0.5, 1.0, 1.5, 20.0];
        given.extend([709.0, 745.2, 1.0e300, f64::MAX, f64::INFINITY, f64::NAN]);
        given.extend(
            given
                .clone()
                .iter()
                .flat_map(|x| [x.next_up(), x.next_down()]),
        );
        given.extend(given.clone().iter().map(|x| -x));
        let same = |a: f64, b: f64| a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan();
        for &x in &given {
            assert!(same(tanh_f64(x), det_tanh_f64(x)), "tanh {x:?}");
            assert!(same(sigmoid_f64(x), det_sigmoid_f64(x)), "sigmoid {x:?}");
            for (y, z) in [(0.25, 3.0), (-1.0, 1.0), (x, 0.5), (0.5, x)] {
                assert!(
                    same(lerp_f64(x, y, z), det_lerp_f64(x, y, z)),
                    "lerp {x:?} {y:?} {z:?}"
                );
                assert!(
                    same(smoothstep_f64(y, z, x), det_smoothstep_f64(y, z, x)),
                    "smoothstep {y:?} {z:?} {x:?}"
                );
            }
        }
    }
}
