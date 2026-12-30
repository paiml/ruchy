#include <stdint.h>
#include <stdio.h>

static uint64_t zigzag_encode(uint64_t prev, uint64_t curr) {
    return (curr >= prev) ? ((curr - prev) * 2ULL) : ((prev - curr) * 2ULL - 1ULL);
}

int main(void) {
    uint64_t prev = 1000;
    uint64_t total_bytes = 0;
    uint64_t total_hash = 0;
    for (uint64_t i = 0; i < 256; ++i) {
        uint64_t jitter = ((i * 29 + 11) % 37) * 7;
        uint64_t curr = 1000 + i * 50 + jitter;
        uint64_t rem = zigzag_encode(prev, curr);
        uint64_t bytes = 1;
        uint64_t h = 0;
        while (rem >= 128) {
            h += (rem & 0x7fULL) + 128;
            rem >>= 7;
            bytes += 1;
        }
        h += rem;
        total_bytes += bytes;
        total_hash = (total_hash + h) % 1000003ULL;
        prev = curr;
    }
    printf("%llu\n", (unsigned long long)(total_bytes * 1000000ULL + total_hash));
    return 0;
}
