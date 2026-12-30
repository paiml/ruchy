#include <math.h>
#include <stdio.h>

int main(void) {
    enum { N_SAMPLES = 512, N_TAPS = 15 };
    double wav[N_SAMPLES];
    double taps[N_TAPS];
    for (int i = 0; i < N_SAMPLES; ++i) {
        double t = (double)i;
        wav[i] = sin(t * 0.09) + 0.5 * cos(t * 0.73);
    }
    for (int k = 0; k < N_TAPS; ++k) {
        double d = (double)k - 7.0;
        taps[k] = exp(-0.12 * d * d) * 0.2;
    }
    double rms_acc = 0.0;
    for (int i = N_TAPS; i < N_SAMPLES; ++i) {
        double y = 0.0;
        for (int k = 0; k < N_TAPS; ++k) {
            y += taps[k] * wav[i - k];
        }
        rms_acc += y * y;
    }
    double rms = sqrt(rms_acc / (double)(N_SAMPLES - N_TAPS));
    printf("%.1f\n", rint(rms * 10000.0));
    return 0;
}
