fn main() {
    let sig_len = 512usize;
    let signal: Vec<f64> = (0..sig_len).map(|t| ((t * 7 + 3) % 29) as f64 * 0.25).collect();
    let taps = [0.1f64, 0.2, 0.4, 0.2, 0.1];
    let mut energy = 0.0f64;
    for center in 2..(sig_len - 2) {
        let val = signal[center - 2] * taps[0]
            + signal[center - 1] * taps[1]
            + signal[center] * taps[2]
            + signal[center + 1] * taps[3]
            + signal[center + 2] * taps[4];
        energy += val;
    }
    println!("{:.1}", (energy * 100.0).round());
}
