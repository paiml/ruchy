#include <inttypes.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>

int main(void) {
    enum { NV = 10 };
    const double vx[NV] = {50.0, 60.0, 92.0, 66.0, 76.0, 50.0, 24.0, 34.0, 8.0, 40.0};
    const double vy[NV] = {94.0, 62.0, 62.0, 42.0, 10.0, 30.0, 10.0, 42.0, 62.0, 62.0};
    uint64_t inside_cnt = 0;
    uint64_t weighted_hits = 0;
    for (uint64_t q = 0; q < 256; ++q) {
        double qx = (double)(((q * 19 + 3) % 48) * 2 + 1);
        double qy = (double)(((q * 31 + 7) % 48) * 2 + 1);
        uint64_t crossings = 0;
        for (int edge = 0; edge < NV; ++edge) {
            int prev = (edge == 0) ? (NV - 1) : (edge - 1);
            double y_a = vy[edge];
            double y_b = vy[prev];
            if ((y_a > qy) != (y_b > qy)) {
                double dy = y_b - y_a;
                if (fabs(dy) > 1e-12) {
                    double x_int = vx[edge] + (qy - y_a) * (vx[prev] - vx[edge]) / dy;
                    if (qx < x_int) {
                        crossings += 1;
                    }
                }
            }
        }
        if ((crossings % 2) == 1) {
            inside_cnt += 1;
            weighted_hits += q + 1;
        }
    }
    printf("%" PRIu64 "\n", inside_cnt * 100000 + weighted_hits);
    return 0;
}
