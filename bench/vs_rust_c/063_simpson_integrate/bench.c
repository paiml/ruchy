#include <math.h>
#include <stdio.h>

static double integrand_fn(double x) {
    return exp(-0.25 * x) * cos(2.0 * x) + 1.0 / (1.0 + x * x);
}

int main(void) {
    enum { PANELS = 512 };
    double a = 0.0;
    double b = 6.0;
    double h = (b - a) / (double)PANELS;
    double acc = integrand_fn(a) + integrand_fn(b);
    for (int k = 1; k < PANELS; ++k) {
        double x = a + (double)k * h;
        double wt = (k % 2 == 1) ? 4.0 : 2.0;
        acc += wt * integrand_fn(x);
    }
    double integral = acc * h / 3.0;
    printf("%.1f\n", rint(integral * 100000.0));
    return 0;
}
