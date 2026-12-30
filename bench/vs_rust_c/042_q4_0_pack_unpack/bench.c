#include <math.h>
#include <stdint.h>
#include <stdio.h>

static uint8_t pack_nibbles(int lo, int hi) {
    return (uint8_t)((lo & 0x0f) | ((hi & 0x0f) << 4));
}

static double unpack_lo(uint8_t byte_val) {
    return (double)(byte_val & 0x0f) - 8.0;
}

static double unpack_hi(uint8_t byte_val) {
    return (double)((byte_val >> 4) & 0x0f) - 8.0;
}

int main(void) {
    enum { HALF_LEN = 512 };
    uint8_t packed[HALF_LEN];
    double acts[HALF_LEN * 2];
    for (int pair = 0; pair < HALF_LEN; ++pair) {
        int q_lo = (pair * 7 + 3) % 16;
        int q_hi = (pair * 11 + 5) % 16;
        packed[pair] = pack_nibbles(q_lo, q_hi);
        acts[pair * 2] = (double)((pair * 13 + 1) % 23) * 0.125 - 1.0;
        acts[pair * 2 + 1] = (double)((pair * 17 + 9) % 29) * 0.125 - 1.25;
    }
    double dot_sum = 0.0;
    for (int pair = 0; pair < HALF_LEN; ++pair) {
        double blk_scale = 0.0625 * (double)((pair / 16) % 7 + 1);
        double w_lo = unpack_lo(packed[pair]) * blk_scale;
        double w_hi = unpack_hi(packed[pair]) * blk_scale;
        dot_sum += w_lo * acts[pair * 2] + w_hi * acts[pair * 2 + 1];
    }
    printf("%.1f\n", rint(dot_sum * 1024.0));
    return 0;
}
