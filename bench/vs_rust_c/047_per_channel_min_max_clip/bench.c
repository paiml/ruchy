#include <math.h>
#include <stdio.h>

static double channel_outlier_clip(const double *buf, int start, int width) {
    double sum_x = 0.0;
    for (int i = 0; i < width; ++i) {
        sum_x += buf[start + i];
    }
    double mu = sum_x / (double)width;
    double var_sum = 0.0;
    for (int i = 0; i < width; ++i) {
        double d = buf[start + i] - mu;
        var_sum += d * d;
    }
    double sigma = sqrt(var_sum / (double)width);
    if (sigma <= 1.0e-12) {
        return 0.0;
    }
    double lo_cut = mu - 1.75 * sigma;
    double hi_cut = mu + 1.75 * sigma;
    double clipped_cnt = 0.0;
    double clip_penalty = 0.0;
    for (int i = 0; i < width; ++i) {
        double x = buf[start + i];
        double clamped = x;
        if (clamped < lo_cut) clamped = lo_cut;
        if (clamped > hi_cut) clamped = hi_cut;
        double excess = fabs(x - clamped);
        if (excess > 0.0) {
            clipped_cnt += 1.0;
            clip_penalty += excess;
        }
    }
    return (hi_cut - lo_cut) + clipped_cnt * 0.25 + clip_penalty;
}

int main(void) {
    enum { CHANNELS = 16, WIDTH = 64 };
    double data[CHANNELS * WIDTH];
    for (int ch = 0; ch < CHANNELS; ++ch) {
        double scale = (double)(ch % 5 + 1) * 0.25;
        for (int i = 0; i < WIDTH; ++i) {
            double base = (double)((ch * 23 + i * 11 + 7) % 83) - 41.0;
            double spike = (i % 13 == 0) ? 3.5 : 1.0;
            data[ch * WIDTH + i] = base * scale * spike * 0.0625;
        }
    }
    double metric_sum = 0.0;
    for (int ch = 0; ch < CHANNELS; ++ch) {
        metric_sum += channel_outlier_clip(data, ch * WIDTH, WIDTH);
    }
    printf("%.1f\n", rint(metric_sum * 1000.0));
    return 0;
}
