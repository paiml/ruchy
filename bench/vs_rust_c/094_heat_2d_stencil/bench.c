#include <math.h>
#include <stdio.h>

enum { SIDE = 16 };

static void init_grid(double cur[SIDE * SIDE], double nxt[SIDE * SIDE]) {
    for (int r = 0; r < SIDE; ++r) {
        for (int c = 0; c < SIDE; ++c) {
            double val = (r == 0) ? 100.0 : ((c == 0) ? 50.0 : 0.0);
            cur[r * SIDE + c] = val;
            nxt[r * SIDE + c] = val;
        }
    }
}

static void heat_step(double cur[SIDE * SIDE], double nxt[SIDE * SIDE], double alpha) {
    for (int r = 1; r < SIDE - 1; ++r) {
        for (int c = 1; c < SIDE - 1; ++c) {
            double center = cur[r * SIDE + c];
            double lap = cur[(r - 1) * SIDE + c] + cur[(r + 1) * SIDE + c] +
                         cur[r * SIDE + c - 1] + cur[r * SIDE + c + 1] - 4.0 * center;
            nxt[r * SIDE + c] = center + alpha * lap;
        }
    }
    for (int r = 1; r < SIDE - 1; ++r) {
        for (int c = 1; c < SIDE - 1; ++c) {
            cur[r * SIDE + c] = nxt[r * SIDE + c];
        }
    }
}

int main(void) {
    double cur[SIDE * SIDE];
    double nxt[SIDE * SIDE];
    init_grid(cur, nxt);
    for (int iter = 0; iter < 30; ++iter) {
        heat_step(cur, nxt, 0.2);
    }
    double heat_sum = 0.0;
    for (int r = 1; r < SIDE - 1; ++r) {
        for (int c = 1; c < SIDE - 1; ++c) {
            heat_sum += cur[r * SIDE + c] * (1.0 + 0.05 * (double)r);
        }
    }
    printf("%.1f\n", rint(heat_sum * 100.0));
    return 0;
}
