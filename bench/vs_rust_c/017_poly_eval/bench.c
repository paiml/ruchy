#include <math.h>
#include <stdio.h>

static double horner_deg6(double x) {
    return (((((0.0625 * x - 0.125) * x + 0.25) * x - 0.5) * x + 0.75) * x - 0.25) * x + 1.0;
}

int main(void) {
    double integral = 0.0;
    for (int k = 0; k < 512; ++k) {
        double pt = (double)k * 0.00390625 - 1.0;
        integral += horner_deg6(pt);
    }
    printf("%.1f\n", round(integral * 1000.0));
    return 0;
}
