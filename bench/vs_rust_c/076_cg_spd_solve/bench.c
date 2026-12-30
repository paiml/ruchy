#include <math.h>
#include <stdio.h>

enum { DIM = 16 };

static void build_spd_system(double spd[DIM * DIM], double rhs[DIM]) {
    for (int row = 0; row < DIM; ++row) {
        rhs[row] = (double)((row * 5 + 3) % 11 + 1) * 0.25;
        for (int col = 0; col < DIM; ++col) {
            int gap = (row >= col) ? (row - col) : (col - row);
            if (row == col) {
                spd[row * DIM + col] = 6.0 + (double)(row % 4) * 0.5;
            } else if (gap <= 3) {
                spd[row * DIM + col] = 0.35 / (double)gap;
            } else {
                spd[row * DIM + col] = 0.0;
            }
        }
    }
}

static void matvec(const double spd[DIM * DIM], const double dir[DIM], double ap[DIM]) {
    for (int r = 0; r < DIM; ++r) {
        double acc = 0.0;
        for (int c = 0; c < DIM; ++c) {
            acc += spd[r * DIM + c] * dir[c];
        }
        ap[r] = acc;
    }
}

static double cg_step(const double spd[DIM * DIM], double sol[DIM], double res[DIM],
                      double dir[DIM], double ap[DIM], double rr_old) {
    matvec(spd, dir, ap);
    double pap = 0.0;
    for (int i = 0; i < DIM; ++i) pap += dir[i] * ap[i];
    double alpha = (pap > 1e-12) ? (rr_old / pap) : 0.0;
    double rr_new = 0.0;
    for (int i = 0; i < DIM; ++i) {
        sol[i] += alpha * dir[i];
        res[i] -= alpha * ap[i];
        rr_new += res[i] * res[i];
    }
    double beta = (rr_old > 1e-12) ? (rr_new / rr_old) : 0.0;
    for (int i = 0; i < DIM; ++i) dir[i] = res[i] + beta * dir[i];
    return rr_new;
}

int main(void) {
    double spd[DIM * DIM];
    double rhs[DIM];
    build_spd_system(spd, rhs);
    double sol[DIM];
    double res[DIM];
    double dir[DIM];
    double ap[DIM];
    double rr_old = 0.0;
    for (int i = 0; i < DIM; ++i) {
        sol[i] = 0.0;
        res[i] = rhs[i];
        dir[i] = rhs[i];
        rr_old += rhs[i] * rhs[i];
    }
    for (int step = 0; step < 20; ++step) {
        rr_old = cg_step(spd, sol, res, dir, ap, rr_old);
    }
    double x_sum = 0.0;
    for (int i = 0; i < DIM; ++i) x_sum += sol[i] * (double)(i + 1);
    printf("%.1f\n", rint(x_sum * 10000.0));
    return 0;
}
