#include <math.h>
#include <stdio.h>

int main(void) {
    int steps = 192;
    double proc_q = 0.025;
    double meas_r = 0.64;
    double drift = 0.08;
    double est_x = 0.5;
    double cov_p = 1.5;
    double trace_acc = 0.0;
    for (int tick = 0; tick < steps; ++tick) {
        double pred_x = est_x * 0.985 + drift;
        double pred_p = cov_p * 0.985 * 0.985 + proc_q;
        double noise = ((double)((tick * 53 + 17) % 41) - 20.0) * 0.045;
        double obs_z = 4.0 + 0.02 * (double)tick + noise;
        double innov = obs_z - pred_x;
        double s_var = pred_p + meas_r;
        double gain = (s_var > 1e-12) ? (pred_p / s_var) : 0.0;
        est_x = pred_x + gain * innov;
        cov_p = (1.0 - gain) * pred_p;
        trace_acc += est_x * 0.25 + cov_p * 4.0;
    }
    printf("%.1f\n", rint(trace_acc * 1000.0));
    return 0;
}
