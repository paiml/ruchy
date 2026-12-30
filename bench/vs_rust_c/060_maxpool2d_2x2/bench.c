#include <math.h>
#include <stdio.h>

int main(void) {
    enum { DIM = 24, POOL_DIM = DIM / 2 };
    double fmap[DIM * DIM];
    for (int r = 0; r < DIM; ++r) {
        for (int c = 0; c < DIM; ++c) {
            fmap[r * DIM + c] = (double)((r * 29 + c * 17 + 11) % 53) * 0.125 - 3.0;
        }
    }
    double pooled_sum = 0.0;
    double pooled_peak = -1000.0;
    for (int pr = 0; pr < POOL_DIM; ++pr) {
        for (int pc = 0; pc < POOL_DIM; ++pc) {
            int r0 = pr * 2;
            int c0 = pc * 2;
            double a = fmap[r0 * DIM + c0];
            double b = fmap[r0 * DIM + c0 + 1];
            double d = fmap[(r0 + 1) * DIM + c0];
            double e = fmap[(r0 + 1) * DIM + c0 + 1];
            double m1 = (a > b) ? a : b;
            double m2 = (d > e) ? d : e;
            double m = (m1 > m2) ? m1 : m2;
            pooled_sum += m;
            if (m > pooled_peak) pooled_peak = m;
        }
    }
    printf("%.1f\n", rint((pooled_sum + pooled_peak * 10.0) * 64.0));
    return 0;
}
