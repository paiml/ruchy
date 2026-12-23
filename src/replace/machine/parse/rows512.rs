/// The numbers of `text` one by one, to the first that ends at or behind
/// `least`: their sum, and where the next one starts.
fn plain(text: &[u8], least: usize) -> (u64, usize) {
    let (mut sum, mut field) = (0u64, 0u64);
    for (i, c) in text.iter().enumerate() {
        if *c >= 48 {
            field = field.wrapping_mul(10).wrapping_add(u64::from(*c - 48));
        } else {
            sum = sum.wrapping_add(field);
            field = 0;
            if i + 1 >= least {
                return (sum, i + 1);
            }
        }
    }
    (sum.wrapping_add(field), text.len())
}
/// 255 for a digit, else 0.
#[inline(always)]
fn digit(c: u8) -> u8 {
    u8::from(c.cast_signed() > 47).wrapping_neg()
}
/// What the digits before the last 6 bytes add to the sum: each counts for
/// itself, times 1 + 9 + 90 + ..., one more term for each digit behind it.
/// None if more than 5 are behind one that is not 0, or for a byte above 63, of
/// the last 6 only above 127.
#[inline(never)]
fn block(text: &[u8]) -> Option<u64> {
    let mut lanes = [[0u8; 32]; 6];
    let (mut all, mut long) = ([0u8; 32], [0u8; 32]);
    for at in (0..text.len() - 6).step_by(32) {
        let turn = &text[at..at + 38];
        let mut w: [u8; 32] = *turn.first_chunk()?;
        for i in 0..32 {
            w[i] = w[i].saturating_sub(48);
            all[i] |= w[i];
            lanes[0][i] = lanes[0][i].wrapping_add(w[i]);
        }
        for k in 1..6 {
            let next: &[u8; 32] = turn[k..].first_chunk()?;
            for i in 0..32 {
                w[i] &= digit(next[i]);
                lanes[k][i] = lanes[k][i].wrapping_add(w[i]);
            }
        }
        let next: &[u8; 32] = turn[6..].first_chunk()?;
        for i in 0..32 {
            long[i] |= w[i] & digit(next[i]);
        }
    }
    let or = |of: &[u8]| of.iter().fold(0, |a, b| a | b);
    // 17 turns of at most 15 fit a byte
    if or(&all) > 15 || or(&long) > 0 || or(&text[text.len() - 6..]) > 127 {
        return None;
    }
    // Not `lanes.map`: in some programs that is a call, which costs as much as
    // the rest for a short text. 255 times 32 fits 16 bits.
    let mut sums = [0u16; 6];
    for (sum, lane) in sums.iter_mut().zip(&lanes) {
        *sum = lane.iter().map(|x| u16::from(*x)).sum();
    }
    let behind = sums[1..].iter().rev().fold(0, |b, s| 10 * b + u64::from(*s));
    Some(u64::from(sums[0]) + 9 * behind)
}
const N: usize = 512;
let (mut sum, mut rest) = (0u64, xs);
while rest.len() >= N + 6 {
    let (s, n) = block(&rest[..N + 6]).map_or_else(|| plain(rest, N), |s| (s, N));
    sum = sum.wrapping_add(s);
    rest = &rest[n..];
}
let tail = match rest.len() > 24 {
    true => {
        let mut last = [0u8; N + 38];
        last[..rest.len()].copy_from_slice(rest);
        block(&last[..rest.len().next_multiple_of(32) + 6])
    }
    false => None,
};
sum.wrapping_add(tail.unwrap_or_else(|| plain(rest, rest.len()).0))
