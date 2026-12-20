fn gelu(x: f64) -> f64 {
    0.5 * x * (1.0 + (0.7978845608028654 * (x + 0.044715 * x * x * x)).tanh())
}
fn lora_rank1(x0: f64, x1: f64, a0: f64, a1: f64, b0: f64, scale: f64) -> f64 {
    gelu(x0 + (x0 * a0 + x1 * a1) * b0 * scale)
}
fn main() {
    println!("{:?}", lora_rank1(0.8, -0.4, 0.5, 0.25, 0.75, 0.5) + lora_rank1(0.3, 0.9, 0.2, 0.6, 0.4, 0.25));
}
