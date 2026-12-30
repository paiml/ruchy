#include <stdint.h>
#include <stdio.h>

static size_t lower_bound_nat(const uint64_t *haystack, size_t len, uint64_t needle) {
    size_t lo = 0;
    size_t hi = len;
    while (lo < hi) {
        size_t mid = lo + (hi - lo) / 2;
        if (haystack[mid] < needle) {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    return lo;
}

int main(void) {
    enum { ARR_LEN = 2048 };
    uint64_t sorted[ARR_LEN];
    uint64_t running = 3;
    for (size_t i = 0; i < ARR_LEN; ++i) {
        running += (uint64_t)((i * 7 + 5) % 13 + 1);
        sorted[i] = running;
    }
    uint64_t max_val = running + 20;
    uint64_t pos_sum = 0;
    for (uint64_t q = 0; q < 512; ++q) {
        uint64_t needle = (q * 197 + 31) % max_val;
        uint64_t idx = (uint64_t)lower_bound_nat(sorted, ARR_LEN, needle);
        pos_sum += idx * ((q % 7) + 1);
    }
    printf("%llu\n", (unsigned long long)pos_sum);
    return 0;
}
