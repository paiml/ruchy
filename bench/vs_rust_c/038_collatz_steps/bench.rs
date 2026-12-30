fn collatz_len(mut cur: u64) -> u64 {
    let mut steps = 0u64;
    while cur > 1 {
        cur = if cur % 2 == 0 { cur / 2 } else { 3 * cur + 1 };
        steps += 1;
    }
    steps
}

fn main() {
    let total_steps: u64 = (1..400u64).map(collatz_len).sum();
    println!("{total_steps}");
}
