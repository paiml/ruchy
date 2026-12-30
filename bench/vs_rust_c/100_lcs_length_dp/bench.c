#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>

int main(void) {
    enum { LEN_A = 48, LEN_B = 48 };
    uint64_t seq_a[LEN_A];
    uint64_t seq_b[LEN_B];
    for (int i = 0; i < LEN_A; ++i) {
        seq_a[i] = (uint64_t)((i * 5 + (i / 3) * 2 + 1) % 6);
        seq_b[i] = (uint64_t)((i * 7 + (i / 4) * 3 + 2) % 6);
    }
    uint64_t prev_row[LEN_B + 1] = {0};
    uint64_t curr_row[LEN_B + 1] = {0};
    for (int i = 0; i < LEN_A; ++i) {
        curr_row[0] = 0;
        for (int j = 0; j < LEN_B; ++j) {
            if (seq_a[i] == seq_b[j]) {
                curr_row[j + 1] = prev_row[j] + 1;
            } else {
                uint64_t up = prev_row[j + 1];
                uint64_t left = curr_row[j];
                curr_row[j + 1] = (up >= left) ? up : left;
            }
        }
        for (int j = 0; j <= LEN_B; ++j) {
            prev_row[j] = curr_row[j];
        }
    }
    uint64_t row_sum = 0;
    for (int j = 0; j <= LEN_B; ++j) {
        row_sum += prev_row[j];
    }
    printf("%" PRIu64 "\n", prev_row[LEN_B] * 10000u + row_sum);
    return 0;
}
