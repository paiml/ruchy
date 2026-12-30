#include <math.h>
#include <stdio.h>

int main(void) {
    enum { N = 3 };
    const double a[9] = {9.0, 3.0, 0.0, 3.0, 5.0, 2.0, 0.0, 2.0, 5.0};
    const double b[3] = {15.0, 19.0, 19.0};
    double l[9] = {0}, y[3] = {0}, x[3] = {0};
    for (int i = 0; i < N; ++i) {
        for (int j = 0; j <= i; ++j) {
            double s = a[i * N + j];
            for (int k = 0; k < j; ++k) {
                s -= l[i * N + k] * l[j * N + k];
            }
            l[i * N + j] = (i == j) ? sqrt(s) : s / l[j * N + j];
        }
    }
    for (int i = 0; i < N; ++i) {
        double s = b[i];
        for (int k = 0; k < i; ++k) {
            s -= l[i * N + k] * y[k];
        }
        y[i] = s / l[i * N + i];
    }
    for (int i = N - 1; i >= 0; --i) {
        double s = y[i];
        for (int k = i + 1; k < N; ++k) {
            s -= l[k * N + i] * x[k];
        }
        x[i] = s / l[i * N + i];
    }
    printf("%.1f\n", round((x[0] + x[1] + x[2]) * 1000.0));
    return 0;
}
