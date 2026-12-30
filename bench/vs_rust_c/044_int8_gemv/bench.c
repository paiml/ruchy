#include <math.h>
#include <stdint.h>
#include <stdio.h>

int main(void) {
    enum { ROWS = 64, COLS = 64 };
    int64_t w_mat[ROWS * COLS];
    int64_t x_vec[COLS];
    double row_scales[ROWS];
    for (int c = 0; c < COLS; ++c) {
        x_vec[c] = (int64_t)((c * 13 + 5) % 25) - 12;
    }
    for (int r = 0; r < ROWS; ++r) {
        row_scales[r] = (double)((r * 7 + 3) % 15 + 1) * 0.00390625;
        for (int c = 0; c < COLS; ++c) {
            w_mat[r * COLS + c] = (int64_t)((r * 17 + c * 29 + 11) % 127) - 63;
        }
    }
    double checksum = 0.0;
    for (int r = 0; r < ROWS; ++r) {
        int64_t acc_i32 = 0;
        for (int c = 0; c < COLS; ++c) {
            acc_i32 += w_mat[r * COLS + c] * x_vec[c];
        }
        double bias = (double)(r % 9) * 0.25 - 1.0;
        checksum += (double)acc_i32 * row_scales[r] + bias;
    }
    printf("%.1f\n", rint(checksum * 256.0));
    return 0;
}
