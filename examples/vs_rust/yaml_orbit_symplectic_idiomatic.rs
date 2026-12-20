struct Body { r: [f64; 2], v: [f64; 2] }
impl Body {
    fn advance(self, dt: f64) -> f64 {
        let r2 = self.r[0]*self.r[0] + self.r[1]*self.r[1] + 0.01;
        let f = dt / (r2 * r2.sqrt());
        let nx = self.r[0] + (self.v[0] - self.r[0] * f) * dt;
        let ny = self.r[1] + (self.v[1] - self.r[1] * f) * dt;
        nx.hypot(ny)
    }
}
fn main() {
    println!("{:?}", Body { r: [1.0, 0.0], v: [0.0, 1.0] }.advance(0.05) + Body { r: [0.0, 1.5], v: [-0.8, 0.0] }.advance(0.05));
}
