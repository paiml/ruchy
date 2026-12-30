fn main() {
    let mut bins = [0u64; 16];
    for s in 0..4096u64 {
        let bucket = ((s * s + 3 * s + 5) % 16) as usize;
        bins[bucket] += 1;
    }
    let weighted: u64 = bins.iter().enumerate().map(|(b, &c)| c * (b as u64 + 1)).sum();
    println!("{weighted}");
}
