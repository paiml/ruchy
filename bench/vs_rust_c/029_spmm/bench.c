#include <math.h>
#include <stdio.h>

int main(void) {
    const int row_ptr[5] = {0, 2, 4, 6, 8};
    const int col_idx[8] = {0, 2, 1, 3, 0, 3, 1, 2};
    const float vals[8] = {1.5f, 2.0f, -1.0f, 3.0f, 0.5f, 4.0f, 2.5f, -0.5f};
    const float dense_b[12] = {
        1.0f, 2.0f, 3.0f,
        4.0f, 5.0f, 6.0f,
        7.0f, 8.0f, 9.0f,
        10.0f, 11.0f, 12.0f
    };
    float out[12] = {0};
    for (int r = 0; r < 4; ++r) {
        for (int p = row_ptr[r]; p < row_ptr[r + 1]; ++p) {
            int c = col_idx[p];
            float v = vals[p];
            for (int j = 0; j < 3; ++j) {
                out[r * 3 + j] += v * dense_b[c * 3 + j];
            }
        }
    }
    float total = 0.0f;
    for (int i = 0; i < 12; ++i) {
        total += out[i];
    }
    printf("%.1f\n", round((double)total * 100.0));
    return 0;
}
