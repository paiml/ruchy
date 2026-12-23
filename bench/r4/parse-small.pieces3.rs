// Three pieces of the text at once, 8 characters of each per block, which add to
// one sum. A piece ends where a number does.
const PIECES: usize = 3;
const BLOCK: usize = 8;

/// What is added and the next field are both worked out, then chosen.
#[inline(always)]
fn step(c: u8, sum: &mut u64, field: &mut u64) {
    let c = c as u64;
    let next = field.wrapping_mul(10).wrapping_add(c.wrapping_sub(48));
    *sum = sum.wrapping_add(std::hint::select_unpredictable(c >= 48, 0, *field));
    *field = std::hint::select_unpredictable(c >= 48, next, 0);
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
    let blocks = pieces.iter().map(|p| p.len() / BLOCK).min().unwrap();
    let heads = pieces.map(|p| &p.as_chunks::<BLOCK>().0[..blocks]);
    let mut sum = start;
    let mut fields = [0u64; PIECES];
    for b in 0..blocks {
        for k in 0..BLOCK {
            for p in 0..PIECES {
                step(heads[p][b][k], &mut sum, &mut fields[p]);
            }
        }
    }
    for p in 0..PIECES {
        for &c in &pieces[p][blocks * BLOCK..] {
            step(c, &mut sum, &mut fields[p]);
        }
        sum = sum.wrapping_add(fields[p]);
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
