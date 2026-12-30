fn threefry4x64_20(key: [u64; 4], ctr: [u64; 4]) -> [u64; 4] {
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
    x
}

fn main() {
    let mut fold_sum = 0u64;
    for idx in 0..24u64 {
        let words = threefry4x64_20([11, 22, 33, 44], [idx, 7, 13, 19]);
        fold_sum = fold_sum.wrapping_add(words[0].wrapping_add(words[2]));
    }
    println!("{fold_sum}");
}
