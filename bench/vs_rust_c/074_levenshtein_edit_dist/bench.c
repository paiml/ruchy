#include <stdint.h>
#include <stdio.h>

static int min3(int a, int b, int c) {
    int m = (a < b) ? a : b;
    return (m < c) ? m : c;
}

static int edit_distance(const uint8_t *lhs, const uint8_t *rhs, int len) {
    int stride = len + 1;
    int tbl[33 * 33];
    for (int i = 0; i < stride; ++i) {
        tbl[i * stride] = i;
        tbl[i] = i;
    }
    for (int i = 1; i < stride; ++i) {
        for (int j = 1; j < stride; ++j) {
            int cost = (lhs[i - 1] == rhs[j - 1]) ? 0 : 1;
            int del_c = tbl[(i - 1) * stride + j] + 1;
            int ins_c = tbl[i * stride + (j - 1)] + 1;
            int sub_c = tbl[(i - 1) * stride + (j - 1)] + cost;
            tbl[i * stride + j] = min3(del_c, ins_c, sub_c);
        }
    }
    return tbl[len * stride + len];
}

int main(void) {
    enum { SEQ_LEN = 32 };
    int total_dist = 0;
    uint8_t seq_a[SEQ_LEN];
    uint8_t seq_b[SEQ_LEN];
    for (int pair = 0; pair < 16; ++pair) {
        for (int k = 0; k < SEQ_LEN; ++k) {
            seq_a[k] = (uint8_t)((pair * 11 + k * 7 + 3) % 6);
            seq_b[k] = (uint8_t)((pair * 13 + k * 5 + 1) % 6);
        }
        total_dist += edit_distance(seq_a, seq_b, SEQ_LEN);
    }
    printf("%d\n", total_dist);
    return 0;
}
