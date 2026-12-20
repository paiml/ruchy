fn chol3_trace(a: [[f64; 3]; 3]) -> f64 {
    let mut l = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..=i {
            let s: f64 = (0..j).map(|k| l[i][k] * l[j][k]).sum();
            l[i][j] = if i == j { (a[i][i] - s).sqrt() } else { (a[i][j] - s) / l[j][j] };
        }
    }
    l[0][0] + l[1][1] + l[2][2]
}
fn main() { println!("{:?}", chol3_trace([[4.0,2.0,0.0],[2.0,5.0,1.0],[0.0,1.0,3.0]])); }
