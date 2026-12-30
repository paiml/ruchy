#include <math.h>
#include <stdio.h>

int main(void) {
    enum { COUNT = 256 };
    double mean = 0.0;
    double m2 = 0.0;
    double m3 = 0.0;
    for (int idx = 0; idx < COUNT; ++idx) {
        double n1 = (double)(idx + 1);
        double raw = (double)((idx * 37 + 13) % 97) * 0.125;
        double sample = raw + (raw * raw) * 0.04 - 2.2;
        double delta = sample - mean;
        double delta_n = delta / n1;
        double term1 = delta * delta_n * (double)idx;
        mean += delta_n;
        m3 += term1 * delta_n * (n1 - 2.0) - 3.0 * delta_n * m2;
        m2 += term1;
    }
    double n_f = (double)COUNT;
    double variance = m2 / n_f;
    double std_dev = sqrt(variance);
    double denom = variance * std_dev;
    double skewness = (denom > 1e-12) ? ((m3 / n_f) / denom) : 0.0;
    printf("%.1f\n", rint((mean + variance + skewness) * 10000.0));
    return 0;
}
