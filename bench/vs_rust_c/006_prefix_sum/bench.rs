fn inclusive_scan(items: &[u64]) -> u64 {
    let mut running = 0u64;
    let mut grand = 0u64;
    for &v in items {
        running += v;
        grand += running;
    }
    grand
}

fn main() {
    let seq: Vec<u64> = (0..1024u64).map(|i| ((i * 13 + 7) % 19) + 1).collect();
    println!("{}", inclusive_scan(&seq));
}
