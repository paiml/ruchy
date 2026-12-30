#include <stdint.h>
#include <stdio.h>

static uint64_t euclid_gcd(uint64_t x, uint64_t y) {
    while (y != 0) {
        uint64_t rem = x % y;
        x = y;
        y = rem;
    }
    return x;
}

int main(void) {
    uint64_t total = 0;
    for (uint64_t i = 1; i < 120; ++i) {
        uint64_t p = i * 17 + 13;
        uint64_t q = i * 11 + 7;
        uint64_t g = euclid_gcd(p, q);
        uint64_t lcm = (p / g) * q;
        total += g + (lcm % 10007);
    }
    printf("%llu\n", (unsigned long long)total);
    return 0;
}
