#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>

static uint32_t rotl32(uint32_t v, unsigned n) {
    return (v << n) | (v >> (32u - n));
}

static void qround(uint32_t s[16], int ia, int ib, int ic, int id) {
    uint32_t va = s[ia];
    uint32_t vb = s[ib];
    uint32_t vc = s[ic];
    uint32_t vd = s[id];
    va += vb;
    vd = rotl32(vd ^ va, 16u);
    vc += vd;
    vb = rotl32(vb ^ vc, 12u);
    va += vb;
    vd = rotl32(vd ^ va, 8u);
    vc += vd;
    vb = rotl32(vb ^ vc, 7u);
    s[ia] = va;
    s[ib] = vb;
    s[ic] = vc;
    s[id] = vd;
}

int main(void) {
    uint32_t init[16];
    init[0] = 0x61707865u;
    init[1] = 0x3320646eu;
    init[2] = 0x79622d32u;
    init[3] = 0x6b206574u;
    for (uint32_t k = 4; k < 16; ++k) {
        init[k] = (uint32_t)((uint64_t)k * 1664525ull + 1013904223ull);
    }
    uint32_t state[16];
    for (int k = 0; k < 16; ++k) state[k] = init[k];
    for (int dr = 0; dr < 10; ++dr) {
        qround(state, 0, 4, 8, 12);
        qround(state, 1, 5, 9, 13);
        qround(state, 2, 6, 10, 14);
        qround(state, 3, 7, 11, 15);
        qround(state, 0, 5, 10, 15);
        qround(state, 1, 6, 11, 12);
        qround(state, 2, 7, 8, 13);
        qround(state, 3, 4, 9, 14);
    }
    uint32_t digest = 0u;
    for (int k = 0; k < 16; ++k) {
        uint32_t word = state[k] + init[k];
        digest ^= word;
    }
    printf("%" PRIu32 "\n", digest);
    return 0;
}
