//! The two functions as they were, to compare with.

/// The largest distance from zero.
pub fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |most, v| most.max(v.abs()))
}

/// The sum of the squares.
pub fn energy(x: &[f32]) -> f32 {
    x.iter().map(|v| v * v).sum()
}
