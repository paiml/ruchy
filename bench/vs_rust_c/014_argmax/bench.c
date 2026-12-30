#include <stdint.h>
#include <stdio.h>

int main(void) {
    uint64_t best_idx = 0;
    uint64_t best_val = 47;
    for (uint64_t i = 1; i < 2048; ++i) {
        uint64_t val = (i * 199 + 47) % 1009 + (i % 7) * 13;
        if (val > best_val) {
            best_val = val;
            best_idx = i;
        }
    }
    printf("%llu\n", (unsigned long long)(best_idx * 10000 + best_val));
    return 0;
}
