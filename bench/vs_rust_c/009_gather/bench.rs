fn main() {
    let tbl_sz = 256usize;
    let table: Vec<u64> = (0..tbl_sz).map(|i| ((i * 37 + 11) % 997) as u64).collect();
    let mut cursor = 17usize;
    let mut accum = 0u64;
    for _ in 0..2048 {
        cursor = (cursor * 73 + 19) % tbl_sz;
        accum += table[cursor];
    }
    println!("{accum}");
}
