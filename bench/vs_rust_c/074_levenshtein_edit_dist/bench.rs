const SEQ_LEN: usize = 32;
const STRIDE: usize = SEQ_LEN + 1;

fn edit_distance(lhs: &[u8; SEQ_LEN], rhs: &[u8; SEQ_LEN], tbl: &mut [usize; STRIDE * STRIDE]) -> usize {
    for i in 0..STRIDE {
        tbl[i * STRIDE] = i;
        tbl[i] = i;
    }
    for i in 1..STRIDE {
        for j in 1..STRIDE {
            let cost = usize::from(lhs[i - 1] != rhs[j - 1]);
            let del_c = tbl[(i - 1) * STRIDE + j] + 1;
            let ins_c = tbl[i * STRIDE + (j - 1)] + 1;
            let sub_c = tbl[(i - 1) * STRIDE + (j - 1)] + cost;
            tbl[i * STRIDE + j] = del_c.min(ins_c).min(sub_c);
        }
    }
    tbl[SEQ_LEN * STRIDE + SEQ_LEN]
}

fn main() {
    let mut total_dist = 0usize;
    let mut seq_a = [0u8; SEQ_LEN];
    let mut seq_b = [0u8; SEQ_LEN];
    let mut tbl = [0usize; STRIDE * STRIDE];
    for pair in 0..16usize {
        for k in 0..SEQ_LEN {
            seq_a[k] = ((pair * 11 + k * 7 + 3) % 6) as u8;
            seq_b[k] = ((pair * 13 + k * 5 + 1) % 6) as u8;
        }
        total_dist += edit_distance(&seq_a, &seq_b, &mut tbl);
    }
    println!("{total_dist}");
}
