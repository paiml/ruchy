#include <math.h>
#include <stdio.h>

static double channel_snr_metric(const double *samples, int start_idx, int width) {
    double max_mag = 0.0;
    for (int k = 0; k < width; ++k) {
        double a = fabs(samples[start_idx + k]);
        if (a > max_mag) max_mag = a;
    }
    double step = max_mag / 63.0;
    double sig_pow = 0.0;
    double noise_pow = 0.0;
    for (int k = 0; k < width; ++k) {
        double v = samples[start_idx + k];
        double q = rint(v / step);
        if (q < -63.0) q = -63.0;
        if (q > 63.0) q = 63.0;
        double err = v - q * step;
        sig_pow += v * v;
        noise_pow += err * err;
    }
    return sig_pow / (noise_pow + 1.0e-6);
}

int main(void) {
    enum { CHANNELS = 16, WIDTH = 64 };
    double tensor[CHANNELS * WIDTH];
    for (int ch = 0; ch < CHANNELS; ++ch) {
        double gain = (double)(ch % 5 + 1) * 0.375;
        for (int k = 0; k < WIDTH; ++k) {
            double raw = (double)((ch * 23 + k * 11 + 7) % 83) - 41.0;
            tensor[ch * WIDTH + k] = raw * gain * 0.0625;
        }
    }
    double snr_sum = 0.0;
    for (int ch = 0; ch < CHANNELS; ++ch) {
        snr_sum += channel_snr_metric(tensor, ch * WIDTH, WIDTH);
    }
    printf("%.1f\n", rint(snr_sum * 10.0));
    return 0;
}
