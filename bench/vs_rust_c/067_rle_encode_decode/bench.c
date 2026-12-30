#include <stdio.h>

int main(void) {
    enum { RAW_LEN = 256 };
    int src[RAW_LEN];
    for (int i = 0; i < RAW_LEN; ++i) {
        src[i] = ((i / 5) * 3 + (i / 17)) % 7;
    }
    int rle_vals[RAW_LEN];
    int rle_runs[RAW_LEN];
    int n_runs = 0;
    int cur_val = src[0];
    int cur_cnt = 1;
    for (int i = 1; i < RAW_LEN; ++i) {
        if (src[i] == cur_val) {
            cur_cnt += 1;
        } else {
            rle_vals[n_runs] = cur_val;
            rle_runs[n_runs] = cur_cnt;
            n_runs += 1;
            cur_val = src[i];
            cur_cnt = 1;
        }
    }
    rle_vals[n_runs] = cur_val;
    rle_runs[n_runs] = cur_cnt;
    n_runs += 1;

    int decoded[RAW_LEN];
    int write_pos = 0;
    for (int r = 0; r < n_runs; ++r) {
        for (int step = 0; step < rle_runs[r]; ++step) {
            decoded[write_pos++] = rle_vals[r];
        }
    }
    int matches = 0;
    for (int i = 0; i < RAW_LEN; ++i) {
        if (decoded[i] == src[i]) {
            matches += 1;
        }
    }
    printf("%d\n", matches * 1000 + n_runs);
    return 0;
}
