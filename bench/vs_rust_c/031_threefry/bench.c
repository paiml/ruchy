#include <stdint.h>
#include <stdio.h>

static uint64_t rotl64(uint64_t v, unsigned int r) {
    return (v << r) | (v >> (64U - r));
}

static void threefry4x64_20(const uint64_t key[4], const uint64_t ctr[4], uint64_t x[4]) {
    const uint64_t c240 = 0x1BD11BDAA9FC1A22ULL;
    const unsigned int rot[8][2] = {
        {14, 16}, {52, 57}, {23, 40}, {5, 37},
        {25, 33}, {46, 12}, {58, 22}, {32, 32}
    };
    uint64_t ks[5] = {key[0], key[1], key[2], key[3], c240 ^ key[0] ^ key[1] ^ key[2] ^ key[3]};
    for (int i = 0; i < 4; ++i) {
        x[i] = ctr[i] + ks[i];
    }
    for (int r = 0; r < 20; ++r) {
        unsigned int r0 = rot[r & 7][0], r1 = rot[r & 7][1];
        if ((r & 1) == 0) {
            x[0] += x[1]; x[1] = rotl64(x[1], r0) ^ x[0];
            x[2] += x[3]; x[3] = rotl64(x[3], r1) ^ x[2];
        } else {
            x[0] += x[3]; x[3] = rotl64(x[3], r0) ^ x[0];
            x[2] += x[1]; x[1] = rotl64(x[1], r1) ^ x[2];
        }
        if ((r + 1) % 4 == 0) {
            int s = (r + 1) / 4;
            x[0] += ks[s % 5];
            x[1] += ks[(s + 1) % 5];
            x[2] += ks[(s + 2) % 5];
            x[3] += ks[(s + 3) % 5] + (uint64_t)s;
        }
    }
}

int main(void) {
    const uint64_t key[4] = {11, 22, 33, 44};
    uint64_t fold_sum = 0;
    for (uint64_t idx = 0; idx < 24; ++idx) {
        uint64_t ctr[4] = {idx, 7, 13, 19};
        uint64_t words[4];
        threefry4x64_20(key, ctr, words);
        fold_sum += words[0] + words[2];
    }
    printf("%llu\n", (unsigned long long)fold_sum);
    return 0;
}
