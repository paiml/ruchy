#include <math.h>
#include <stdio.h>

int main(void) {
    enum { N = 8 };
    const double pi = 3.14159265358979323846;
    const double re_in[N] = {1.0, 2.0, 3.0, 4.0, 2.0, 1.0, 0.0, -1.0};
    const double im_in[N] = {0.0, 0.5, -0.5, 1.0, 0.0, -1.0, 0.5, 0.0};
    double mag_sum = 0.0;
    for (int k = 0; k < N; ++k) {
        double r = 0.0, im = 0.0;
        for (int j = 0; j < N; ++j) {
            double ang = -2.0 * pi * (double)(k * j) / (double)N;
            double c = cos(ang), s = sin(ang);
            r += re_in[j] * c - im_in[j] * s;
            im += re_in[j] * s + im_in[j] * c;
        }
        mag_sum += sqrt(r * r + im * im);
    }
    printf("%.1f\n", round(mag_sum * 100.0));
    return 0;
}
