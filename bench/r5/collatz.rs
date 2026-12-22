fn steps(mut m: u64) -> u64 {
    let mut k = 0;
    while m > 1 {
        m = if m % 2 == 0 { m / 2 } else { m * 3 + 1 };
        k += 1;
    }
    k
}

fn main() {
    let best = (1..20000).map(steps).max();
    println!("{}", best.unwrap_or(0));
}
