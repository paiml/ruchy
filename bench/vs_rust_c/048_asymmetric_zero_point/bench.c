#include <math.h>
#include <stdio.h>

static double affine_quant_l1(const double *arr, int len) {
    double lo = arr[0];
    double hi = arr[0];
    for (int i = 1; i < len; ++i) {
        if (arr[i] < lo) lo = arr[i];
        if (arr[i] > hi) hi = arr[i];
    }
    double span = hi - lo;
    double delta = (span > 0.0) ? (span / 255.0) : 1.0;
    double zp = rint((-lo) / delta);
    if (zp < 0.0) zp = 0.0;
    if (zp > 255.0) zp = 255.0;
    double l1 = 0.0;
    for (int i = 0; i < len; ++i) {
        double u8_q = rint(arr[i] / delta + zp);
        if (u8_q < 0.0) u8_q = 0.0;
        if (u8_q > 255.0) u8_q = 255.0;
        double deq = (u8_q - zp) * delta;
        l1 += fabs(arr[i] - deq);
    }
    return l1 + zp * 0.01;
}

int main(void) {
    enum { N = 128 };
    double buf[N];
    double total_l1 = 0.0;
    for (int trial = 0; trial < 12; ++trial) {
        double shift = (double)trial * 0.3125 - 1.17;
        for (int i = 0; i < N; ++i) {
            buf[i] = (double)((trial * 29 + i * 17 + 3) % 101) * 0.0625 + shift + 0.0013;
        }
        total_l1 += affine_quant_l1(buf, N);
    }
    printf("%.1f\n", rint(total_l1 * 1000.0));
    return 0;
}
