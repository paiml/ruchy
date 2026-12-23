// Sixteen pieces of the text at once, in the lanes of 32-bit vectors. Ruchy has
// no 32-bit integers, so this is not a reference of R4: see the README.

/// The first halves of two rows in turn, and the second halves.
fn zip(a: &[u8; 16], b: &[u8; 16]) -> [[u8; 16]; 2] {
    [0, 8].map(|from| {
        std::array::from_fn(|i| {
            let row = if i % 2 == 0 { a } else { b };
            row[from + i / 2]
        })
    })
}

/// Character `k` of row `p` becomes character `p` of row `k`.
#[inline(always)]
fn turned(mut rows: [[u8; 16]; 16]) -> [[u8; 16]; 16] {
    for _ in 0..4 {
        let old = rows;
        for i in 0..8 {
            [rows[2 * i], rows[2 * i + 1]] = zip(&old[i], &old[i + 8]);
        }
    }
    rows
}

/// One character of each piece. `most` keeps the bits of all fields.
#[inline(always)]
fn step(of: &[u8; 16], sums: &mut [u32; 16], fields: &mut [u32; 16], most: &mut [u32; 16]) {
    for p in 0..16 {
        let digit = of[p] >= 48;
        let next = fields[p]
            .wrapping_mul(10)
            .wrapping_add(of[p].wrapping_sub(48) as u32);
        sums[p] = sums[p].wrapping_add(if digit { 0 } else { fields[p] });
        fields[p] = if digit { next } else { 0 };
        most[p] |= fields[p];
    }
}

fn parse(text: &[u8], start: u64) -> u64 {
    let mut pieces = [&text[..0]; 16];
    let mut rest = text;
    for (p, piece) in pieces.iter_mut().enumerate() {
        let least = rest.len() / (16 - p);
        let end = rest[least..].iter().position(|&c| c < 48);
        let end = end.map_or(rest.len(), |at| least + at + 1);
        let end = if p == 15 { rest.len() } else { end };
        (*piece, rest) = rest.split_at(end);
    }
    let blocks = pieces.iter().map(|p| p.len() / 16).min().unwrap();
    let heads = pieces.map(|p| &p.as_chunks::<16>().0[..blocks]);
    let mut sum = start;
    let mut fields = [0u32; 16];
    let mut done = 0;
    while done < blocks {
        let rows = turned(std::array::from_fn(|p| heads[p][done]));
        let (mut sums, mut now, mut most) = ([0; 16], fields, [0; 16]);
        for row in &rows {
            step(row, &mut sums, &mut now, &mut most);
        }
        // A field of 2^24 or more is left to 64 bits, below.
        if most.iter().fold(0, |a, b| a | b) >= 1 << 24 {
            break;
        }
        fields = now;
        sum = sum.wrapping_add(sums.iter().map(|&s| s as u64).sum::<u64>());
        done += 1;
    }
    for p in 0..16 {
        let mut field = fields[p] as u64;
        for &c in &pieces[p][done * 16..] {
            if c >= 48 {
                field = field.wrapping_mul(10).wrapping_add((c - 48) as u64);
            } else {
                sum = sum.wrapping_add(field);
                field = 0;
            }
        }
        sum = sum.wrapping_add(field);
    }
    sum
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
