fn parse(text: &[u8]) -> u64 {
    let mut total = 0u64;
    let mut field = 0u64;
    for &c in text {
        if c >= b'0' {
            field = field * 10 + (c - b'0') as u64;
        } else {
            total += field;
            field = 0;
        }
    }
    total + field
}

fn main() {
    let mut text = vec![b','; 4194304];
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
    for _ in 0..50 {
        acc += parse(&text);
    }
    println!("{acc}");
}
