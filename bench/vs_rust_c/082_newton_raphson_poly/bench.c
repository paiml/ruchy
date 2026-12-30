#include <math.h>
#include <stdio.h>

static double poly_val(double x, double bias) {
    return ((((x * x - 3.0) * x + 0.5) * x + 1.25) * x) - bias;
}

static double poly_deriv(double x) {
    return (((5.0 * x * x - 9.0) * x + 1.0) * x) + 1.25;
}

int main(void) {
    double root_sum = 0.0;
    for (int probe = 0; probe < 48; ++probe) {
        double bias = 1.0 + (double)probe * 0.15;
        double guess = 1.8 + (double)(probe % 7) * 0.12;
        for (int step = 0; step < 18; ++step) {
            double fx = poly_val(guess, bias);
            double dfx = poly_deriv(guess);
            if (fabs(dfx) > 1e-12) {
                guess -= fx / dfx;
            }
        }
        root_sum += guess;
    }
    printf("%.1f\n", rint(root_sum * 10000.0));
    return 0;
}
