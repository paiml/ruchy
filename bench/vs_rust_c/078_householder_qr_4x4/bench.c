#include <math.h>
#include <stdio.h>

enum { N = 4 };

static void apply_reflector(double rmat[16], const double vvec[N], int col, double scale) {
    for (int j = col; j < N; ++j) {
        double dot_vj = 0.0;
        for (int r = col; r < N; ++r) {
            dot_vj += vvec[r] * rmat[r * N + j];
        }
        double coeff = scale * dot_vj;
        for (int r = col; r < N; ++r) {
            rmat[r * N + j] -= coeff * vvec[r];
        }
    }
}

static void householder_col(double rmat[16], double vvec[N], int col) {
    double norm_sq = 0.0;
    for (int r = col; r < N; ++r) {
        double val = rmat[r * N + col];
        norm_sq += val * val;
    }
    double col_norm = sqrt(norm_sq);
    if (col_norm <= 1e-12) return;
    double lead = rmat[col * N + col];
    double signed_norm = (lead >= 0.0) ? (-col_norm) : col_norm;
    double v_sq = 0.0;
    for (int r = 0; r < N; ++r) {
        vvec[r] = (r < col) ? 0.0 : ((r == col) ? (lead - signed_norm) : rmat[r * N + col]);
        v_sq += vvec[r] * vvec[r];
    }
    if (v_sq > 1e-12) {
        apply_reflector(rmat, vvec, col, 2.0 / v_sq);
    }
}

int main(void) {
    double qr_checksum = 0.0;
    double rmat[16];
    double vvec[N];
    for (int case_id = 0; case_id < 32; ++case_id) {
        double offset = (double)case_id * 0.07;
        for (int r = 0; r < N; ++r) {
            for (int c = 0; c < N; ++c) {
                double base = (double)((r * 3 + c * 5 + case_id) % 7 + 1) * 0.4;
                rmat[r * N + c] = (r == c) ? (base + 2.5 + offset) : (base - 0.8);
            }
        }
        for (int col = 0; col < 3; ++col) {
            householder_col(rmat, vvec, col);
        }
        for (int d = 0; d < N; ++d) {
            qr_checksum += fabs(rmat[d * N + d]);
        }
    }
    printf("%.1f\n", rint(qr_checksum * 1000.0));
    return 0;
}
