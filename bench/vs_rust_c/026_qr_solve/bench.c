#include <math.h>
#include <stdio.h>

int main(void) {
    const double xs[4] = {0.0, 1.0, 2.0, 3.0};
    const double ys[4] = {1.0, 3.0, 5.0, 7.0};
    double sx = 0.0, sy = 0.0, sxx = 0.0, sxy = 0.0;
    for (int i = 0; i < 4; ++i) {
        sx += xs[i];
        sy += ys[i];
        sxx += xs[i] * xs[i];
        sxy += xs[i] * ys[i];
    }
    double slope = (4.0 * sxy - sx * sy) / (4.0 * sxx - sx * sx);
    double intercept = (sy - slope * sx) / 4.0;
    printf("%.1f\n", round((intercept + slope) * 1000.0));
    return 0;
}
