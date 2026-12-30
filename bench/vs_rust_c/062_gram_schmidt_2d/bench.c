#include <math.h>
#include <stdio.h>

int main(void) {
    enum { N_VECS = 8, VEC_LEN = 16 };
    double basis[N_VECS * VEC_LEN];
    for (int v = 0; v < N_VECS; ++v) {
        for (int i = 0; i < VEC_LEN; ++i) {
            double diag = (v == i) ? 2.5 : 0.0;
            basis[v * VEC_LEN + i] = (double)((v * 13 + i * 7 + 3) % 19) * 0.1 + diag;
        }
    }
    double diag_r_sum = 0.0;
    for (int k = 0; k < N_VECS; ++k) {
        for (int prev = 0; prev < k; ++prev) {
            double proj = 0.0;
            for (int i = 0; i < VEC_LEN; ++i) {
                proj += basis[prev * VEC_LEN + i] * basis[k * VEC_LEN + i];
            }
            for (int i = 0; i < VEC_LEN; ++i) {
                basis[k * VEC_LEN + i] -= proj * basis[prev * VEC_LEN + i];
            }
        }
        double n2 = 0.0;
        for (int i = 0; i < VEC_LEN; ++i) {
            double x = basis[k * VEC_LEN + i];
            n2 += x * x;
        }
        double r_kk = sqrt(n2);
        diag_r_sum += r_kk;
        if (r_kk > 1.0e-12) {
            for (int i = 0; i < VEC_LEN; ++i) {
                basis[k * VEC_LEN + i] /= r_kk;
            }
        }
    }
    printf("%.1f\n", rint(diag_r_sum * 10000.0));
    return 0;
}
