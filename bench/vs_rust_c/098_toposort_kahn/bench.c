#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>

enum { NV = 24 };

static void build_dag(uint8_t dag[NV * NV], uint64_t indeg[NV]) {
    for (int u = 0; u < NV; ++u) {
        for (int v = u + 1; v < NV; ++v) {
            int u_perm = (u * 7 + 5) % NV;
            int v_perm = (v * 7 + 5) % NV;
            if (((u * 5 + v * 11 + 1) % 4) == 0 && dag[u_perm * NV + v_perm] == 0) {
                dag[u_perm * NV + v_perm] = 1;
                indeg[v_perm] += 1;
            }
        }
    }
}

static int pick_ready(const uint8_t emitted[NV], const uint64_t indeg[NV]) {
    for (int cand = 0; cand < NV; ++cand) {
        if (!emitted[cand] && indeg[cand] == 0) return cand;
    }
    return NV;
}

int main(void) {
    uint8_t dag[NV * NV] = {0};
    uint64_t indeg[NV] = {0};
    build_dag(dag, indeg);
    uint8_t emitted[NV] = {0};
    uint64_t order_checksum = 0;
    for (int step = 0; step < NV; ++step) {
        int pick = pick_ready(emitted, indeg);
        if (pick < NV) {
            emitted[pick] = 1;
            order_checksum += (uint64_t)(step + 1) * (uint64_t)(pick + 1);
            for (int dst = 0; dst < NV; ++dst) {
                if (dag[pick * NV + dst] == 1 && indeg[dst] > 0) {
                    indeg[dst] -= 1;
                }
            }
        }
    }
    printf("%" PRIu64 "\n", order_checksum);
    return 0;
}
