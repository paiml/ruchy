#include <math.h>
#include <stdio.h>

int main(void) {
    enum { VOCAB = 64 };
    double logits[VOCAB];
    for (int j = 0; j < VOCAB; ++j) {
        logits[j] = (double)((j * 5 + 2) % 19) * 0.25 - 2.0;
    }
    double peak = logits[0];
    for (int j = 1; j < VOCAB; ++j) {
        if (logits[j] > peak) {
            peak = logits[j];
        }
    }
    double weights[VOCAB];
    double denom = 0.0;
    for (int j = 0; j < VOCAB; ++j) {
        weights[j] = exp(logits[j] - peak);
        denom += weights[j];
    }
    double expected = 0.0;
    for (int j = 0; j < VOCAB; ++j) {
        expected += (weights[j] / denom) * (double)(j + 1);
    }
    printf("%.1f\n", round(expected * 1000.0));
    return 0;
}
