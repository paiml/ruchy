#include <math.h>
#include <stdio.h>

int main(void) {
    enum { N_PARAMS = 128, STEPS = 10 };
    double lr = 0.01;
    double beta1 = 0.9;
    double beta2 = 0.999;
    double wd = 0.01;
    double eps = 1.0e-8;
    double theta[N_PARAMS];
    double mom1[N_PARAMS];
    double mom2[N_PARAMS];
    for (int p = 0; p < N_PARAMS; ++p) {
        theta[p] = (double)((p * 11 + 3) % 41) * 0.05 - 1.0;
        mom1[p] = 0.0;
        mom2[p] = 0.0;
    }
    double b1_pow = 1.0;
    double b2_pow = 1.0;
    for (int step = 1; step <= STEPS; ++step) {
        b1_pow *= beta1;
        b2_pow *= beta2;
        double corr1 = 1.0 - b1_pow;
        double corr2 = 1.0 - b2_pow;
        for (int p = 0; p < N_PARAMS; ++p) {
            double grad = 0.25 * theta[p] + sin((double)(step * 7 + p) * 0.1) * 0.1;
            double m_next = beta1 * mom1[p] + (1.0 - beta1) * grad;
            double v_next = beta2 * mom2[p] + (1.0 - beta2) * grad * grad;
            mom1[p] = m_next;
            mom2[p] = v_next;
            double m_hat = m_next / corr1;
            double v_hat = v_next / corr2;
            double decayed = theta[p] * (1.0 - lr * wd);
            theta[p] = decayed - lr * m_hat / (sqrt(v_hat) + eps);
        }
    }
    double norm_sq = 0.0;
    for (int p = 0; p < N_PARAMS; ++p) {
        norm_sq += theta[p] * theta[p];
    }
    printf("%.1f\n", rint(norm_sq * 10000.0));
    return 0;
}
