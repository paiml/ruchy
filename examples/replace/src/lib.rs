//! How loud a piece of sound is.
//!
//! `peak` and `energy` were plain loops, which are still in `before`.
//! `ruchy replace` wrote the bodies they have now from `meter.ruchy`. To
//! build this crate you need neither Ruchy nor any other crate.

pub mod before;
mod level;

pub use level::{energy, peak};

/// How far the peak stands above the average: 1 for a square wave, and 0
/// for silence.
pub fn crest(x: &[f32]) -> f32 {
    let mean = energy(x) / x.len().max(1) as f32;
    if mean > 0.0 {
        peak(x) / mean.sqrt()
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Samples from -1 to 1, the same each time.
    fn samples(len: usize) -> Vec<f32> {
        let mut s = 7u32;
        let next = || {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (s >> 8) as f32 / 8_388_608.0 - 1.0
        };
        std::iter::repeat_with(next).take(len).collect()
    }

    #[test]
    fn the_peak_is_the_one_it_was() {
        for len in 0..100 {
            let mut x = samples(len);
            assert_eq!(peak(&x).to_bits(), before::peak(&x).to_bits());
            for odd in [f32::NAN, -0.0, f32::NEG_INFINITY] {
                if let Some(v) = x.get_mut(len / 2) {
                    *v = odd;
                }
                assert_eq!(peak(&x).to_bits(), before::peak(&x).to_bits());
            }
        }
    }

    #[test]
    fn the_energy_is_near_the_one_it_was() {
        for len in 0..1000 {
            let x = samples(len);
            let (now, was) = (energy(&x), before::energy(&x));
            assert!((now - was).abs() <= was * 1e-4, "{len}: {now} {was}");
        }
    }

    #[test]
    fn a_square_wave_has_crest_one() {
        assert_eq!(crest(&[0.5, -0.5].repeat(50)), 1.0);
        assert_eq!(crest(&[0.0; 9]), 0.0);
        assert_eq!(crest(&[]), 0.0);
    }
}
