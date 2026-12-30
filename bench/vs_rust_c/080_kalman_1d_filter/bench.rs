fn main() {
    let steps = 192usize;
    let proc_q = 0.025f64;
    let meas_r = 0.64f64;
    let drift = 0.08f64;
    let mut est_x = 0.5f64;
    let mut cov_p = 1.5f64;
    let mut trace_acc = 0.0f64;
    for tick in 0..steps {
        let pred_x = est_x * 0.985 + drift;
        let pred_p = cov_p * 0.985 * 0.985 + proc_q;
        let noise = (((tick * 53 + 17) % 41) as f64 - 20.0) * 0.045;
        let obs_z = 4.0 + 0.02 * tick as f64 + noise;
        let innov = obs_z - pred_x;
        let s_var = pred_p + meas_r;
        let gain = if s_var > 1e-12 { pred_p / s_var } else { 0.0 };
        est_x = pred_x + gain * innov;
        cov_p = (1.0 - gain) * pred_p;
        trace_acc += est_x * 0.25 + cov_p * 4.0;
    }
    println!("{:.1}", (trace_acc * 1000.0).round_ties_even());
}
