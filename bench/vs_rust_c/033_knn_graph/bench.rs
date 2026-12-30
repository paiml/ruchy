fn main() {
    let pts = [[0.0f32, 0.0], [1.0, 0.0], [0.0, 2.0], [3.0, 4.0], [6.0, 0.0]];
    let mut total = 0.0f32;
    for i in 0..pts.len() {
        let mut ds: Vec<f32> = (0..pts.len())
            .filter(|&j| j != i)
            .map(|j| {
                let dx = pts[i][0] - pts[j][0];
                let dy = pts[i][1] - pts[j][1];
                dx * dx + dy * dy
            })
            .collect();
        ds.sort_by(|a, b| a.total_cmp(b));
        total += ds[0] + ds[1];
    }
    println!("{:.1}", (total as f64 * 100.0).round());
}
