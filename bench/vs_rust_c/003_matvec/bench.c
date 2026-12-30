#include <math.h>
#include <stdio.h>

int main(void) {
    enum { ROWS = 64, COLS = 48 };
    double mat[ROWS * COLS];
    double vec[COLS];
    for (int r = 0; r < ROWS; ++r) {
        for (int c = 0; c < COLS; ++c) {
            mat[r * COLS + c] = (double)((r * 3 + c * 5) % 17) * 0.25;
        }
    }
    for (int c = 0; c < COLS; ++c) {
        vec[c] = (double)((c * 2 + 1) % 9) * 0.5;
    }
    double checksum = 0.0;
    for (int r = 0; r < ROWS; ++r) {
        double row_acc = 0.0;
        for (int c = 0; c < COLS; ++c) {
            row_acc += mat[r * COLS + c] * vec[c];
        }
        checksum += row_acc;
    }
    printf("%.1f\n", round(checksum * 8.0));
    return 0;
}
