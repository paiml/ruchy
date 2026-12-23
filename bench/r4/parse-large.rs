fn parse(text: &[u8], start: u64) -> u64 {
    let fields = text.split(|&c| c == b',');
    let values = fields.map(|f| f.iter().fold(0u64, |v, &c| v * 10 + (c - b'0') as u64));
    start + values.sum::<u64>()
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
        acc = parse(&text, acc % 1000);
    }
    println!("{acc}");
}
