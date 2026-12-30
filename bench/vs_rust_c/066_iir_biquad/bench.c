#include <math.h>
#include <stdio.h>

int main(void) {
    double b0 = 0.0674552738890719;
    double b1 = 0.1349105477781438;
    double b2 = 0.0674552738890719;
    double a1 = -1.1429805025399011;
    double a2 = 0.4128015980961888;
    double z1 = 0.0;
    double z2 = 0.0;
    double out_energy = 0.0;
    for (int n = 0; n < 512; ++n) {
        double xn = sin((double)n * 0.18) + 0.4 * sin((double)n * 1.15);
        double yn = b0 * xn + z1;
        z1 = b1 * xn - a1 * yn + z2;
        z2 = b2 * xn - a2 * yn;
        out_energy += yn * yn;
    }
    printf("%.1f\n", rint(out_energy * 1000.0));
    return 0;
}
