//! Written by `ruchy replace --new-order bench/kernels/dot.ruchy:dot
//! bench/kernels/dot.rs:dot` over a loop that adds one product at a time.

pub fn dot(a: &[f32], b: &[f32]) -> f32 {
    // ruchy replace dot.ruchy:dot chunks new-order
    let v1 = a.len() as u64;
    let v2 = (v1 / 32).checked_mul(32).expect("integer overflow");
    let mut v3: [f32; 32] = [0.0; 32];
    let mut v4: u64 = 0;
    while v4 < v2 {
        let v5: u64 = if v2.checked_sub(v4).expect("integer overflow") < 4096 {
            v2
        } else {
            v4.checked_add(4096).expect("integer overflow")
        };
        let mut v6: [f32; 32] = [0.0; 32];
        let v7 = v5
            .saturating_sub(v4)
            .checked_next_multiple_of(32)
            .expect("integer overflow");
        if v7 > 0 {
            let v8 = usize::try_from(v4).expect("index out of bounds");
            let v9 = usize::try_from(v7).expect("index out of bounds");
            for (v10, v11) in a[v8..][..v9]
                .as_chunks::<32>()
                .0
                .iter()
                .zip(b[v8..][..v9].as_chunks::<32>().0.iter())
            {
                for v12 in 0..32 {
                    v6[v12] = v10[v12].mul_add(v11[v12], v6[v12]);
                }
            }
            v4 = v4.checked_add(v7).expect("integer overflow");
        }
        for v13 in 0..32 {
            v3[v13] += v6[v13];
        }
    }
    for v14 in 0..16 {
        v3[v14] += v3[v14 + 16];
    }
    let mut v15: [f32; 8] = [0.0; 8];
    for v16 in 0..8 {
        v15[v16] = v3[v16] + v3[v16 + 8];
    }
    assert!(v4.checked_add(8).is_some(), "integer overflow");
    let v17 = v1.saturating_sub(v4) / 8 * 8;
    if v17 > 0 {
        let v18 = usize::try_from(v4).expect("index out of bounds");
        let v19 = usize::try_from(v17).expect("index out of bounds");
        for (v20, v21) in a[v18..][..v19]
            .as_chunks::<8>()
            .0
            .iter()
            .zip(b[v18..][..v19].as_chunks::<8>().0.iter())
        {
            for v22 in 0..8 {
                v15[v22] = v20[v22].mul_add(v21[v22], v15[v22]);
            }
        }
        v4 = v4.checked_add(v17).expect("integer overflow");
    }
    let mut v23: f32 = 0.0;
    let v24 = v1.saturating_sub(v4);
    if v24 > 0 {
        let v25 = usize::try_from(v4).expect("index out of bounds");
        let v26 = usize::try_from(v24).expect("index out of bounds");
        for (&v27, &v28) in a[v25..][..v26].iter().zip(b[v25..][..v26].iter()) {
            v23 = v27.mul_add(v28, v23);
        }
    }
    for v29 in 0..4 {
        v15[v29] += v15[v29 + 4];
    }
    v15[0] + v15[2] + (v15[1] + v15[3]) + v23
}
