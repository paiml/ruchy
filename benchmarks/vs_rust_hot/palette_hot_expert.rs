fn hot_palette(n: i64, pal: &[i64; 32]) -> i64 {
    let mut luma = 0i64;
    for i in 0..n {
        let r = ((i * 3) & 31) as usize;
        let g = ((i * 3 + 1) & 31) as usize;
        let b = ((i * 3 + 2) & 31) as usize;
        luma += unsafe { *pal.get_unchecked(r) * 3 + *pal.get_unchecked(g) * 6 + *pal.get_unchecked(b) };
    }
    luma
}
fn main() {
    let p = [12i64, 45, 78, 23, 56, 89, 34, 67, 90, 11, 44, 77, 22, 55, 88, 33, 66, 99, 14, 47, 80, 25, 58, 91, 36, 69, 92, 13, 46, 79, 24, 57];
    println!("{}", hot_palette(std::hint::black_box(15_000_000), std::hint::black_box(&p)));
}
