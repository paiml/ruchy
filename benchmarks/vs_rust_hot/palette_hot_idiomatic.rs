fn hot_palette(n: i64, pal: &[i64; 32]) -> i64 {
    (0..n).fold(0i64, |luma, i| {
        luma + pal[((i * 3) % 32) as usize] * 3
             + pal[((i * 3 + 1) % 32) as usize] * 6
             + pal[((i * 3 + 2) % 32) as usize]
    })
}
fn main() {
    let p = [12i64, 45, 78, 23, 56, 89, 34, 67, 90, 11, 44, 77, 22, 55, 88, 33, 66, 99, 14, 47, 80, 25, 58, 91, 36, 69, 92, 13, 46, 79, 24, 57];
    println!("{}", hot_palette(std::hint::black_box(15_000_000), std::hint::black_box(&p)));
}
