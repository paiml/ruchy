fn main() {
    let n_nodes = 32usize;
    let inf_dist = 1_000_000_000u64;
    let mut adj = vec![inf_dist; n_nodes * n_nodes];
    for u in 0..n_nodes {
        adj[u * n_nodes + u] = 0;
        for v in 0..n_nodes {
            if u != v && ((u * 7 + v * 11 + 3) % 5) == 0 {
                adj[u * n_nodes + v] = ((u * 13 + v * 17 + 5) % 29 + 1) as u64;
            }
        }
        let nxt = (u + 1) % n_nodes;
        adj[u * n_nodes + nxt] = (u % 7 + 2) as u64;
    }
    let mut dist = vec![inf_dist; n_nodes];
    let mut visited = vec![false; n_nodes];
    dist[0] = 0;
    for _ in 0..n_nodes {
        let mut best_u = 0usize;
        let mut best_d = inf_dist + 1;
        for u in 0..n_nodes {
            if !visited[u] && dist[u] < best_d {
                best_d = dist[u];
                best_u = u;
            }
        }
        visited[best_u] = true;
        for v in 0..n_nodes {
            let edge_w = adj[best_u * n_nodes + v];
            if edge_w < inf_dist {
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
