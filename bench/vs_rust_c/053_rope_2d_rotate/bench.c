#include <math.h>
#include <stdio.h>

int main(void) {
    enum { POSITIONS = 16, HALF_DIM = 32 };
    double inv_freq[HALF_DIM];
    for (int p = 0; p < HALF_DIM; ++p) {
        double exponent = (-2.0 * (double)p) / (double)(HALF_DIM * 2);
        inv_freq[p] = pow(10000.0, exponent);
    }
    double rotated_sum = 0.0;
    for (int pos = 0; pos < POSITIONS; ++pos) {
        double pos_f = (double)pos;
        for (int p = 0; p < HALF_DIM; ++p) {
            double angle = pos_f * inv_freq[p];
            double cs = cos(angle);
            double sn = sin(angle);
            double q_even = (double)((pos * 17 + p * 7 + 1) % 31) * 0.1 - 1.5;
            double q_odd = (double)((pos * 13 + p * 11 + 5) % 29) * 0.1 - 1.4;
            double r_even = q_even * cs - q_odd * sn;
            double r_odd = q_even * sn + q_odd * cs;
            rotated_sum += r_even * 0.75 + r_odd * 1.25;
        }
    }
    printf("%.1f\n", rint(rotated_sum * 1000.0));
    return 0;
}
