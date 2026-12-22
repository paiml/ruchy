//! The two functions that take the time, in a file that uses nothing else
//! of the crate: `ruchy replace` compiles it by itself to time it.

// The loops it writes go over the numbers of the parallel sums.
#![allow(clippy::needless_range_loop)]

/// The largest distance from zero.
pub fn peak(x: &[f32]) -> f32 {
    // ruchy replace ../meter.ruchy:peak chunks
    let v1 = x.len() as u64;
    let mut v2: [f32; 8] = [0.0; 8];
    let mut v3: u64 = 0;
    assert!(v3.checked_add(8).is_some(), "integer overflow");
    let v4 = v1.saturating_sub(v3) / 8 * 8;
    if v4 > 0 {
        let v5 = usize::try_from(v3).expect("index out of bounds");
        let v6 = usize::try_from(v4).expect("index out of bounds");
        for v7 in x[v5..][..v6].as_chunks::<8>().0.iter() {
            for v8 in 0..8 {
                let v9 = v7[v8].abs();
                let v10: f32 = if v9 > v2[v8] { v9 } else { v2[v8] };
                v2[v8] = v10;
            }
        }
        v3 = v3.checked_add(v4).expect("integer overflow");
    }
    let mut v11: f32 = 0.0;
    for v12 in 0..8 {
        v11 = if v2[v12] > v11 { v2[v12] } else { v11 };
    }
    let v13 = v1.saturating_sub(v3);
    if v13 > 0 {
        let v14 = usize::try_from(v3).expect("index out of bounds");
        let v15 = usize::try_from(v13).expect("index out of bounds");
        for &v16 in x[v14..][..v15].iter() {
            let v17 = v16.abs();
            v11 = if v17 > v11 { v17 } else { v11 };
        }
    }
    v11
}

/// The sum of the squares.
pub fn energy(x: &[f32]) -> f32 {
    // ruchy replace ../meter.ruchy:energy chunks new-order
    let v1 = x.len() as u64;
    let mut v2: [f32; 16] = [0.0; 16];
    let mut v3: u64 = 0;
    assert!(v3.checked_add(16).is_some(), "integer overflow");
    let v4 = v1.saturating_sub(v3) / 16 * 16;
    if v4 > 0 {
        let v5 = usize::try_from(v3).expect("index out of bounds");
        let v6 = usize::try_from(v4).expect("index out of bounds");
        for v7 in x[v5..][..v6].as_chunks::<16>().0.iter() {
            for v8 in 0..16 {
                v2[v8] += v7[v8] * v7[v8];
            }
        }
        v3 = v3.checked_add(v4).expect("integer overflow");
    }
    let mut v9: f32 = 0.0;
    for v10 in 0..16 {
        v9 += v2[v10];
    }
    let v11 = v1.saturating_sub(v3);
    if v11 > 0 {
        let v12 = usize::try_from(v3).expect("index out of bounds");
        let v13 = usize::try_from(v11).expect("index out of bounds");
        for &v14 in x[v12..][..v13].iter() {
            v9 += v14 * v14;
        }
    }
    v9
}
