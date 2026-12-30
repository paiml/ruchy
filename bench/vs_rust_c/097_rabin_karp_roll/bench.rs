const HAY_LEN: usize = 512;
const NDL_LEN: usize = 8;

fn init_inputs(needle: &mut [u64; NDL_LEN], haystack: &mut [u64; HAY_LEN]) {
    for (k, slot) in needle.iter_mut().enumerate() {
        *slot = ((k * 3 + 2) % 7 + 1) as u64;
    }
    for (i, slot) in haystack.iter_mut().enumerate() {
        let pos = i % 29;
        *slot = if pos < NDL_LEN {
            needle[pos]
        } else {
            ((i * 11 + 4) % 7 + 1) as u64
        };
    }
}

fn main() {
    const BASE: u64 = 31;
    const PRIME: u64 = 1_000_000_007;
    let mut needle = [0u64; NDL_LEN];
    let mut haystack = [0u64; HAY_LEN];
    init_inputs(&mut needle, &mut haystack);
    let mut high_pow = 1u64;
    for _ in 1..NDL_LEN {
        high_pow = (high_pow * BASE) % PRIME;
    }
    let mut ndl_hash = 0u64;
    let mut win_hash = 0u64;
    for k in 0..NDL_LEN {
        ndl_hash = (ndl_hash * BASE + needle[k]) % PRIME;
        win_hash = (win_hash * BASE + haystack[k]) % PRIME;
    }
    let mut verified_hits = 0u64;
    let mut idx_sum = 0u64;
    let windows = HAY_LEN - NDL_LEN + 1;
    for start in 0..windows {
        if win_hash == ndl_hash && haystack[start..start + NDL_LEN] == needle {
            verified_hits += 1;
            idx_sum += start as u64;
        }
        if start + NDL_LEN < HAY_LEN {
            let lead = (haystack[start] * high_pow) % PRIME;
            let sub = (win_hash + PRIME - lead) % PRIME;
            win_hash = (sub * BASE + haystack[start + NDL_LEN]) % PRIME;
        }
    }
    println!("{}", verified_hits * 100000 + idx_sum + (win_hash % 997));
}
