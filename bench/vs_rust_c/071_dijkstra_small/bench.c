#include <stdint.h>
#include <stdio.h>

int main(void) {
    enum { N_NODES = 32 };
    const uint64_t inf_dist = 1000000000ULL;
    uint64_t adj[N_NODES * N_NODES];
    for (int i = 0; i < N_NODES * N_NODES; ++i) adj[i] = inf_dist;
    for (int u = 0; u < N_NODES; ++u) {
        adj[u * N_NODES + u] = 0;
        for (int v = 0; v < N_NODES; ++v) {
            if (u != v && ((u * 7 + v * 11 + 3) % 5) == 0) {
                adj[u * N_NODES + v] = (uint64_t)((u * 13 + v * 17 + 5) % 29 + 1);
            }
        }
        int nxt = (u + 1) % N_NODES;
        adj[u * N_NODES + nxt] = (uint64_t)(u % 7 + 2);
    }
    uint64_t dist[N_NODES];
    int visited[N_NODES];
    for (int u = 0; u < N_NODES; ++u) {
        dist[u] = inf_dist;
        visited[u] = 0;
    }
    dist[0] = 0;
    for (int iter = 0; iter < N_NODES; ++iter) {
        int best_u = 0;
        uint64_t best_d = inf_dist + 1;
        for (int u = 0; u < N_NODES; ++u) {
            if (!visited[u] && dist[u] < best_d) {
                best_d = dist[u];
                best_u = u;
            }
        }
        visited[best_u] = 1;
        for (int v = 0; v < N_NODES; ++v) {
            uint64_t edge_w = adj[best_u * N_NODES + v];
            if (edge_w < inf_dist) {
                uint64_t cand = dist[best_u] + edge_w;
                if (cand < dist[v]) {
                    dist[v] = cand;
                }
            }
        }
    }
    uint64_t sum_dist = 0;
    for (int u = 0; u < N_NODES; ++u) sum_dist += dist[u];
    printf("%llu\n", (unsigned long long)sum_dist);
    return 0;
}
