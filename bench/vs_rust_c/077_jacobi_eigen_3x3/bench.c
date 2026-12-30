#include <math.h>
#include <stdio.h>

static void jacobi_rotate(double a[9], int p, int q) {
    double apq = a[p * 3 + q];
    if (fabs(apq) > 1e-12) {
        double app = a[p * 3 + p];
        double aqq = a[q * 3 + q];
        double tau = (aqq - app) / (2.0 * apq);
        double root = sqrt(1.0 + tau * tau);
        double t_rot = (tau >= 0.0) ? (1.0 / (tau + root)) : (-1.0 / (root - tau));
        double cos_t = 1.0 / sqrt(1.0 + t_rot * t_rot);
        double sin_t = t_rot * cos_t;
        int r_idx = 3 - p - q;
        double arp = a[r_idx * 3 + p];
        double arq = a[r_idx * 3 + q];
        a[p * 3 + p] = app - t_rot * apq;
        a[q * 3 + q] = aqq + t_rot * apq;
        a[p * 3 + q] = 0.0;
        a[q * 3 + p] = 0.0;
        double new_rp = cos_t * arp - sin_t * arq;
        double new_rq = sin_t * arp + cos_t * arq;
        a[r_idx * 3 + p] = new_rp;
        a[p * 3 + r_idx] = new_rp;
        a[r_idx * 3 + q] = new_rq;
        a[q * 3 + r_idx] = new_rq;
    }
}

int main(void) {
    double eig_total = 0.0;
    for (int trial = 0; trial < 40; ++trial) {
        double shift = (double)trial * 0.13;
        double sym[9];
        sym[0] = 4.5 + shift;
        sym[1] = 1.25 - shift * 0.02;
        sym[2] = 0.75 + shift * 0.01;
        sym[3] = sym[1];
        sym[4] = 3.2 + shift * 0.5;
        sym[5] = 0.9 - shift * 0.015;
        sym[6] = sym[2];
        sym[7] = sym[5];
        sym[8] = 2.4 + shift * 0.25;
        for (int sweep = 0; sweep < 10; ++sweep) {
            jacobi_rotate(sym, 0, 1);
            jacobi_rotate(sym, 0, 2);
            jacobi_rotate(sym, 1, 2);
        }
        double e0 = sym[0];
        double e1 = sym[4];
        double e2 = sym[8];
        double hi = (e0 >= e1) ? ((e0 >= e2) ? e0 : e2) : ((e1 >= e2) ? e1 : e2);
        eig_total += e0 * e0 + e1 * e1 + e2 * e2 + hi * 3.0;
    }
    printf("%.1f\n", rint(eig_total * 100.0));
    return 0;
}
