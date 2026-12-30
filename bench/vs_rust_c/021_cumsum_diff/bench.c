#include <math.h>
#include <stdio.h>

int main(void) {
    enum { SAMPLES = 512 };
    double wave[SAMPLES];
    for (int t = 0; t < SAMPLES; ++t) {
        wave[t] = sin((double)t * 0.125) + cos((double)t * 0.0625);
    }
    double variation = 0.0;
    for (int t = 1; t < SAMPLES; ++t) {
        variation += fabs(wave[t] - wave[t - 1]);
    }
    printf("%.1f\n", round(variation * 1000.0));
    return 0;
}
