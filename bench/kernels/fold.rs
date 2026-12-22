//! What the CPU does with the sums the two kernels of the dot product give.

/// The blocks of 4,096 elements, and the groups: the first block, then 64
/// blocks at a time.
pub fn parts(len: usize) -> (usize, usize) {
    let blocks = (len / 32 * 32).div_ceil(4096);
    let groups = match blocks {
        0 => 0,
        _ => 1 + (blocks - 1).div_ceil(64),
    };
    (blocks, groups)
}

/// What kernel 2 gives for the sums of kernel 1, on the CPU: for a few
/// blocks this takes less time than to start a kernel.
pub fn groups(sums: &[f32]) -> Vec<f32> {
    let (first, rest) = sums.split_at(sums.len().min(32));
    let mut out = first.to_vec();
    for group in rest.chunks(64 * 32) {
        let mut t = [0.0f32; 32];
        for block in group.as_chunks::<32>().0 {
            for (t, s) in t.iter_mut().zip(block) {
                *t += s;
            }
        }
        out.extend(t);
    }
    out
}

/// The dot product, from the 32 sums of each group and the elements after
/// the last 32: the end of `dot.ruchy`.
pub fn finish(a: &[f32], b: &[f32], groups: &[f32]) -> f32 {
    let mut t = [0.0f32; 32];
    let mut groups = groups.as_chunks::<32>().0.iter();
    if let Some(first) = groups.next() {
        t = *first;
    }
    for group in groups {
        for (t, g) in t.iter_mut().zip(group) {
            *t += g;
        }
    }
    let half: [f32; 16] = std::array::from_fn(|k| t[k] + t[k + 16]);
    let mut r: [f32; 8] = std::array::from_fn(|k| half[k] + half[k + 8]);
    let mut at = a.len() / 32 * 32;
    while at + 8 <= a.len() {
        for (k, r) in r.iter_mut().enumerate() {
            *r = a[at + k].mul_add(b[at + k], *r);
        }
        at += 8;
    }
    let mut last = 0.0f32;
    for (x, y) in a[at..].iter().zip(&b[at..]) {
        last = x.mul_add(*y, last);
    }
    let q: [f32; 4] = std::array::from_fn(|k| r[k] + r[k + 4]);
    q[0] + q[2] + (q[1] + q[3]) + last
}
