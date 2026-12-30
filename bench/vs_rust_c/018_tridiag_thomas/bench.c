#include <math.h>
#include <stdio.h>

int main(void) {
    enum { N = 64 };
    double sub[N], diag[N], sup[N], rhs[N], sol[N];
    for (int i = 0; i < N; ++i) {
        sub[i] = -1.0;
        diag[i] = 4.0;
        sup[i] = -1.0;
        rhs[i] = (double)((i % 7) + 1);
    }
    for (int i = 1; i < N; ++i) {
        double factor = sub[i] / diag[i - 1];
        diag[i] -= factor * sup[i - 1];
        rhs[i] -= factor * rhs[i - 1];
    }
    sol[N - 1] = rhs[N - 1] / diag[N - 1];
    for (int idx = N - 2; idx >= 0; --idx) {
        sol[idx] = (rhs[idx] - sup[idx] * sol[idx + 1]) / diag[idx];
    }
    double total = 0.0;
    for (int i = 0; i < N; ++i) {
        total += sol[i];
    }
    printf("%.1f\n", round(total * 1000.0));
    return 0;
}
