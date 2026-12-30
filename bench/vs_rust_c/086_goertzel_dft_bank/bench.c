#include <math.h>
#include <stdio.h>

int main(void) {
    enum { N_SAMPLES = 256, N_BINS = 12 };
    double sig[N_SAMPLES];
    for (int t = 0; t < N_SAMPLES; ++t) {
        double u = (double)((t * 17 + 5) % 31) * 0.08 - 1.2;
        double v = (double)((t * 29 + 11) % 23) * 0.05 - 0.55;
        sig[t] = u + v * u * 0.25;
    }
    double power_sum = 0.0;
    for (int bin = 0; bin < N_BINS; ++bin) {
        double coeff = 1.92 - (double)bin * 0.145;
        double s1 = 0.0;
        double s2 = 0.0;
        for (int t = 0; t < N_SAMPLES; ++t) {
            double s0 = sig[t] + coeff * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        double bin_power = s1 * s1 + s2 * s2 - coeff * s1 * s2;
        power_sum += bin_power / (double)N_SAMPLES;
    }
    printf("%.1f\n", rint(power_sum * 100.0));
    return 0;
}
