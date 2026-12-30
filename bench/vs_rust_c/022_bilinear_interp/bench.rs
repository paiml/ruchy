fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

fn main() {
    let dim = 16usize;
    let mut field = vec![0.0f64; dim * dim];
    for y in 0..dim {
        for x in 0..dim {
            field[y * dim + x] = ((y * 7 + x * 11) % 37) as f64 * 0.25;
        }
    }
    let mut total = 0.0f64;
    for qy in 0..(dim - 1) {
        for qx in 0..(dim - 1) {
            let u = ((qx + 1) % 4) as f64 * 0.25;
            let v = ((qy + 2) % 4) as f64 * 0.25;
            let top = lerp(field[qy * dim + qx], field[qy * dim + qx + 1], u);
            let bot = lerp(field[(qy + 1) * dim + qx], field[(qy + 1) * dim + qx + 1], u);
            total += lerp(top, bot, v);
        }
    }
    println!("{:.1}", (total * 100.0).round());
}
