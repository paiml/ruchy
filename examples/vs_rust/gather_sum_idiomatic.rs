fn main() {
    let tbl = [10i64, 20, 30, 40, 50, 60, 70, 80];
    let idx = [7usize, 2, 5, 0, 4, 1, 6, 3];
    let acc: i64 = idx.iter().filter_map(|&k| tbl.get(k)).sum();
    println!("{acc}");
}
