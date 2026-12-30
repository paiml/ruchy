fn main() {
    let len = 64usize;
    let mut keys: Vec<u64> = (0..len as u64).map(|i| (i * 53 + 29) % 251).collect();
    for pass in 0..64 {
        let parity = pass % 2;
        for pair in 0..32 {
            let left = pair * 2 + parity;
            if left + 1 < len && keys[left] > keys[left + 1] {
                keys.swap(left, left + 1);
            }
        }
    }
    let weighted: u64 = keys.iter().enumerate().map(|(i, &k)| k * (i as u64 + 1)).sum();
    println!("{weighted}");
}
