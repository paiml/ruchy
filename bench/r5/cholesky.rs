/// The lower factor of a symmetric matrix, by rows.
fn factor(a: &[f64], d: usize) -> Option<Vec<f64>> {
    let mut l = vec![0.0f64; d * d];
    for i in 0..d {
        for j in 0..=i {
            let mut s = a[i * d + j];
            for k in 0..j {
                s -= l[i * d + k] * l[j * d + k];
            }
            if i > j {
                l[i * d + j] = s / l[j * d + j];
            } else if s > 0.0 {
                l[i * d + i] = s.sqrt();
            } else {
                return None;
            }
        }
    }
    Some(l)
}

fn main() {
    let a = [4.0, 2.0, 2.0, 5.0];
    let mut acc = 0.0f64;
    for _ in 0..20_000 {
        acc += factor(&a, 2).map_or(0.0, |l| l[0] + l[3]);
    }
    println!("{acc:?}");
}
