#include <stdint.h>
#include <stdio.h>

static uint32_t round_bf16_rne(uint32_t bits32) {
    uint32_t upper16 = (bits32 >> 16) & 0xffffu;
    if ((upper16 & 0x7fffu) >= 0x7f80u) {
        return upper16;
    }
    uint32_t lsb = upper16 & 1u;
    uint32_t round_bias = 0x7fffu + lsb;
    return ((bits32 + round_bias) >> 16) & 0xffffu;
}

int main(void) {
    uint64_t digest = 0;
    for (uint64_t item = 0; item < 1024; ++item) {
        uint64_t hi = (item * 131 + 17) % 32000;
        uint64_t lo = (item * 4099 + 32768) % 65536;
        uint32_t word = (uint32_t)((hi << 16) | lo);
        uint64_t bf = (uint64_t)round_bf16_rne(word);
        digest = (digest + bf * (item % 17 + 1)) % 1000000007ULL;
    }
    printf("%llu\n", (unsigned long long)digest);
    return 0;
}
