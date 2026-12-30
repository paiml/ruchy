fn main() {
    let n_items = 48usize;
    let cap = 200usize;
    let mut dp = vec![0u64; cap + 1];
    for item in 0..n_items {
        let wt = ((item * 13 + 5) % 23) + 3;
        let val = (((item * 29 + 11) % 47) + 10) as u64;
        for c in (wt..=cap).rev() {
            let take = dp[c - wt] + val;
            if take > dp[c] {
                dp[c] = take;
            }
        }
    }
    println!("{}", dp[cap]);
}
