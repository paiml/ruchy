#include <math.h>
#include <stdio.h>

static double layernorm_slice(const double *feat, const double *scale, const double *shift,
                              int base, int width) {
    double mu = 0.0;
    for (int c = 0; c < width; ++c) {
        mu += feat[base + c];
    }
    mu /= (double)width;
    double var_acc = 0.0;
    for (int c = 0; c < width; ++c) {
        double centered = feat[base + c] - mu;
        var_acc += centered * centered;
    }
    double inv_std = 1.0 / sqrt(var_acc / (double)width + 1.0e-5);
    double energy = 0.0;
    for (int c = 0; c < width; ++c) {
        double y = (feat[base + c] - mu) * inv_std * scale[c] + shift[c];
        energy += y * y;
    }
    return energy;
}

int main(void) {
    enum { BATCH = 16, WIDTH = 64 };
    double feat[BATCH * WIDTH];
    double scale[WIDTH];
    double shift[WIDTH];
    for (int c = 0; c < WIDTH; ++c) {
        scale[c] = 0.8 + (double)(c % 9) * 0.05;
        shift[c] = (double)(c % 5) * 0.1 - 0.2;
    }
    for (int b = 0; b < BATCH; ++b) {
        for (int c = 0; c < WIDTH; ++c) {
            feat[b * WIDTH + c] = (double)((b * 43 + c * 19 + 3) % 71) * 0.08 - 2.0;
        }
    }
    double acc = 0.0;
    for (int b = 0; b < BATCH; ++b) {
        acc += layernorm_slice(feat, scale, shift, b * WIDTH, WIDTH);
    }
    printf("%.1f\n", rint(acc * 1000.0));
    return 0;
}
