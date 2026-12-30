#include <math.h>
#include <stdio.h>

int main(void) {
    enum { FEATS = 32, ROWS = 64 };
    double w[FEATS] = {0};
    double xmat[ROWS * FEATS];
    double targets[ROWS];
    for (int r = 0; r < ROWS; ++r) {
        targets[r] = (double)((r * 5 + 1) % 11) * 0.25;
        for (int f = 0; f < FEATS; ++f) {
            xmat[r * FEATS + f] = (double)((r + f * 3) % 9) * 0.125;
        }
    }
    const double lr = 0.01;
    const double lambda = 0.05;
    for (int ep = 0; ep < 4; ++ep) {
        double grad[FEATS] = {0};
        for (int r = 0; r < ROWS; ++r) {
            double pred = 0.0;
            for (int f = 0; f < FEATS; ++f) {
                pred += xmat[r * FEATS + f] * w[f];
            }
            double err = pred - targets[r];
            for (int f = 0; f < FEATS; ++f) {
                grad[f] += err * xmat[r * FEATS + f];
            }
        }
        for (int f = 0; f < FEATS; ++f) {
            w[f] -= lr * (grad[f] / (double)ROWS + lambda * w[f]);
        }
    }
    double total = 0.0;
    for (int f = 0; f < FEATS; ++f) {
        total += w[f];
    }
    printf("%.1f\n", round(total * 10000.0));
    return 0;
}
