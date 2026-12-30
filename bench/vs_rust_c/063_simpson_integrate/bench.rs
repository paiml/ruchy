fn integrand_fn(x: f64) -> f64 {
    (-0.25 * x).exp() * (2.0 * x).cos() + 1.0 / (1.0 + x * x)
}

fn main() {
    let panels = 512usize;
    let a = 0.0f64;
    let b = 6.0f64;
    let h = (b - a) / panels as f64;
    let mut acc = integrand_fn(a) + integrand_fn(b);
    for k in 1..panels {
        let x = a + k as f64 * h;
        let wt = if k % 2 == 1 { 4.0 } else { 2.0 };
        acc += wt * integrand_fn(x);
    }
    let integral = acc * h / 3.0;
    println!("{:.1}", (integral * 100000.0).round_ties_even());
}
