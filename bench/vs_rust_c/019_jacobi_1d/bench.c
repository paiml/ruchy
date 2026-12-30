#include <math.h>
#include <stdio.h>

int main(void) {
    enum { NODES = 128 };
    double temp[NODES] = {0};
    double scratch[NODES] = {0};
    temp[0] = 100.0;
    temp[NODES - 1] = 20.0;
    for (int iter = 0; iter < 40; ++iter) {
        scratch[0] = 100.0;
        scratch[NODES - 1] = 20.0;
        for (int k = 1; k < NODES - 1; ++k) {
            scratch[k] = 0.5 * (temp[k - 1] + temp[k + 1]);
        }
        for (int k = 0; k < NODES; ++k) {
            temp[k] = scratch[k];
        }
    }
    double total = 0.0;
    for (int k = 0; k < NODES; ++k) {
        total += temp[k];
    }
    printf("%.1f\n", round(total * 100.0));
    return 0;
}
