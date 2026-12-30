#include <math.h>
#include <stdio.h>

static double axpy_update(double alpha, const double *src, double *dst, int n) {
    double acc = 0.0;
    for (int k = 0; k < n; ++k) {
        dst[k] = alpha * src[k] + dst[k];
        acc += dst[k];
    }
    return acc;
}

int main(void) {
    enum { N = 1536 };
    double xvec[N];
    double yvec[N];
    for (int k = 0; k < N; ++k) {
        xvec[k] = (double)((k % 9) + 1) * 0.25;
        yvec[k] = (double)((k * 7) % 15) * 0.125;
    }
    double res = round(axpy_update(2.5, xvec, yvec, N) * 16.0);
    printf("%.1f\n", res);
    return 0;
}
