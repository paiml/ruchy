#include <stdint.h>
#include <stdio.h>

int main(void) {
    enum { TBL_SZ = 256 };
    uint64_t table[TBL_SZ];
    for (int i = 0; i < TBL_SZ; ++i) {
        table[i] = (uint64_t)((i * 37 + 11) % 997);
    }
    int cursor = 17;
    uint64_t accum = 0;
    for (int step = 0; step < 2048; ++step) {
        cursor = (cursor * 73 + 19) % TBL_SZ;
        accum += table[cursor];
    }
    printf("%llu\n", (unsigned long long)accum);
    return 0;
}
