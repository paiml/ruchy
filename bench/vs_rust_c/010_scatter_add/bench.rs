fn main() {
    let slots = 64usize;
    let mut ledger = vec![0u64; slots];
    for ev in 0..1024usize {
        let target = (ev * 29 + 13) % slots;
        let payload = (ev % 31 + 2) as u64;
        ledger[target] += payload;
    }
    let hash: u64 = ledger.iter().enumerate().map(|(s, &v)| v * (s as u64 + 3)).sum();
    println!("{hash}");
}
