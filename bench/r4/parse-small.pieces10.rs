// Ten pieces of the text at once, which add to two sums. A piece ends where a
// number does.
const PIECES: usize = 10;

#[inline(always)]
fn step(c: u8, sum: &mut u64, field: &mut u64) {
    let c = c as u64;
    let next = field.wrapping_mul(10).wrapping_add(c.wrapping_sub(48));
    *sum = sum.wrapping_add(if c >= 48 { 0 } else { *field });
    *field = if c >= 48 { next } else { 0 };
}

fn parse(text: &[u8], start: u64) -> u64 {
    let mut pieces = [&text[..0]; PIECES];
    let mut rest = text;
    for (p, piece) in pieces.iter_mut().enumerate() {
        let least = rest.len() / (PIECES - p);
        let end = rest[least..].iter().position(|&c| c < 48);
        let end = end.map_or(rest.len(), |at| least + at + 1);
        let end = if p + 1 == PIECES { rest.len() } else { end };
        (*piece, rest) = rest.split_at(end);
    }
    let len = pieces.iter().map(|p| p.len()).min().unwrap();
    let heads = pieces.map(|p| &p[..len]);
    let mut sums = [0u64; 2];
    let mut fields = [0u64; PIECES];
    for i in 0..len {
        for p in 0..PIECES {
            step(heads[p][i], &mut sums[p % 2], &mut fields[p]);
        }
    }
    let mut sum = sums.iter().fold(start, |a, s| a.wrapping_add(*s));
    for (piece, mut field) in pieces.into_iter().zip(fields) {
        for &c in &piece[len..] {
            step(c, &mut sum, &mut field);
        }
        sum = sum.wrapping_add(field);
    }
    sum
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
