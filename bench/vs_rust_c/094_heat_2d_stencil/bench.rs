fn main() {
    const SIDE: usize = 16;
    let alpha = 0.2f64;
    let mut cur = [0.0f64; SIDE * SIDE];
    let mut nxt = [0.0f64; SIDE * SIDE];
    for r in 0..SIDE {
        for c in 0..SIDE {
            if r == 0 {
                cur[r * SIDE + c] = 100.0;
                nxt[r * SIDE + c] = 100.0;
            } else if c == 0 {
                cur[r * SIDE + c] = 50.0;
                nxt[r * SIDE + c] = 50.0;
            }
        }
    }
    for _ in 0..30 {
        for r in 1..(SIDE - 1) {
            for c in 1..(SIDE - 1) {
                let center = cur[r * SIDE + c];
                let lap = cur[(r - 1) * SIDE + c]
                    + cur[(r + 1) * SIDE + c]
                    + cur[r * SIDE + c - 1]
                    + cur[r * SIDE + c + 1]
                    - 4.0 * center;
                nxt[r * SIDE + c] = center + alpha * lap;
            }
        }
        for r in 1..(SIDE - 1) {
            for c in 1..(SIDE - 1) {
                cur[r * SIDE + c] = nxt[r * SIDE + c];
            }
        }
    }
    let mut heat_sum = 0.0f64;
    for r in 1..(SIDE - 1) {
        for c in 1..(SIDE - 1) {
            heat_sum += cur[r * SIDE + c] * (1.0 + 0.05 * r as f64);
        }
    }
    println!("{:.1}", (heat_sum * 100.0).round_ties_even());
}
