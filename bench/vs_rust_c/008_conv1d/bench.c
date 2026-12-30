#include <math.h>
#include <stdio.h>

int main(void) {
    enum { SIG_LEN = 512 };
    double signal[SIG_LEN];
    const double taps[5] = {0.1, 0.2, 0.4, 0.2, 0.1};
    for (int t = 0; t < SIG_LEN; ++t) {
        signal[t] = (double)((t * 7 + 3) % 29) * 0.25;
    }
    double energy = 0.0;
    for (int c = 2; c < SIG_LEN - 2; ++c) {
        double val = signal[c - 2] * taps[0]
            + signal[c - 1] * taps[1]
            + signal[c] * taps[2]
            + signal[c + 1] * taps[3]
            + signal[c + 2] * taps[4];
        energy += val;
    }
    printf("%.1f\n", round(energy * 100.0));
    return 0;
}
