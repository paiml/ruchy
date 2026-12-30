fn qround(s: &mut [u32; 16], ia: usize, ib: usize, ic: usize, id: usize) {
    let mut va = s[ia];
    let mut vb = s[ib];
    let mut vc = s[ic];
    let mut vd = s[id];
    va = va.wrapping_add(vb);
    vd = (vd ^ va).rotate_left(16);
    vc = vc.wrapping_add(vd);
    vb = (vb ^ vc).rotate_left(12);
    va = va.wrapping_add(vb);
    vd = (vd ^ va).rotate_left(8);
    vc = vc.wrapping_add(vd);
    vb = (vb ^ vc).rotate_left(7);
    s[ia] = va;
    s[ib] = vb;
    s[ic] = vc;
    s[id] = vd;
}

fn main() {
    let mut init = [0u32; 16];
    init[0] = 0x61707865;
    init[1] = 0x3320646e;
    init[2] = 0x79622d32;
    init[3] = 0x6b206574;
    for k in 4..16usize {
        init[k] = ((k as u64).wrapping_mul(1664525).wrapping_add(1013904223)) as u32;
    }
    let mut state = init;
    for _ in 0..10 {
        qround(&mut state, 0, 4, 8, 12);
        qround(&mut state, 1, 5, 9, 13);
        qround(&mut state, 2, 6, 10, 14);
        qround(&mut state, 3, 7, 11, 15);
        qround(&mut state, 0, 5, 10, 15);
        qround(&mut state, 1, 6, 11, 12);
        qround(&mut state, 2, 7, 8, 13);
        qround(&mut state, 3, 4, 9, 14);
    }
    let mut digest = 0u32;
    for k in 0..16usize {
        let word = state[k].wrapping_add(init[k]);
        digest ^= word;
    }
    println!("{}", digest);
}
