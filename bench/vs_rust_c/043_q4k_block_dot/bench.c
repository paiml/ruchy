#include <math.h>
#include <stdint.h>
#include <stdio.h>

static double superblock_q4k_dot(const uint8_t *qs, const uint8_t *scales,
                                 const uint8_t *mins, const double *xs,
                                 double d, double dmin) {
    double super_acc = 0.0;
    for (int sub = 0; sub < 8; ++sub) {
        double sc = d * (double)scales[sub];
        double mn = dmin * (double)mins[sub];
        int base = sub * 32;
        double sub_sum = 0.0;
        for (int elem = 0; elem < 32; ++elem) {
            double deq = sc * (double)qs[base + elem] - mn;
            sub_sum += deq * xs[base + elem];
        }
        super_acc += sub_sum;
    }
    return super_acc;
}

int main(void) {
    double grand = 0.0;
    for (int sb = 0; sb < 4; ++sb) {
        uint8_t qs[256];
        uint8_t scales[8];
        uint8_t mins[8];
        double xs[256];
        for (int sub = 0; sub < 8; ++sub) {
            scales[sub] = (uint8_t)((sb * 13 + sub * 5 + 3) % 64);
            mins[sub] = (uint8_t)((sb * 7 + sub * 3 + 1) % 32);
        }
        for (int idx = 0; idx < 256; ++idx) {
            qs[idx] = (uint8_t)((sb * 31 + idx * 11 + 5) % 16);
            xs[idx] = (double)((sb * 17 + idx * 7 + 2) % 41) * 0.0625 - 1.25;
        }
        double d = 0.015625 * (double)(sb + 2);
        double dmin = 0.0078125 * (double)(sb + 1);
        grand += superblock_q4k_dot(qs, scales, mins, xs, d, dmin);
    }
    printf("%.1f\n", rint(grand * 256.0));
    return 0;
}
