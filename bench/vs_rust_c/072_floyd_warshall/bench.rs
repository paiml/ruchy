fn main() {
    let verts = 20usize;
    let big = 10_000_000u64;
    let mut mat = vec![big; verts * verts];
    for i in 0..verts {
        mat[i * verts + i] = 0;
        let nxt = (i + 1) % verts;
        mat[i * verts + nxt] = (i % 5 + 3) as u64;
        for j in 0..verts {
            if i != j && ((i * 5 + j * 9 + 1) % 4) == 0 {
                mat[i * verts + j] = ((i * 11 + j * 7 + 2) % 23 + 2) as u64;
            }
        }
    }
    for k in 0..verts {
        for i in 0..verts {
            let dik = mat[i * verts + k];
            for j in 0..verts {
                let via = dik + mat[k * verts + j];
                if via < mat[i * verts + j] {
                    mat[i * verts + j] = via;
                }
            }
        }
    }
    let total_apsp: u64 = mat.iter().sum();
    println!("{total_apsp}");
}
