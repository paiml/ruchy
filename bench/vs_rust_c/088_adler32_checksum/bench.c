#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>

int main(void) {
    const uint32_t mod_adler = 65521u;
    uint32_t s1 = 1u;
    uint32_t s2 = 0u;
    for (uint32_t idx = 0; idx < 4096u; ++idx) {
        uint32_t octet = (idx * 131u + (idx / 16u) * 29u + 17u) % 256u;
        s1 = (s1 + octet) % mod_adler;
        s2 = (s2 + s1) % mod_adler;
    }
    printf("%" PRIu32 "\n", (s2 << 16) | s1);
    return 0;
}
