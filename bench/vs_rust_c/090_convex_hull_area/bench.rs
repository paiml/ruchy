const N_PTS: usize = 24;

fn cross2d(ox: f64, oy: f64, ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    (ax - ox) * (by - oy) - (ay - oy) * (bx - ox)
}

fn sort_points(px: &mut [f64; N_PTS], py: &mut [f64; N_PTS]) {
    for i in 0..N_PTS {
        for j in (i + 1)..N_PTS {
            if px[j] < px[i] || (px[j] == px[i] && py[j] < py[i]) {
                px.swap(i, j);
                py.swap(i, j);
            }
        }
    }
}

fn push_hull_point(
    hx: &mut [f64; N_PTS * 2],
    hy: &mut [f64; N_PTS * 2],
    h_len: &mut usize,
    min_len: usize,
    x: f64,
    y: f64,
) {
    while *h_len >= min_len
        && cross2d(hx[*h_len - 2], hy[*h_len - 2], hx[*h_len - 1], hy[*h_len - 1], x, y) <= 0.0
    {
        *h_len -= 1;
    }
    hx[*h_len] = x;
    hy[*h_len] = y;
    *h_len += 1;
}

fn main() {
    let mut px = [0.0f64; N_PTS];
    let mut py = [0.0f64; N_PTS];
    for i in 0..N_PTS {
        px[i] = ((i * 29 + 7) % 83) as f64;
        py[i] = ((i * 43 + 13) % 79) as f64;
    }
    sort_points(&mut px, &mut py);
    let mut hx = [0.0f64; N_PTS * 2];
    let mut hy = [0.0f64; N_PTS * 2];
    let mut h_len = 0usize;
    for i in 0..N_PTS {
        push_hull_point(&mut hx, &mut hy, &mut h_len, 2, px[i], py[i]);
    }
    let lower_sz = h_len + 1;
    for rev in 1..N_PTS {
        let idx = (N_PTS - 1) - rev;
        push_hull_point(&mut hx, &mut hy, &mut h_len, lower_sz, px[idx], py[idx]);
    }
    let hull_verts = if h_len > 1 { h_len - 1 } else { h_len };
    let mut area2 = 0.0f64;
    for i in 0..hull_verts {
        let nxt = if i + 1 < hull_verts { i + 1 } else { 0 };
        area2 += hx[i] * hy[nxt] - hx[nxt] * hy[i];
    }
    println!("{:.1}", area2.abs().round_ties_even());
}
