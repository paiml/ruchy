fn poly_val(x: f64, bias: f64) -> f64 {
    ((((x * x - 3.0) * x + 0.5) * x + 1.25) * x) - bias
}

fn poly_deriv(x: f64) -> f64 {
    (((5.0 * x * x - 9.0) * x + 1.0) * x) + 1.25
}

fn main() {
    let mut root_sum = 0.0f64;
    for probe in 0..48usize {
        let bias = 1.0 + probe as f64 * 0.15;
        let mut guess = 1.8 + (probe % 7) as f64 * 0.12;
        for _ in 0..18 {
            let fx = poly_val(guess, bias);
            let dfx = poly_deriv(guess);
            if dfx.abs() > 1e-12 {
                guess -= fx / dfx;
            }
        }
        root_sum += guess;
    }
    println!("{:.1}", (root_sum * 10000.0).round_ties_even());
}
