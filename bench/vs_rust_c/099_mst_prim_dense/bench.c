#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>

enum { N_VERTS = 24 };

static void build_graph(uint64_t weight[N_VERTS * N_VERTS]) {
    for (int a = 0; a < N_VERTS; ++a) {
        for (int b = a + 1; b < N_VERTS; ++b) {
            uint64_t w = (uint64_t)(((a * 19 + b * 23 + a * b * 7 + 11) % 89) + 3);
            weight[a * N_VERTS + b] = w;
            weight[b * N_VERTS + a] = w;
        }
    }
}

static int pick_min_vertex(const uint8_t in_tree[N_VERTS], const uint64_t min_edge[N_VERTS],
                           uint64_t big_w) {
    int best_v = 0;
    uint64_t best_w = big_w + 1;
    for (int v = 0; v < N_VERTS; ++v) {
        if (!in_tree[v] && min_edge[v] < best_w) {
            best_w = min_edge[v];
            best_v = v;
        }
    }
    return best_v;
}

int main(void) {
    const uint64_t big_w = 1000000u;
    uint64_t weight[N_VERTS * N_VERTS] = {0};
    build_graph(weight);
    uint8_t in_tree[N_VERTS] = {0};
    uint64_t min_edge[N_VERTS];
    for (int v = 0; v < N_VERTS; ++v) min_edge[v] = big_w;
    min_edge[0] = 0;
    uint64_t mst_cost = 0;
    for (int step = 0; step < N_VERTS; ++step) {
        int best_v = pick_min_vertex(in_tree, min_edge, big_w);
        in_tree[best_v] = 1;
        mst_cost += min_edge[best_v];
        for (int nb = 0; nb < N_VERTS; ++nb) {
            if (!in_tree[nb] && weight[best_v * N_VERTS + nb] < min_edge[nb]) {
                min_edge[nb] = weight[best_v * N_VERTS + nb];
            }
        }
    }
    printf("%" PRIu64 "\n", mst_cost);
    return 0;
}
