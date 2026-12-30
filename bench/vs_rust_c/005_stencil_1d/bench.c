#include <math.h>
#include <stdio.h>

int main(void) {
    enum { WIDTH = 256 };
    double curr[WIDTH];
    double next[WIDTH];
    for (int p = 0; p < WIDTH; ++p) {
        curr[p] = (double)((p * 11) % 23) * 0.5;
    }
    for (int step = 0; step < 16; ++step) {
        next[0] = curr[0];
        next[WIDTH - 1] = curr[WIDTH - 1];
        for (int p = 1; p < WIDTH - 1; ++p) {
            next[p] = 0.25 * curr[p - 1] + 0.5 * curr[p] + 0.25 * curr[p + 1];
        }
        for (int p = 0; p < WIDTH; ++p) {
            curr[p] = next[p];
        }
    }
    double total = 0.0;
    for (int p = 0; p < WIDTH; ++p) {
        total += curr[p];
    }
    printf("%.1f\n", round(total * 100.0));
    return 0;
}
