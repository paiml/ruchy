fn channel_outlier_clip(buf: &[f64], start: usize, width: usize) -> f64 {
    let mut sum_x = 0.0f64;
    for i in 0..width {
        sum_x += buf[start + i];
    }
    let mu = sum_x / width as f64;
    let mut var_sum = 0.0f64;
    for i in 0..width {
        let d = buf[start + i] - mu;
        var_sum += d * d;
    }
    let sigma = (var_sum / width as f64).sqrt();
    if sigma <= 1.0e-12 {
        return 0.0;
    }
    let lo_cut = mu - 1.75 * sigma;
    let hi_cut = mu + 1.75 * sigma;
    let mut clipped_cnt = 0.0f64;
    let mut clip_penalty = 0.0f64;
    for i in 0..width {
        let x = buf[start + i];
        let clamped = x.clamp(lo_cut, hi_cut);
        let excess = (x - clamped).abs();
        if excess > 0.0 {
            clipped_cnt += 1.0;
            clip_penalty += excess;
        }
    }
    (hi_cut - lo_cut) + clipped_cnt * 0.25 + clip_penalty
}

fn main() {
    const CHANNELS: usize = 16;
    const WIDTH: usize = 64;
    let mut data = [0.0f64; CHANNELS * WIDTH];
    for ch in 0..CHANNELS {
        let scale = (ch % 5 + 1) as f64 * 0.25;
        for i in 0..WIDTH {
            let base = ((ch * 23 + i * 11 + 7) % 83) as f64 - 41.0;
            let spike = if i % 13 == 0 { 3.5 } else { 1.0 };
            data[ch * WIDTH + i] = base * scale * spike * 0.0625;
        }
    }
    let mut metric_sum = 0.0f64;
    for ch in 0..CHANNELS {
        metric_sum += channel_outlier_clip(&data, ch * WIDTH, WIDTH);
    }
    println!("{:.1}", (metric_sum * 1000.0).round_ties_even());
}
