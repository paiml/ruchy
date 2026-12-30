#include <math.h>
#include <stdio.h>

int main(void) {
    enum { NODES = 10 };
    double xs[NODES];
    double ys[NODES];
    for (int i = 0; i < NODES; ++i) {
        double t = (double)i / (double)(NODES - 1);
        double x = -1.0 + 2.0 * t;
        xs[i] = x;
        ys[i] = 1.0 / (1.0 + 4.0 * x * x) + 0.2 * x;
    }
    double eval_total = 0.0;
    for (int q = 0; q < 64; ++q) {
        double xq = -0.95 + 1.9 * (double)q / 63.0;
        double interp = 0.0;
        for (int i = 0; i < NODES; ++i) {
            double basis = 1.0;
            for (int j = 0; j < NODES; ++j) {
                if (i != j) {
                    double denom = xs[i] - xs[j];
                    if (fabs(denom) > 1e-12) {
                        basis *= (xq - xs[j]) / denom;
                    }
                }
            }
            interp += ys[i] * basis;
        }
        eval_total += interp;
    }
    printf("%.1f\n", rint(eval_total * 10000.0));
    return 0;
}
