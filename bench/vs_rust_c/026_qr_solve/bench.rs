fn main() {
    let xs = [0.0f64, 1.0, 2.0, 3.0];
    let ys = [1.0f64, 3.0, 5.0, 7.0];
    let n = xs.len() as f64;
    let sx: f64 = xs.iter().sum();
    let sy: f64 = ys.iter().sum();
    let sxx: f64 = xs.iter().map(|x| x * x).sum();
    let sxy: f64 = xs.iter().zip(ys.iter()).map(|(x, y)| x * y).sum();
    let slope = (n * sxy - sx * sy) / (n * sxx - sx * sx);
    let intercept = (sy - slope * sx) / n;
    println!("{:.1}", ((intercept + slope) * 1000.0).round());
}
