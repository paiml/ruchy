fn zigzag_encode(prev: u64, curr: u64) -> u64 {
    if curr >= prev {
        (curr - prev) * 2
    } else {
        (prev - curr) * 2 - 1
    }
}

fn varint_len_and_hash(mut rem: u64) -> (u64, u64) {
    let mut bytes = 1u64;
    let mut h = 0u64;
    while rem >= 128 {
        h += (rem & 0x7f) + 128;
        rem >>= 7;
        bytes += 1;
    }
    h += rem;
    (bytes, h)
}

fn main() {
    let mut prev = 1000u64;
    let mut total_bytes = 0u64;
    let mut total_hash = 0u64;
    for i in 0..256u64 {
        let jitter = ((i * 29 + 11) % 37) * 7;
        let curr = 1000 + i * 50 + jitter;
        let zz = zigzag_encode(prev, curr);
        let (b, h) = varint_len_and_hash(zz);
        total_bytes += b;
        total_hash = (total_hash + h) % 1_000_003;
        prev = curr;
    }
    println!("{}", total_bytes * 1_000_000 + total_hash);
}
