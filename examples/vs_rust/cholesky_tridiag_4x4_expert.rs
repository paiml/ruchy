fn main() {
    let a = [5.0f64,1.0,0.0,0.0, 1.0,5.0,1.0,0.0, 0.0,1.0,5.0,1.0, 0.0,0.0,1.0,5.0];
    let mut l = [0.0f64; 16];
    for i in 0..4 {
        for j in 0..=i {
            let mut s = 0.0;
            for k in 0..j { unsafe { s += *l.get_unchecked(i * 4 + k) * *l.get_unchecked(j * 4 + k); } }
            unsafe {
                *l.get_unchecked_mut(i * 4 + j) = if i == j { (*a.get_unchecked(i * 4 + i) - s).sqrt() } else { (*a.get_unchecked(i * 4 + j) - s) / *l.get_unchecked(j * 4 + j) };
            }
        }
    }
    println!("{:.6}", l[0] * l[5] * l[10] * l[15]);
}
