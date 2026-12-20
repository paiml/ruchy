fn main() {
    let tbl = [10i64, 20, 30, 40, 50, 60, 70, 80];
    let idx = [7usize, 2, 5, 0, 4, 1, 6, 3];
    let mut acc = 0i64;
    for i in 0..8 {
        acc += tbl[idx[i]];
    }
    println!("{acc}");
}
