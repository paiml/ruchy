#include <stdint.h>
#include <stdio.h>

int main(void) {
    uint64_t running = 0;
    uint64_t grand = 0;
    for (uint64_t i = 0; i < 1024; ++i) {
        uint64_t v = ((i * 13 + 7) % 19) + 1;
        running += v;
        grand += running;
    }
    printf("%llu\n", (unsigned long long)grand);
    return 0;
}
