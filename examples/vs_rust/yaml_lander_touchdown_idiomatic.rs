struct Lander { alt: f64, vel: f64, fuel: f64 }
impl Lander {
    fn step(self, thr: f64) -> f64 {
        let burn = if self.fuel > 0.0 { self.fuel.min(thr.clamp(0.0, 1.0)) } else { 0.0 };
        let nv = self.vel + (burn * 3.2 - 1.62) * 0.1;
        (self.alt + nv * 0.1).max(0.0) + nv.abs()
    }
}
fn main() {
    let a = Lander { alt: 40.0, vel: -1.5, fuel: 12.0 }.step(0.75);
    let b = Lander { alt: 0.02, vel: -0.5, fuel: 5.0 }.step(1.0);
    println!("{:?}", a + b);
}
