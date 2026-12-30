#include <math.h>
#include <stdio.h>

int main(void) {
    enum { SIDE = 16, OUT_SIDE = SIDE - 2 };
    double img[SIDE * SIDE];
    for (int y = 0; y < SIDE; ++y) {
        for (int x = 0; x < SIDE; ++x) {
            img[y * SIDE + x] = (double)((y * 19 + x * 13 + 7) % 37) * 0.25 - 4.0;
        }
    }
    double kern[9] = {-1.0, 0.0, 1.0, -2.0, 0.0, 2.0, -1.0, 0.0, 1.0};
    double feat_sum = 0.0;
    for (int oy = 0; oy < OUT_SIDE; ++oy) {
        for (int ox = 0; ox < OUT_SIDE; ++ox) {
            double conv_acc = 0.0;
            for (int ky = 0; ky < 3; ++ky) {
                for (int kx = 0; kx < 3; ++kx) {
                    conv_acc += img[(oy + ky) * SIDE + (ox + kx)] * kern[ky * 3 + kx];
                }
            }
            if (conv_acc > 0.0) {
                feat_sum += conv_acc;
            }
        }
    }
    printf("%.1f\n", rint(feat_sum * 16.0));
    return 0;
}
