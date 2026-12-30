#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>

int main(void) {
    enum { TEXT_LEN = 512, PAT_LEN = 6 };
    const uint64_t pat[PAT_LEN] = {1, 2, 1, 3, 1, 2};
    uint64_t text[TEXT_LEN];
    for (int i = 0; i < TEXT_LEN; ++i) {
        int blk = i % 19;
        if (blk < PAT_LEN) {
            text[i] = pat[blk];
        } else {
            text[i] = (uint64_t)((i * 5 + 1) % 4);
        }
    }
    int lps[PAT_LEN] = {0};
    int pref = 0;
    for (int i = 1; i < PAT_LEN; ++i) {
        while (pref > 0 && pat[i] != pat[pref]) {
            pref = lps[pref - 1];
        }
        if (pat[i] == pat[pref]) {
            pref += 1;
        }
        lps[i] = pref;
    }
    int matched = 0;
    uint64_t hits = 0;
    uint64_t pos_sum = 0;
    for (int i = 0; i < TEXT_LEN; ++i) {
        while (matched > 0 && text[i] != pat[matched]) {
            matched = lps[matched - 1];
        }
        if (text[i] == pat[matched]) {
            matched += 1;
        }
        if (matched == PAT_LEN) {
            hits += 1;
            pos_sum += (uint64_t)(i + 1 - PAT_LEN);
            matched = lps[matched - 1];
        }
    }
    printf("%" PRIu64 "\n", hits * 100000u + pos_sum);
    return 0;
}
