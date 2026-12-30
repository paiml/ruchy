fn main() {
    const N_NODES: usize = 32;
    const INF_DIST: u64 = 1_000_000_000;
    let mut adj = [INF_DIST; N_NODES * N_NODES];
    for u in 0..N_NODES {
        adj[u * N_NODES + u] = 0;
        for v in 0..N_NODES {
            if u != v && ((u * 7 + v * 11 + 3) % 5) == 0 {
                adj[u * N_NODES + v] = ((u * 13 + v * 17 + 5) % 29 + 1) as u64;
            }
        }
        let nxt = (u + 1) % N_NODES;
        adj[u * N_NODES + nxt] = (u % 7 + 2) as u64;
    }
    let mut dist = [INF_DIST; N_NODES];
    let mut visited = [false; N_NODES];
    dist[0] = 0;
    for _ in 0..N_NODES {
        let mut best_u = 0usize;
        let mut best_d = INF_DIST + 1;
        for u in 0..N_NODES {
            if !visited[u] && dist[u] < best_d {
                best_d = dist[u];
                best_u = u;
            }
        }
        visited[best_u] = true;
        for v in 0..N_NODES {
            let edge_w = adj[best_u * N_NODES + v];
            if edge_w < INF_DIST {
                let cand = dist[best_u] + edge_w;
                if cand < dist[v] {
                    dist[v] = cand;
                }
            }
        }
    }
    let sum_dist: u64 = dist.iter().sum();
    println!("{sum_dist}");
}
