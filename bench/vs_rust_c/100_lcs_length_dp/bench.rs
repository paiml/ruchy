fn main() {
    const LEN_A: usize = 48;
    const LEN_B: usize = 48;
    let mut seq_a = [0u64; LEN_A];
    let mut seq_b = [0u64; LEN_B];
    for i in 0..LEN_A {
        seq_a[i] = ((i * 5 + (i / 3) * 2 + 1) % 6) as u64;
        seq_b[i] = ((i * 7 + (i / 4) * 3 + 2) % 6) as u64;
    }
    let mut prev_row = [0u64; LEN_B + 1];
    let mut curr_row = [0u64; LEN_B + 1];
    for i in 0..LEN_A {
        curr_row[0] = 0;
        for j in 0..LEN_B {
            if seq_a[i] == seq_b[j] {
                curr_row[j + 1] = prev_row[j] + 1;
            } else {
                let up = prev_row[j + 1];
                let left = curr_row[j];
                curr_row[j + 1] = if up >= left { up } else { left };
            }
        }
        prev_row = curr_row;
    }
    let mut row_sum = 0u64;
    for &v in &prev_row {
        row_sum += v;
    }
    println!("{}", prev_row[LEN_B] * 10000 + row_sum);
}
