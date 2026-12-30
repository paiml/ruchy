#include <math.h>
#include <stdio.h>

int main(void) {
    enum { N = 4 };
    const double a[16] = {
        16.0, 4.0, 4.0, -4.0,
        4.0, 10.0, 4.0, 2.0,
        4.0, 4.0, 6.0, -2.0,
        -4.0, 2.0, -2.0, 4.0
    };
    double l[16] = {0};
    for (int i = 0; i < N; ++i) {
        for (int j = 0; j <= i; ++j) {
            double s = a[i * N + j];
            for (int k = 0; k < j; ++k) {
                s -= l[i * N + k] * l[j * N + k];
            }
            l[i * N + j] = (i == j) ? sqrt(s) : s / l[j * N + j];
        }
    }
    double total = 0.0;
    for (int i = 0; i < 16; ++i) {
        total += l[i];
    }
    printf("%.1f\n", round(total * 1000.0));
    return 0;
}
