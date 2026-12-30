#include <math.h>
#include <stdio.h>

static double sample_nll(const double *logits, int offset, int classes, int target) {
    double hi = logits[offset];
    for (int c = 1; c < classes; ++c) {
        if (logits[offset + c] > hi) hi = logits[offset + c];
    }
    double sum_exp = 0.0;
    for (int c = 0; c < classes; ++c) {
        sum_exp += exp(logits[offset + c] - hi);
    }
    double lse = hi + log(sum_exp);
    return lse - logits[offset + target];
}

int main(void) {
    enum { BATCH = 32, CLASSES = 32 };
    double logits[BATCH * CLASSES];
    double total_loss = 0.0;
    for (int b = 0; b < BATCH; ++b) {
        for (int c = 0; c < CLASSES; ++c) {
            logits[b * CLASSES + c] = (double)((b * 37 + c * 17 + 5) % 47) * 0.15 - 3.5;
        }
        int target = (b * 7 + 3) % CLASSES;
        total_loss += sample_nll(logits, b * CLASSES, CLASSES, target);
    }
    printf("%.1f\n", rint((total_loss / (double)BATCH) * 10000.0));
    return 0;
}
