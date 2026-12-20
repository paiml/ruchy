fn main() {
    let xs = [0.25_f64, 0.5, 0.75, 0.125];
    let m = (xs[0] + xs[1] + xs[2] + xs[3]) * 0.25;
    let v = ((xs[0]-m)*(xs[0]-m) + (xs[1]-m)*(xs[1]-m) + (xs[2]-m)*(xs[2]-m) + (xs[3]-m)*(xs[3]-m)) * 0.25;
    println!("{v:?}");
}
