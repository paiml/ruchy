#include <math.h>
#include <stdio.h>

int main(void) {
    enum { DIM = 1024 };
    double sq_sum = 0.0;
    for (int d = 0; d < DIM; ++d) {
        double v = (double)((d * 9 + 4) % 25) * 0.125 - 1.25;
        sq_sum += v * v;
    }
    printf("%.1f\n", round(sqrt(sq_sum) * 1000.0));
    return 0;
}
