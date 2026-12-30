#include <math.h>
#include <stdio.h>

int main(void) {
    enum { KNOTS = 12 };
    double ky[KNOTS];
    double alpha[KNOTS] = {0.0};
    double ell[KNOTS] = {0.0};
    double mu[KNOTS] = {0.0};
    double z_vec[KNOTS] = {0.0};
    double c_coef[KNOTS] = {0.0};
    double b_coef[KNOTS] = {0.0};
    double d_coef[KNOTS] = {0.0};
    for (int i = 0; i < KNOTS; ++i) {
        double u = (double)i * 0.45;
        ky[i] = (u * u) / (1.0 + u) + 0.3 * (double)((i * 5 + 1) % 7);
    }
    for (int i = 1; i < KNOTS - 1; ++i) {
        alpha[i] = 3.0 * (ky[i + 1] - ky[i]) - 3.0 * (ky[i] - ky[i - 1]);
    }
    ell[0] = 1.0;
    for (int i = 1; i < KNOTS - 1; ++i) {
        double diag = 4.0 - mu[i - 1];
        ell[i] = (fabs(diag) > 1e-12) ? diag : 1.0;
        mu[i] = 1.0 / ell[i];
        z_vec[i] = (alpha[i] - z_vec[i - 1]) / ell[i];
    }
    for (int rev = 1; rev < KNOTS; ++rev) {
        int j = (KNOTS - 1) - rev;
        c_coef[j] = z_vec[j] - mu[j] * c_coef[j + 1];
        b_coef[j] = (ky[j + 1] - ky[j]) - (c_coef[j + 1] + 2.0 * c_coef[j]) / 3.0;
        d_coef[j] = (c_coef[j + 1] - c_coef[j]) / 3.0;
    }
    double spline_sum = 0.0;
    for (int q = 0; q < 60; ++q) {
        double xq = 0.1 + (double)q * 0.18;
        int seg = 0;
        for (int s = 0; s < KNOTS - 1; ++s) {
            if (xq >= (double)s) seg = s;
        }
        double dx = xq - (double)seg;
        double yq = ky[seg] + dx * (b_coef[seg] + dx * (c_coef[seg] + dx * d_coef[seg]));
        spline_sum += yq;
    }
    printf("%.1f\n", rint(spline_sum * 1000.0));
    return 0;
}
