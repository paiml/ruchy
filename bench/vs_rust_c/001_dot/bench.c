#include <math.h>
#include <stdio.h>

static double dot_kernel(const double *lhs, const double *rhs, int len) {
    double total = 0.0;
    for (int i = 0; i < len; ++i) {
        total += lhs[i] * rhs[i];
    }
    return total;
}

int main(void) {
    enum { COUNT = 2048 };
    double lhs[COUNT];
    double rhs[COUNT];
    for (int i = 0; i < COUNT; ++i) {
        lhs[i] = (double)((i * 3 + 1) % 11) * 0.5;
        rhs[i] = (double)((i * 5 + 2) % 13) * 0.25;
    }
    double res = round(dot_kernel(lhs, rhs, COUNT) * 16.0);
    printf("%.1f\n", res);
    return 0;
}
