#include <math.h>
#include <stdio.h>

int main(void) {
    enum { DIM = 32, CELLS = 1024 };
    double left_m[CELLS];
    double right_m[CELLS];
    double prod_m[CELLS];
    for (int i = 0; i < CELLS; ++i) {
        left_m[i] = (double)((i % 7) + 1) * 0.25;
        right_m[i] = (double)(((i * 3) % 5) + 1) * 0.25;
        prod_m[i] = 0.0;
    }
    for (int r = 0; r < DIM; ++r) {
        for (int k = 0; k < DIM; ++k) {
            double pivot = left_m[r * DIM + k];
            for (int c = 0; c < DIM; ++c) {
                prod_m[r * DIM + c] += pivot * right_m[k * DIM + c];
            }
        }
    }
    double total = 0.0;
    for (int i = 0; i < CELLS; ++i) {
        total += prod_m[i];
    }
    printf("%.1f\n", round(total * 16.0));
    return 0;
}
