fn hot_stencil(n: i64, grid: &[i64; 64]) -> i64 {
    let mut acc = 0i64;
    for i in 0..n {
        let r = ((i % 6) + 1) as usize;
        let c = (((i * 5) % 6) + 1) as usize;
        unsafe {
            acc += *grid.get_unchecked(r * 8 + c) * 2
                - *grid.get_unchecked((r - 1) * 8 + c)
                - *grid.get_unchecked((r + 1) * 8 + c);
        }
    }
    acc
}
fn main() {
    let g = [
        3i64, 7, 11, 13, 17, 19, 23, 29,
        31, 37, 41, 43, 47, 53, 59, 61,
        67, 71, 73, 79, 83, 89, 97, 101,
        103, 107, 109, 113, 127, 131, 137, 139,
        149, 151, 157, 163, 167, 173, 179, 181,
        191, 193, 197, 199, 211, 223, 227, 229,
        233, 239, 241, 251, 257, 263, 269, 271,
        277, 281, 283, 293, 307, 311, 313, 317,
    ];
    println!("{}", hot_stencil(std::hint::black_box(10_000_000), std::hint::black_box(&g)));
}
