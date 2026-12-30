#include <math.h>
#include <stdio.h>

int main(void) {
    double sv_acc = 0.0;
    for (int sample = 0; sample < 96; ++sample) {
        double s_f = (double)sample;
        double m00 = 1.5 + 0.17 * (double)((sample * 7 + 2) % 13) - 0.01 * s_f;
        double m01 = -0.8 + 0.19 * (double)((sample * 11 + 5) % 11);
        double m10 = 0.4 + 0.13 * (double)((sample * 13 + 3) % 17);
        double m11 = 1.2 + 0.11 * (double)((sample * 5 + 7) % 19) + 0.008 * s_f;
        double e_val = 0.5 * (m00 + m11);
        double f_val = 0.5 * (m00 - m11);
        double g_val = 0.5 * (m01 + m10);
        double h_val = 0.5 * (m01 - m10);
        double q_mag = sqrt(e_val * e_val + h_val * h_val);
        double r_mag = sqrt(f_val * f_val + g_val * g_val);
        double sigma_hi = q_mag + r_mag;
        double sigma_lo = fabs(q_mag - r_mag);
        double cond = (sigma_lo > 1e-12) ? (sigma_hi / sigma_lo) : sigma_hi;
        sv_acc += sigma_hi * 2.0 + sigma_lo + cond * 0.1;
    }
    printf("%.1f\n", rint(sv_acc * 1000.0));
    return 0;
}
