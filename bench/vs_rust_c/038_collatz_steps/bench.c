#include <stdint.h>
#include <stdio.h>

static uint64_t collatz_len(uint64_t cur) {
    uint64_t steps = 0;
    while (cur > 1) {
        cur = (cur % 2 == 0) ? (cur / 2) : (3 * cur + 1);
        steps += 1;
    }
    return steps;
}

int main(void) {
    uint64_t total_steps = 0;
    for (uint64_t seed = 1; seed < 400; ++seed) {
        total_steps += collatz_len(seed);
    }
    printf("%llu\n", (unsigned long long)total_steps);
    return 0;
}
