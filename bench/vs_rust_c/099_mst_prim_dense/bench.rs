fn main() {
    const N_VERTS: usize = 24;
    const BIG_W: u64 = 1_000_000;
    let mut weight = [0u64; N_VERTS * N_VERTS];
    for a in 0..N_VERTS {
        for b in (a + 1)..N_VERTS {
            let w = ((a * 19 + b * 23 + a * b * 7 + 11) % 89 + 3) as u64;
            weight[a * N_VERTS + b] = w;
            weight[b * N_VERTS + a] = w;
        }
    }
    let mut in_tree = [false; N_VERTS];
    let mut min_edge = [BIG_W; N_VERTS];
    min_edge[0] = 0;
    let mut mst_cost = 0u64;
    for _ in 0..N_VERTS {
        let mut best_v = 0usize;
        let mut best_w = BIG_W + 1;
        for v in 0..N_VERTS {
            if !in_tree[v] && min_edge[v] < best_w {
                best_w = min_edge[v];
                best_v = v;
            }
        }
        in_tree[best_v] = true;
        mst_cost += best_w;
        for nb in 0..N_VERTS {
            if !in_tree[nb] {
                let e_w = weight[best_v * N_VERTS + nb];
                if e_w < min_edge[nb] {
                    min_edge[nb] = e_w;
                }
            }
        }
    }
    println!("{}", mst_cost);
}
