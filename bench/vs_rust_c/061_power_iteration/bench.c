#include <math.h>
#include <stdio.h>

int main(void) {
    enum { DIM = 16 };
    double mat[DIM * DIM];
    for (int r = 0; r < DIM; ++r) {
        for (int c = 0; c < DIM; ++c) {
            int diff = (r >= c) ? (r - c) : (c - r);
            double v = 1.0 / (double)(diff + 1);
            mat[r * DIM + c] = (r == c) ? (v + (double)(r % 5 + 2)) : (v * 0.5);
        }
    }
    double eig_vec[DIM];
    double next_vec[DIM];
    for (int r = 0; r < DIM; ++r) eig_vec[r] = 1.0;
    double rayleigh = 0.0;
    for (int iter = 0; iter < 25; ++iter) {
        for (int r = 0; r < DIM; ++r) {
            double s = 0.0;
            for (int c = 0; c < DIM; ++c) {
                s += mat[r * DIM + c] * eig_vec[c];
            }
            next_vec[r] = s;
        }
        double norm_sq = 0.0;
        for (int r = 0; r < DIM; ++r) norm_sq += next_vec[r] * next_vec[r];
        double inv_norm = 1.0 / sqrt(norm_sq);
        double rq = 0.0;
        for (int r = 0; r < DIM; ++r) {
            rq += eig_vec[r] * next_vec[r];
            eig_vec[r] = next_vec[r] * inv_norm;
        }
        rayleigh = rq;
    }
    printf("%.1f\n", rint(rayleigh * 10000.0));
    return 0;
}
