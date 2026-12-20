fn chol4(a: &[f64; 16]) -> Option<[f64; 16]> {
    let mut l = [0.0; 16];
    for i in 0..4 {
        for j in 0..=i {
            let s: f64 = (0..j).map(|k| l[i * 4 + k] * l[j * 4 + k]).sum();
            if i == j {
                let d = a[i * 4 + i] - s;
                if d <= 0.0 { return None; }
                l[i * 4 + j] = d.sqrt();
            } else {
                l[i * 4 + j] = (a[i * 4 + j] - s) / l[j * 4 + j];
            }
        }
    }
    Some(l)
}
fn main() {
    let a = [5.0,1.0,0.0,0.0, 1.0,5.0,1.0,0.0, 0.0,1.0,5.0,1.0, 0.0,0.0,1.0,5.0];
    println!("{:.6}", chol4(&a).map_or(0.0, |l| l[0] * l[5] * l[10] * l[15]));
}
