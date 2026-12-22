//! Written by `ruchy replace --new-order bench/kernels/dot.ruchy:dot
//! bench/kernels/dot.rs:dot` over a loop that adds one product at a time.

pub fn dot(a: &[f32], b: &[f32]) -> f32 {
    // ruchy replace dot.ruchy:dot chunks new-order
    let v1 = a.len() as u64;
    let v2 = (v1 / 32).checked_mul(32).expect("integer overflow");
    let v3: u64 = if v2 < 4096 { v2 } else { 4096 };
    let mut v4: [f32; 32] = [0.0; 32];
    let mut v5: u64 = 0;
    let v6 = v3
        .saturating_sub(v5)
        .checked_next_multiple_of(32)
        .expect("integer overflow");
    if v6 > 0 {
        let v7 = usize::try_from(v5).expect("index out of bounds");
        let v8 = usize::try_from(v6).expect("index out of bounds");
        for (v9, v10) in a[v7..][..v8]
            .as_chunks::<32>()
            .0
            .iter()
            .zip(b[v7..][..v8].as_chunks::<32>().0.iter())
        {
            for v11 in 0..32 {
                v4[v11] = v9[v11].mul_add(v10[v11], v4[v11]);
            }
        }
        v5 = v5.checked_add(v6).expect("integer overflow");
    }
    while v5 < v2 {
        let v12: u64 = if v2.checked_sub(v5).expect("integer overflow") < 262144 {
            v2
        } else {
            v5.checked_add(262144).expect("integer overflow")
        };
        let mut v13: [f32; 32] = [0.0; 32];
        while v5 < v12 {
            let v14: u64 = if v12.checked_sub(v5).expect("integer overflow") < 4096 {
                v12
            } else {
                v5.checked_add(4096).expect("integer overflow")
            };
            let mut v15: [f32; 32] = [0.0; 32];
            let v16 = v14
                .saturating_sub(v5)
                .checked_next_multiple_of(32)
                .expect("integer overflow");
            if v16 > 0 {
                let v17 = usize::try_from(v5).expect("index out of bounds");
                let v18 = usize::try_from(v16).expect("index out of bounds");
                for (v19, v20) in a[v17..][..v18]
                    .as_chunks::<32>()
                    .0
                    .iter()
                    .zip(b[v17..][..v18].as_chunks::<32>().0.iter())
                {
                    for v21 in 0..32 {
                        v15[v21] = v19[v21].mul_add(v20[v21], v15[v21]);
                    }
                }
                v5 = v5.checked_add(v16).expect("integer overflow");
            }
            for v22 in 0..32 {
                v13[v22] += v15[v22];
            }
        }
        for v23 in 0..32 {
            v4[v23] += v13[v23];
        }
    }
    for v24 in 0..16 {
        v4[v24] += v4[v24 + 16];
    }
    let mut v25: [f32; 8] = [0.0; 8];
    for v26 in 0..8 {
        v25[v26] = v4[v26] + v4[v26 + 8];
    }
    assert!(v5.checked_add(8).is_some(), "integer overflow");
    let v27 = v1.saturating_sub(v5) / 8 * 8;
    if v27 > 0 {
        let v28 = usize::try_from(v5).expect("index out of bounds");
        let v29 = usize::try_from(v27).expect("index out of bounds");
        for (v30, v31) in a[v28..][..v29]
            .as_chunks::<8>()
            .0
            .iter()
            .zip(b[v28..][..v29].as_chunks::<8>().0.iter())
        {
            for v32 in 0..8 {
                v25[v32] = v30[v32].mul_add(v31[v32], v25[v32]);
            }
        }
        v5 = v5.checked_add(v27).expect("integer overflow");
    }
    let mut v33: f32 = 0.0;
    let v34 = v1.saturating_sub(v5);
    if v34 > 0 {
        let v35 = usize::try_from(v5).expect("index out of bounds");
        let v36 = usize::try_from(v34).expect("index out of bounds");
        for (&v37, &v38) in a[v35..][..v36].iter().zip(b[v35..][..v36].iter()) {
            v33 = v37.mul_add(v38, v33);
        }
    }
    for v39 in 0..4 {
        v25[v39] += v25[v39 + 4];
    }
    v25[0] + v25[2] + (v25[1] + v25[3]) + v33
}
