fn lower_bound_nat(haystack: &[u64], needle: u64) -> usize {
    let mut lo = 0usize;
    let mut hi = haystack.len();
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if haystack[mid] < needle {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

fn main() {
    let arr_len = 2048usize;
    let mut sorted = vec![0u64; arr_len];
    let mut running = 3u64;
    for i in 0..arr_len {
        running += ((i * 7 + 5) % 13 + 1) as u64;
        sorted[i] = running;
    }
    let max_val = running + 20;
    let mut pos_sum = 0u64;
    for q in 0..512u64 {
        let needle = (q * 197 + 31) % max_val;
        let idx = lower_bound_nat(&sorted, needle) as u64;
        pos_sum += idx * ((q % 7) + 1);
    }
    println!("{pos_sum}");
}
