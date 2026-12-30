fn main() {
    let raw_len = 256usize;
    let src: Vec<usize> = (0..raw_len).map(|i| ((i / 5) * 3 + (i / 17)) % 7).collect();
    let mut rle_vals = Vec::new();
    let mut rle_runs = Vec::new();
    let mut cur_val = src[0];
    let mut cur_cnt = 1usize;
    for &s in &src[1..] {
        if s == cur_val {
            cur_cnt += 1;
        } else {
            rle_vals.push(cur_val);
            rle_runs.push(cur_cnt);
            cur_val = s;
            cur_cnt = 1;
        }
    }
    rle_vals.push(cur_val);
    rle_runs.push(cur_cnt);
    let mut decoded = Vec::with_capacity(raw_len);
    for (&sym, &rep) in rle_vals.iter().zip(rle_runs.iter()) {
        for _ in 0..rep {
            decoded.push(sym);
        }
    }
    let matches = src.iter().zip(decoded.iter()).filter(|(a, b)| a == b).count();
    println!("{}", matches * 1000 + rle_vals.len());
}
