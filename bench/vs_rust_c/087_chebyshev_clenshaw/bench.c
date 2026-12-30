#include <math.h>
#include <stdio.h>

int main(void) {
    enum { DEG = 16 };
    double coef[DEG];
    for (int k = 0; k < DEG; ++k) {
        double sign = ((k % 2) == 0) ? 1.0 : -1.0;
        double denom = (double)((k + 1) * (k + 2));
        coef[k] = sign * (1.25 / denom);
    }
    double eval_acc = 0.0;
    for (int q = 0; q < 128; ++q) {
        double x = -0.96 + 1.92 * (double)q / 127.0;
        double two_x = 2.0 * x;
        double b1 = 0.0;
        double b2 = 0.0;
        double d1 = 0.0;
        double d2 = 0.0;
        for (int rev = 1; rev < DEG; ++rev) {
            int idx = DEG - rev;
            double b0 = coef[idx] + two_x * b1 - b2;
            double d0 = 2.0 * b1 + two_x * d1 - d2;
            b2 = b1;
            b1 = b0;
            d2 = d1;
            d1 = d0;
        }
        double val = coef[0] + x * b1 - b2;
        double deriv = b1 + x * d1 - d2;
        eval_acc += val * val + 0.1 * fabs(deriv);
    }
    printf("%.1f\n", rint(eval_acc * 10000.0));
    return 0;
}
