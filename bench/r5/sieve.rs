fn main() {
    let n = 200_000;
    let mut prime = vec![true; n];
    let mut count = 0u64;
    for i in 2..n {
        if prime[i] {
            count += 1;
            for k in (i * i..n).step_by(i) {
                prime[k] = false;
            }
        }
    }
    println!("{count}");
}
