#include <stdint.h>
#include <stdio.h>

int main(void) {
    enum { SIDE = 32, CELLS = 1024 };
    uint64_t grid[CELLS];
    uint64_t trans[CELLS];
    for (int r = 0; r < SIDE; ++r) {
        for (int c = 0; c < SIDE; ++c) {
            grid[r * SIDE + c] = (uint64_t)((r * 17 + c * 5 + 3) % 101);
        }
    }
    for (int r = 0; r < SIDE; ++r) {
        for (int c = 0; c < SIDE; ++c) {
            trans[c * SIDE + r] = grid[r * SIDE + c];
        }
    }
    uint64_t digest = 0;
    for (int idx = 0; idx < CELLS; ++idx) {
        digest += trans[idx] * (uint64_t)((idx % 13) + 1);
    }
    printf("%llu\n", (unsigned long long)digest);
    return 0;
}
