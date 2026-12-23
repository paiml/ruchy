let (blocks, rest) = xs.as_chunks::<128>();
let mut total = 0usize;
for some in blocks.chunks(255) {
    let mut lanes = [0u8; 128];
    for block in some {
        for (lane, x) in lanes.iter_mut().zip(block) {
            *lane = lane.wrapping_add(u8::from(*x == c));
        }
    }
    total += usize::from(lanes.iter().map(|n| u16::from(*n)).sum::<u16>());
}
let (small, rest) = rest.as_chunks::<16>();
let mut lanes = [0u8; 16];
for block in small {
    for (lane, x) in lanes.iter_mut().zip(block) {
        *lane = lane.wrapping_add(u8::from(*x == c));
    }
}
let mut n = 0u8;
for lane in lanes {
    n = n.wrapping_add(lane);
}
for x in rest {
    n = n.wrapping_add(u8::from(*x == c));
}
total + usize::from(n)
