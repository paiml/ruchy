let (runs, rest) = xs.as_chunks::<64>();
let mut total = 0usize;
for run in runs {
    let mut n = 0u8;
    for x in run {
        n = n.wrapping_add(u8::from(*x == c));
    }
    total += usize::from(n);
}
let mut n = 0u8;
for x in rest {
    n = n.wrapping_add(u8::from(*x == c));
}
total + usize::from(n)
