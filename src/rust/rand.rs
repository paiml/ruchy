//! Demand-driven standalone Rust helpers for counter-based deterministic PRNGs
//! (`philox` = Philox-4x32-10, `threefry` = Threefry-4x64-20, Salmon et al. SC'11).
//! Bit-identical to `aprender-rand 0.81.0` on every key and counter.

pub(crate) const RUNTIME_RAND: &str = r##"
fn philox4x32_10(key: &[u64], ctr: &[u64]) -> Result<Option<Rc<Vec<u64>>>, Fault> {
    if key.len() != 2 || ctr.len() != 4 {
        return Err(Fault::Internal("philox given wrong vector length"));
    }
    let (Ok(k0), Ok(k1)) = (u32::try_from(key[0]), u32::try_from(key[1])) else {
        return Ok(None);
    };
    let (Ok(mut c0), Ok(mut c1), Ok(mut c2), Ok(mut c3)) = (
        u32::try_from(ctr[0]),
        u32::try_from(ctr[1]),
        u32::try_from(ctr[2]),
        u32::try_from(ctr[3]),
    ) else {
        return Ok(None);
    };
    const M0: u64 = 0xD251_1F53;
    const M1: u64 = 0xCD9E_8D57;
    const W0: u32 = 0x9E37_79B9;
    const W1: u32 = 0xBB67_AE85;
    let (mut rk0, mut rk1) = (k0, k1);
    for r in 0..10 {
        let p0 = M0.wrapping_mul(u64::from(c0));
        let p1 = M1.wrapping_mul(u64::from(c2));
        let (hi0, lo0) = ((p0 >> 32) as u32, p0 as u32);
        let (hi1, lo1) = ((p1 >> 32) as u32, p1 as u32);
        let nc0 = hi1 ^ c1 ^ rk0;
        let nc1 = lo1;
        let nc2 = hi0 ^ c3 ^ rk1;
        let nc3 = lo0;
        c0 = nc0; c1 = nc1; c2 = nc2; c3 = nc3;
        if r < 9 {
            rk0 = rk0.wrapping_add(W0);
            rk1 = rk1.wrapping_add(W1);
        }
    }
    Ok(Some(Rc::new(vec![u64::from(c0), u64::from(c1), u64::from(c2), u64::from(c3)])))
}

fn threefry4x64_20(key: &[u64], ctr: &[u64]) -> Result<Rc<Vec<u64>>, Fault> {
    if key.len() != 4 || ctr.len() != 4 {
        return Err(Fault::Internal("threefry given wrong vector length"));
    }
    const C240: u64 = 0x1BD1_1BDA_A9FC_1A22;
    const R: [[u32; 2]; 8] = [
        [14, 16], [52, 57], [23, 40], [5, 37],
        [25, 33], [46, 12], [58, 22], [32, 32],
    ];
    let ks = [key[0], key[1], key[2], key[3], C240 ^ key[0] ^ key[1] ^ key[2] ^ key[3]];
    let mut x = [
        ctr[0].wrapping_add(ks[0]),
        ctr[1].wrapping_add(ks[1]),
        ctr[2].wrapping_add(ks[2]),
        ctr[3].wrapping_add(ks[3]),
    ];
    for r in 0..20usize {
        let rot = R[r & 7];
        if r % 2 == 0 {
            x[0] = x[0].wrapping_add(x[1]);
            x[1] = x[1].rotate_left(rot[0]) ^ x[0];
            x[2] = x[2].wrapping_add(x[3]);
            x[3] = x[3].rotate_left(rot[1]) ^ x[2];
        } else {
            x[0] = x[0].wrapping_add(x[3]);
            x[3] = x[3].rotate_left(rot[0]) ^ x[0];
            x[2] = x[2].wrapping_add(x[1]);
            x[1] = x[1].rotate_left(rot[1]) ^ x[2];
        }
        if (r + 1) % 4 == 0 {
            let s = (r + 1) / 4;
            x[0] = x[0].wrapping_add(ks[s % 5]);
            x[1] = x[1].wrapping_add(ks[(s + 1) % 5]);
            x[2] = x[2].wrapping_add(ks[(s + 2) % 5]);
            x[3] = x[3].wrapping_add(ks[(s + 3) % 5]).wrapping_add(s as u64);
        }
    }
    Ok(Rc::new(x.to_vec()))
}

fn threefry4x64_20_f64(key: &[u64], ctr: &[u64]) -> Result<Rc<Vec<f64>>, Fault> {
    const SCALE: f64 = 1.0 / 9_007_199_254_740_992.0;
    let words = threefry4x64_20(key, ctr)?;
    Ok(Rc::new(
        words.iter().map(|&w| ((w >> 11) as f64) * SCALE).collect(),
    ))
}
"##;

pub(crate) fn append_needed(body: &str, rt: &mut String) {
    if body.contains("philox4x32_10(")
        || body.contains("threefry4x64_20(")
        || body.contains("threefry4x64_20_f64(")
    {
        rt.push_str(RUNTIME_RAND);
    }
}
