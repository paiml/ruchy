#include <math.h>
#include <stdio.h>

static double gelu_tanh_approx(double z) {
    double c_sqrt_2_pi = 0.7978845608028654;
    double cubic = z + 0.044715 * z * z * z;
    return 0.5 * z * (1.0 + tanh(c_sqrt_2_pi * cubic));
}

int main(void) {
    enum { COUNT = 1024 };
    double approx_sum = 0.0;
    double max_gap = 0.0;
    double inv_sqrt2 = 0.70710678118654752440;
    for (int idx = 0; idx < COUNT; ++idx) {
        double x = (double)idx * 0.01 - 5.12;
        double approx = gelu_tanh_approx(x);
        double exact = 0.5 * x * (1.0 + erf(x * inv_sqrt2));
        approx_sum += approx;
        double gap = fabs(approx - exact);
        if (gap > max_gap) max_gap = gap;
    }
    printf("%.1f\n", rint((approx_sum + max_gap * 1000.0) * 100.0));
    return 0;
}
