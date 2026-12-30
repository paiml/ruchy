const NV: usize = 24;

fn build_dag(dag: &mut [u8; NV * NV], indeg: &mut [u64; NV]) {
    for u in 0..NV {
        for v in (u + 1)..NV {
            let u_perm = (u * 7 + 5) % NV;
            let v_perm = (v * 7 + 5) % NV;
            if ((u * 5 + v * 11 + 1) % 4) == 0 && dag[u_perm * NV + v_perm] == 0 {
                dag[u_perm * NV + v_perm] = 1;
                indeg[v_perm] += 1;
            }
        }
    }
}

fn pick_ready(emitted: &[bool; NV], indeg: &[u64; NV]) -> usize {
    for cand in 0..NV {
        if !emitted[cand] && indeg[cand] == 0 {
            return cand;
        }
    }
    NV
}

fn main() {
    let mut dag = [0u8; NV * NV];
    let mut indeg = [0u64; NV];
    build_dag(&mut dag, &mut indeg);
    let mut emitted = [false; NV];
    let mut order_checksum = 0u64;
    for step in 0..NV {
        let pick = pick_ready(&emitted, &indeg);
        if pick < NV {
            emitted[pick] = true;
            order_checksum += (step as u64 + 1) * (pick as u64 + 1);
            for dst in 0..NV {
                if dag[pick * NV + dst] == 1 && indeg[dst] > 0 {
                    indeg[dst] -= 1;
                }
            }
        }
    }
    println!("{}", order_checksum);
}
