let (blocks, rest) = xs.as_chunks::<128>();
let mut total = 0usize;
for some in blocks.chunks(31) {
    let mut lanes = [0u8; 128];
    for block in some {
        for (lane, x) in lanes.iter_mut().zip(block) {
            *lane = lane.wrapping_add(u8::from(*x == c));
        }
    }
    let mut sums = [0u8; 16];
    for row in lanes.as_chunks::<16>().0 {
        for (sum, n) in sums.iter_mut().zip(row) {
            *sum = sum.wrapping_add(*n);
        }
    }
    total += sums.iter().map(|n| usize::from(*n)).sum::<usize>();
}
let mut n = 0u8;
for x in rest {
    n = n.wrapping_add(u8::from(*x == c));
}
total + usize::from(n)
