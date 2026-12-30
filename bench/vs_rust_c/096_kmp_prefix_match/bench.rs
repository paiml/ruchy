fn main() {
    const TEXT_LEN: usize = 512;
    const PAT_LEN: usize = 6;
    let pat = [1u64, 2, 1, 3, 1, 2];
    let mut text = [0u64; TEXT_LEN];
    for i in 0..TEXT_LEN {
        let blk = i % 19;
        if blk < PAT_LEN {
            text[i] = pat[blk];
        } else {
            text[i] = ((i * 5 + 1) % 4) as u64;
        }
    }
    let mut lps = [0usize; PAT_LEN];
    let mut pref = 0usize;
    for i in 1..PAT_LEN {
        while pref > 0 && pat[i] != pat[pref] {
            pref = lps[pref - 1];
        }
        if pat[i] == pat[pref] {
            pref += 1;
        }
        lps[i] = pref;
    }
    let mut matched = 0usize;
    let mut hits = 0u64;
    let mut pos_sum = 0u64;
    for i in 0..TEXT_LEN {
        while matched > 0 && text[i] != pat[matched] {
            matched = lps[matched - 1];
        }
        if text[i] == pat[matched] {
            matched += 1;
        }
        if matched == PAT_LEN {
            hits += 1;
            pos_sum += (i + 1 - PAT_LEN) as u64;
            matched = lps[matched - 1];
        }
    }
    println!("{}", hits * 100000 + pos_sum);
}
