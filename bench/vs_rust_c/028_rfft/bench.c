#include <math.h>
#include <stdio.h>

int main(void) {
    enum { N = 8 };
    const double pi = 3.14159265358979323846;
    const double wave[N] = {1.0, 3.0, 2.0, 0.0, -1.0, -2.0, 1.0, 4.0};
    double power = 0.0;
    for (int k = 0; k <= N / 2; ++k) {
        double r = 0.0, im = 0.0;
        for (int j = 0; j < N; ++j) {
            double ang = -2.0 * pi * (double)(k * j) / (double)N;
            r += wave[j] * cos(ang);
            im += wave[j] * sin(ang);
        }
        power += r * r + im * im;
    }
    printf("%.1f\n", round(power * 100.0));
    return 0;
}
