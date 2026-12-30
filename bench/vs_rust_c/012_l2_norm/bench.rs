fn euclidean_norm(coords: &[f64]) -> f64 {
    coords.iter().map(|&v| v * v).sum::<f64>().sqrt()
}

fn main() {
    let coords: Vec<f64> = (0..1024)
        .map(|d| ((d * 9 + 4) % 25) as f64 * 0.125 - 1.25)
        .collect();
    println!("{:.1}", (euclidean_norm(&coords) * 1000.0).round());
}
