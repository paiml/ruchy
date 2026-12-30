fn q8_block_err(signal: &[f64], offset: usize, blk_sz: usize) -> f64 {
    let mut peak_abs = 0.0f64;
    for lane in 0..blk_sz {
        let mag = signal[offset + lane].abs();
        peak_abs = peak_abs.max(mag);
    }
    let inv_scale = if peak_abs > 0.0 { 127.0 / peak_abs } else { 0.0 };
    let fwd_scale = peak_abs / 127.0;
    let mut sq_err = 0.0f64;
    for lane in 0..blk_sz {
        let orig = signal[offset + lane];
        let quant = (orig * inv_scale).round_ties_even().clamp(-127.0, 127.0);
        let recon = quant * fwd_scale;
        let diff = orig - recon;
        sq_err += diff * diff;
    }
    sq_err
}

fn main() {
    let blocks = 32usize;
    let blk_sz = 32usize;
    let total_elems = blocks * blk_sz;
    let weights: Vec<f64> = (0..total_elems)
        .map(|pos| (((pos * 19 + 7) % 97) as f64 - 48.13) * 0.03125)
        .collect();
    let mut err_accum = 0.0f64;
    for blk in 0..blocks {
        err_accum += q8_block_err(&weights, blk * blk_sz, blk_sz);
    }
    println!("{:.1}", (err_accum * 100000.0).round_ties_even());
}
