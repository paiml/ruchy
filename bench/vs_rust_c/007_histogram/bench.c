#include <stdint.h>
#include <stdio.h>

int main(void) {
    uint64_t bins[16] = {0};
    for (uint64_t s = 0; s < 4096; ++s) {
        uint64_t bucket = (s * s + 3 * s + 5) % 16;
        bins[bucket] += 1;
    }
    uint64_t weighted = 0;
    for (uint64_t b = 0; b < 16; ++b) {
        weighted += bins[b] * (b + 1);
    }
    printf("%llu\n", (unsigned long long)weighted);
    return 0;
}
