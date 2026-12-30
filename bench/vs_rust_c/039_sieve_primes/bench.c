#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>

int main(void) {
    enum { LIMIT = 1000 };
    bool is_prime[LIMIT];
    for (int i = 0; i < LIMIT; ++i) is_prime[i] = true;
    is_prime[0] = false;
    is_prime[1] = false;
    for (int p = 2; p * p < LIMIT; ++p) {
        if (is_prime[p]) {
            for (int m = p * p; m < LIMIT; m += p) {
                is_prime[m] = false;
            }
        }
    }
    uint64_t prime_sum = 0;
    for (int k = 2; k < LIMIT; ++k) {
        if (is_prime[k]) prime_sum += (uint64_t)k;
    }
    printf("%llu\n", (unsigned long long)prime_sum);
    return 0;
}
