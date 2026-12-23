// Nine pieces of the text at once, which add to two sums. A piece ends where a
// number does. Each piece has variables of its own, for speed.
const PIECES: usize = 9;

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
    let [h0, h1, h2, h3, h4, h5, h6, h7, h8] = pieces.map(|p| &p[..len]);
    let mut s0 = start;
    let mut s1 = 0u64;
    let mut f0 = 0u64;
    let mut f1 = 0u64;
    let mut f2 = 0u64;
    let mut f3 = 0u64;
    let mut f4 = 0u64;
    let mut f5 = 0u64;
    let mut f6 = 0u64;
    let mut f7 = 0u64;
    let mut f8 = 0u64;
    for i in 0..len {
        step(h0[i], &mut s0, &mut f0);
        step(h1[i], &mut s1, &mut f1);
        step(h2[i], &mut s0, &mut f2);
        step(h3[i], &mut s1, &mut f3);
        step(h4[i], &mut s0, &mut f4);
        step(h5[i], &mut s1, &mut f5);
        step(h6[i], &mut s0, &mut f6);
        step(h7[i], &mut s1, &mut f7);
        step(h8[i], &mut s0, &mut f8);
    }
    let mut sum = s0.wrapping_add(s1);
    for (piece, mut field) in pieces.into_iter().zip([f0, f1, f2, f3, f4, f5, f6, f7, f8]) {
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
