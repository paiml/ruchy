fn parse(text: &[u8], start: u64) -> u64 {
    let digit = |v: u64, &c: &u8| v.wrapping_mul(10).wrapping_add(c as u64 - 48);
    let numbers = text.split(|&c| c < 48).map(|f| f.iter().fold(0, digit));
    numbers.fold(start, u64::wrapping_add)
}

fn main() {
    let mut text = vec![b','; 524288];
    let mut x = 1u64;
    let mut run = 0;
    for c in text.iter_mut() {
        x = (x * 1103515245 + 12345) % 2147483648;
        let r = x / 65536;
        if run < 6 && r % 7 > 0 {
            *c = b'0' + (r % 10) as u8;
            run += 1;
        } else {
            run = 0;
        }
    }
    let mut acc = 0u64;
    for _ in 0..375 {
        acc = parse(&text, acc % 1000);
    }
    println!("{acc}");
}
