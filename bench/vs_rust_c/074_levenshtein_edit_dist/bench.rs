fn edit_distance(lhs: &[u8], rhs: &[u8]) -> usize {
    let len = lhs.len();
    let stride = len + 1;
    let mut tbl = vec![0usize; stride * stride];
    for i in 0..stride {
        tbl[i * stride] = i;
        tbl[i] = i;
    }
    for i in 1..stride {
        for j in 1..stride {
            let cost = usize::from(lhs[i - 1] != rhs[j - 1]);
            let del_c = tbl[(i - 1) * stride + j] + 1;
            let ins_c = tbl[i * stride + (j - 1)] + 1;
            let sub_c = tbl[(i - 1) * stride + (j - 1)] + cost;
            tbl[i * stride + j] = del_c.min(ins_c).min(sub_c);
        }
    }
    tbl[len * stride + len]
}

fn main() {
    let seq_len = 32usize;
    let mut total_dist = 0usize;
    for pair in 0..16usize {
        let seq_a: Vec<u8> = (0..seq_len)
            .map(|k| ((pair * 11 + k * 7 + 3) % 6) as u8)
            .collect();
        let seq_b: Vec<u8> = (0..seq_len)
            .map(|k| ((pair * 13 + k * 5 + 1) % 6) as u8)
            .collect();
        total_dist += edit_distance(&seq_a, &seq_b);
    }
    println!("{total_dist}");
}
