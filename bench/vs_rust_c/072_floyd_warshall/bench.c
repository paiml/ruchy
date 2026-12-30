#include <stdint.h>
#include <stdio.h>

int main(void) {
    enum { VERTS = 20 };
    const uint64_t big = 10000000ULL;
    uint64_t mat[VERTS * VERTS];
    for (int i = 0; i < VERTS * VERTS; ++i) mat[i] = big;
    for (int i = 0; i < VERTS; ++i) {
        mat[i * VERTS + i] = 0;
        int nxt = (i + 1) % VERTS;
        mat[i * VERTS + nxt] = (uint64_t)(i % 5 + 3);
        for (int j = 0; j < VERTS; ++j) {
            if (i != j && ((i * 5 + j * 9 + 1) % 4) == 0) {
                mat[i * VERTS + j] = (uint64_t)((i * 11 + j * 7 + 2) % 23 + 2);
            }
        }
    }
    for (int k = 0; k < VERTS; ++k) {
        for (int i = 0; i < VERTS; ++i) {
            uint64_t dik = mat[i * VERTS + k];
            for (int j = 0; j < VERTS; ++j) {
                uint64_t via = dik + mat[k * VERTS + j];
                if (via < mat[i * VERTS + j]) {
                    mat[i * VERTS + j] = via;
                }
            }
        }
    }
    uint64_t total_apsp = 0;
    for (int idx = 0; idx < VERTS * VERTS; ++idx) total_apsp += mat[idx];
    printf("%llu\n", (unsigned long long)total_apsp);
    return 0;
}
