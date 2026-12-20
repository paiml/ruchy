struct Spring { pos: f64, vel: f64, k: f64, d: f64 }
impl Spring {
    fn tick(self, dt: f64) -> f64 {
        let nv = self.vel + (-self.k * self.pos - self.d * self.vel) * dt;
        (self.pos + nv * dt).clamp(-5.0, 5.0) + nv * 0.1
    }
}
fn main() {
    println!("{:?}", Spring { pos: 1.2, vel: -0.4, k: 12.0, d: 1.5 }.tick(0.016) + Spring { pos: -0.8, vel: 0.6, k: 10.0, d: 1.2 }.tick(0.016));
}
