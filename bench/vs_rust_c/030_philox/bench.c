#include <stdint.h>
#include <stdio.h>

static void philox4x32_10(uint32_t k0, uint32_t k1, uint32_t c[4]) {
    const uint64_t m0 = 0xD2511F53ULL;
    const uint64_t m1 = 0xCD9E8D57ULL;
    const uint32_t w0 = 0x9E3779B9U;
    const uint32_t w1 = 0xBB67AE85U;
    uint32_t rk0 = k0, rk1 = k1;
    for (int r = 0; r < 10; ++r) {
        uint64_t p0 = m0 * (uint64_t)c[0];
        uint64_t p1 = m1 * (uint64_t)c[2];
        uint32_t hi0 = (uint32_t)(p0 >> 32), lo0 = (uint32_t)p0;
        uint32_t hi1 = (uint32_t)(p1 >> 32), lo1 = (uint32_t)p1;
        uint32_t nc0 = hi1 ^ c[1] ^ rk0;
        uint32_t nc1 = lo1;
        uint32_t nc2 = hi0 ^ c[3] ^ rk1;
        uint32_t nc3 = lo0;
        c[0] = nc0; c[1] = nc1; c[2] = nc2; c[3] = nc3;
        if (r < 9) {
            rk0 += w0;
            rk1 += w1;
        }
    }
}

int main(void) {
    uint64_t acc = 0;
    for (uint32_t step = 0; step < 32; ++step) {
        uint32_t lane[4] = {step, 0, 0, 1};
        philox4x32_10(12345U, 67890U, lane);
        acc += (uint64_t)lane[0] + (uint64_t)lane[3];
    }
    printf("%llu\n", (unsigned long long)acc);
    return 0;
}
