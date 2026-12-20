fn cholesky_3x3(a: &[f64; 9]) -> Option<[f64; 9]> {
    let mut l = [0.0f64; 9];
    for i in 0..3 {
        for j in 0..=i {
            let s: f64 = (0..j).map(|k| l[i * 3 + k] * l[j * 3 + k]).sum();
            if i == j {
                let d = a[i * 3 + i] - s;
                if d <= 0.0 { return None; }
                l[i * 3 + j] = d.sqrt();
            } else {
                l[i * 3 + j] = (a[i * 3 + j] - s) / l[j * 3 + j];
            }
        }
    }
    Some(l)
}
fn main() {
    let mat = [4.0, 2.0, 0.0, 2.0, 5.0, 1.0, 0.0, 1.0, 6.0];
    let out = cholesky_3x3(&mat).map_or(-1.0, |l| l[0] + l[4] + l[8] + l[3]);
    println!("{out:.6}");
}
