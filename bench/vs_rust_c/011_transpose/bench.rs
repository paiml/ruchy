fn main() {
    let side = 32usize;
    let mut grid = vec![0u64; side * side];
    let mut trans = vec![0u64; side * side];
    for r in 0..side {
        for c in 0..side {
            grid[r * side + c] = ((r * 17 + c * 5 + 3) % 101) as u64;
        }
    }
    for r in 0..side {
        for c in 0..side {
            trans[c * side + r] = grid[r * side + c];
        }
    }
    let digest: u64 = trans
        .iter()
        .enumerate()
        .map(|(idx, &v)| v * ((idx % 13) as u64 + 1))
        .sum();
    println!("{digest}");
}
