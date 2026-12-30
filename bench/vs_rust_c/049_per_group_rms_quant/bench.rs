fn group_rms_quant_fidelity(vec: &[f64], base: usize, gsz: usize) -> f64 {
    let mut ms = 0.0f64;
    for i in 0..gsz {
        let x = vec[base + i];
        ms += x * x;
    }
    let rms = (ms / gsz as f64 + 1.0e-5).sqrt();
    let mut dot_prod = 0.0f64;
    for i in 0..gsz {
        let norm_x = vec[base + i] / rms;
        let q4 = (norm_x * 3.5).round_ties_even().clamp(-7.0, 7.0);
        let recon = (q4 / 3.5) * rms;
        dot_prod += vec[base + i] * recon;
    }
    dot_prod
}

fn main() {
    let groups = 64usize;
    let gsz = 16usize;
    let mut acts = vec![0.0f64; groups * gsz];
    for g in 0..groups {
        for i in 0..gsz {
            acts[g * gsz + i] = ((g * 37 + i * 13 + 5) % 61) as f64 * 0.0625 - 1.875;
        }
    }
    let mut fidelity = 0.0f64;
    for g in 0..groups {
        fidelity += group_rms_quant_fidelity(&acts, g * gsz, gsz);
    }
    println!("{:.1}", (fidelity * 100.0).round_ties_even());
}
