#include <stdint.h>
#include <stdio.h>

int main(void) {
    uint64_t hash = 14695981039346656037ULL;
    uint64_t fnv_prime = 1099511628211ULL;
    for (uint64_t pos = 0; pos < 256; ++pos) {
        uint64_t octet = (pos * 47ULL + 19ULL) & 0xffULL;
        hash ^= octet;
        hash *= fnv_prime;
    }
    printf("%llu\n", (unsigned long long)hash);
    return 0;
}
