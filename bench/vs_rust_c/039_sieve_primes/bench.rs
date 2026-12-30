fn main() {
    let limit = 1000usize;
    let mut is_prime = vec![true; limit];
    is_prime[0] = false;
    is_prime[1] = false;
    let mut p = 2usize;
    while p * p < limit {
        if is_prime[p] {
            let mut m = p * p;
            while m < limit {
                is_prime[m] = false;
                m += p;
            }
        }
        p += 1;
    }
    let prime_sum: usize = is_prime
        .iter()
        .enumerate()
        .filter_map(|(k, &ok)| ok.then_some(k))
        .sum();
    println!("{prime_sum}");
}
