//! On-demand Direct-WASM 1.0 helper functions for deterministic PRNG (`threefry`)
//! and zero-`libm`, zero-FMA IEEE-754 math (`exp_f64`, `ln_f64`).

use super::{sleb, uleb, F64, FAULT_MEMORY, G_FAULT, G_HEAP, I32, I64, MAX_MEM_BYTES};

fn lget(c: &mut Vec<u8>, idx: u32) {
    c.push(0x20);
    uleb(c, u64::from(idx));
}
fn lset(c: &mut Vec<u8>, idx: u32) {
    c.push(0x21);
    uleb(c, u64::from(idx));
}
fn ltee(c: &mut Vec<u8>, idx: u32) {
    c.push(0x22);
    uleb(c, u64::from(idx));
}
fn i32c(c: &mut Vec<u8>, v: i32) {
    c.push(0x41);
    sleb(c, i64::from(v));
}
fn i64c(c: &mut Vec<u8>, v: i64) {
    c.push(0x42);
    sleb(c, v);
}
fn f64c(c: &mut Vec<u8>, v: f64) {
    c.push(0x44);
    c.extend_from_slice(&v.to_le_bytes());
}

/// Pure WASM 1.0 Threefry-4x64-20 helper: `(key_ptr: i32, ctr_ptr: i32) -> out_ptr: i32`.
/// Bit-identical to `aprender-rand 0.81.0` (`Threefry4x64`) and Salmon et al. SC'11 KATs.
pub(super) fn build_threefry_helper_body() -> Vec<u8> {
    let mut c = Vec::new();
    let (ks0, ks1, ks2, ks3, ks4) = (2u32, 3, 4, 5, 6);
    let (x0, x1, x2, x3) = (7u32, 8, 9, 10);
    let out_ptr = 11u32;

    // Allocate 40 bytes from __ruchy_heap
    c.push(0x23);
    uleb(&mut c, u64::from(G_HEAP));
    ltee(&mut c, out_ptr);
    i32c(&mut c, 40);
    c.push(0x6a);
    // Check OOM
    lget(&mut c, out_ptr);
    i32c(&mut c, 40);
    c.push(0x6a);
    i32c(&mut c, MAX_MEM_BYTES);
    c.push(0x4b);
    c.extend_from_slice(&[0x04, 0x40]);
    i32c(&mut c, FAULT_MEMORY);
    c.push(0x24);
    uleb(&mut c, u64::from(G_FAULT));
    i32c(&mut c, 0);
    c.push(0x0f);
    c.push(0x0b);
    c.push(0x24);
    uleb(&mut c, u64::from(G_HEAP));
    // Grow memory if needed
    c.push(0x23);
    uleb(&mut c, u64::from(G_HEAP));
    c.extend_from_slice(&[0x3f, 0x00]);
    i32c(&mut c, 16);
    c.push(0x74);
    c.push(0x4b);
    c.extend_from_slice(&[0x04, 0x40]);
    i32c(&mut c, 1);
    c.extend_from_slice(&[0x40, 0x00]);
    i32c(&mut c, -1);
    c.push(0x46); // i32.eq: the host gives no more
    c.extend_from_slice(&[0x04, 0x40]);
    i32c(&mut c, FAULT_MEMORY);
    c.push(0x24);
    uleb(&mut c, u64::from(G_FAULT));
    i32c(&mut c, 0);
    c.extend_from_slice(&[0x0f, 0x0b]);
    c.push(0x0b);

    for (i, dst) in [ks0, ks1, ks2, ks3].iter().enumerate() {
        lget(&mut c, 0);
        c.extend_from_slice(&[0x29, 0x03, (8 + i * 8) as u8]);
        lset(&mut c, *dst);
    }
    i64c(&mut c, 0x1BD1_1BDA_A9FC_1A22u64 as i64);
    for k in [ks0, ks1, ks2, ks3] {
        lget(&mut c, k);
        c.push(0x85);
    }
    lset(&mut c, ks4);

    let xs = [x0, x1, x2, x3];
    let ks = [ks0, ks1, ks2, ks3, ks4];
    for i in 0..4 {
        lget(&mut c, 1);
        c.extend_from_slice(&[0x29, 0x03, (8 + i * 8) as u8]);
        lget(&mut c, ks[i]);
        c.push(0x7c);
        lset(&mut c, xs[i]);
    }

    const ROT: [[i64; 2]; 8] = [
        [14, 16],
        [52, 57],
        [23, 40],
        [5, 37],
        [25, 33],
        [46, 12],
        [58, 22],
        [32, 32],
    ];
    for r in 0..20usize {
        let rot = ROT[r & 7];
        let (a0, b0, a1, b1) = if r % 2 == 0 {
            (x0, x1, x2, x3)
        } else {
            (x0, x3, x2, x1)
        };
        lget(&mut c, a0);
        lget(&mut c, b0);
        c.push(0x7c);
        lset(&mut c, a0);
        lget(&mut c, b0);
        i64c(&mut c, rot[0]);
        c.push(0x89);
        lget(&mut c, a0);
        c.push(0x85);
        lset(&mut c, b0);

        lget(&mut c, a1);
        lget(&mut c, b1);
        c.push(0x7c);
        lset(&mut c, a1);
        lget(&mut c, b1);
        i64c(&mut c, rot[1]);
        c.push(0x89);
        lget(&mut c, a1);
        c.push(0x85);
        lset(&mut c, b1);

        if (r + 1) % 4 == 0 {
            let s = (r + 1) / 4;
            for i in 0..4 {
                lget(&mut c, xs[i]);
                lget(&mut c, ks[(s + i) % 5]);
                c.push(0x7c);
                if i == 3 {
                    i64c(&mut c, s as i64);
                    c.push(0x7c);
                }
                lset(&mut c, xs[i]);
            }
        }
    }

    lget(&mut c, out_ptr);
    i32c(&mut c, 4);
    c.extend_from_slice(&[0x36, 0x02, 0x00]);
    lget(&mut c, out_ptr);
    i32c(&mut c, 0);
    c.extend_from_slice(&[0x36, 0x02, 0x04]);
    for (i, &xi) in xs.iter().enumerate() {
        lget(&mut c, out_ptr);
        lget(&mut c, xi);
        c.extend_from_slice(&[0x37, 0x03, (8 + i * 8) as u8]);
    }
    lget(&mut c, out_ptr);
    c.push(0x0b);

    let mut out = Vec::new();
    uleb(&mut out, 2);
    uleb(&mut out, 9);
    out.push(I64);
    uleb(&mut out, 1);
    out.push(I32);
    out.extend_from_slice(&c);
    out
}

/// Pure WASM 1.0 no-FMA `exp_f64(x: f64) -> f64` bit-identical to `src/det_math.rs::exp_f64`.
pub(super) fn build_exp_f64_helper_body() -> Vec<u8> {
    let mut c = Vec::new();
    let (x, kf, r, p, k) = (0u32, 1, 2, 3, 4);

    lget(&mut c, x);
    lget(&mut c, x);
    c.push(0x62);
    c.extend_from_slice(&[0x04, 0x40]);
    f64c(&mut c, f64::from_bits(0x7ff8_0000_0000_0000));
    c.push(0x0f);
    c.push(0x0b);

    lget(&mut c, x);
    f64c(&mut c, 709.782_712_893_384);
    c.push(0x64);
    c.extend_from_slice(&[0x04, 0x40]);
    f64c(&mut c, f64::INFINITY);
    c.push(0x0f);
    c.push(0x0b);

    lget(&mut c, x);
    f64c(&mut c, -745.133_219_101_941_2);
    c.push(0x63);
    c.extend_from_slice(&[0x04, 0x40]);
    f64c(&mut c, 0.0);
    c.push(0x0f);
    c.push(0x0b);

    lget(&mut c, x);
    f64c(&mut c, std::f64::consts::LOG2_E);
    c.push(0xa2);
    f64c(&mut c, 0.5);
    c.push(0xa0);
    c.push(0x9c);
    ltee(&mut c, kf);
    c.push(0xb0);
    lset(&mut c, k);

    lget(&mut c, x);
    lget(&mut c, kf);
    f64c(&mut c, 0.693_147_180_369_123_8);
    c.push(0xa2);
    c.push(0xa1);
    lget(&mut c, kf);
    f64c(&mut c, 1.908_214_929_270_587_7e-10);
    c.push(0xa2);
    c.push(0xa1);
    lset(&mut c, r);

    f64c(&mut c, 1.0 / 39_916_800.0);
    lset(&mut c, p);
    for coeff in [
        1.0 / 3_628_800.0,
        1.0 / 362_880.0,
        1.0 / 40_320.0,
        1.0 / 5_040.0,
        1.0 / 720.0,
        1.0 / 120.0,
        1.0 / 24.0,
        1.0 / 6.0,
        0.5,
        1.0,
        1.0,
    ] {
        lget(&mut c, p);
        lget(&mut c, r);
        c.push(0xa2);
        f64c(&mut c, coeff);
        c.push(0xa0);
        lset(&mut c, p);
    }

    lget(&mut c, k);
    i64c(&mut c, -1022);
    c.push(0x59);
    c.extend_from_slice(&[0x04, F64]);
    lget(&mut c, p);
    lget(&mut c, k);
    i64c(&mut c, 1023);
    c.push(0x7c);
    i64c(&mut c, 52);
    c.push(0x86);
    c.push(0xbf);
    c.push(0xa2);
    c.push(0x05);
    lget(&mut c, p);
    lget(&mut c, k);
    i64c(&mut c, 1023 + 54);
    c.push(0x7c);
    i64c(&mut c, 52);
    c.push(0x86);
    c.push(0xbf);
    c.push(0xa2);
    f64c(&mut c, f64::from_bits(((1023 - 54) as u64) << 52));
    c.push(0xa2);
    c.push(0x0b);
    c.push(0x0b);

    let mut out = Vec::new();
    uleb(&mut out, 2);
    uleb(&mut out, 3);
    out.push(F64);
    uleb(&mut out, 1);
    out.push(I64);
    out.extend_from_slice(&c);
    out
}

/// Pure WASM 1.0 no-FMA `ln_f64(x: f64) -> f64` bit-identical to `src/det_math.rs::ln_f64`.
pub(super) fn build_ln_f64_helper_body() -> Vec<u8> {
    let mut c = Vec::new();
    let (x, m, t, t2, s, ef, e, bits) = (0u32, 1, 2, 3, 4, 5, 6, 7);

    lget(&mut c, x);
    lget(&mut c, x);
    c.push(0x62);
    lget(&mut c, x);
    f64c(&mut c, 0.0);
    c.push(0x63);
    c.push(0x72);
    c.extend_from_slice(&[0x04, 0x40]);
    f64c(&mut c, f64::from_bits(0x7ff8_0000_0000_0000));
    c.push(0x0f);
    c.push(0x0b);

    lget(&mut c, x);
    f64c(&mut c, 0.0);
    c.push(0x61);
    c.extend_from_slice(&[0x04, 0x40]);
    f64c(&mut c, f64::NEG_INFINITY);
    c.push(0x0f);
    c.push(0x0b);

    lget(&mut c, x);
    f64c(&mut c, f64::INFINITY);
    c.push(0x61);
    c.extend_from_slice(&[0x04, 0x40]);
    f64c(&mut c, f64::INFINITY);
    c.push(0x0f);
    c.push(0x0b);

    i64c(&mut c, 0);
    lset(&mut c, e);
    lget(&mut c, x);
    c.push(0xbd);
    ltee(&mut c, bits);
    i64c(&mut c, 52);
    c.push(0x88);
    c.push(0x50);
    c.extend_from_slice(&[0x04, 0x40]);
    lget(&mut c, x);
    f64c(&mut c, f64::from_bits((1023 + 54) << 52));
    c.push(0xa2);
    ltee(&mut c, x);
    c.push(0xbd);
    lset(&mut c, bits);
    i64c(&mut c, -54);
    lset(&mut c, e);
    c.push(0x0b);

    lget(&mut c, e);
    lget(&mut c, bits);
    i64c(&mut c, 52);
    c.push(0x88);
    i64c(&mut c, 0x7ff);
    c.push(0x83);
    i64c(&mut c, 1023);
    c.push(0x7d);
    c.push(0x7c);
    lset(&mut c, e);

    lget(&mut c, bits);
    i64c(&mut c, 0x000f_ffff_ffff_ffff);
    c.push(0x83);
    i64c(&mut c, 0x3ff0_0000_0000_0000);
    c.push(0x84);
    c.push(0xbf);
    ltee(&mut c, m);
    f64c(&mut c, std::f64::consts::SQRT_2);
    c.push(0x64);
    c.extend_from_slice(&[0x04, 0x40]);
    lget(&mut c, m);
    f64c(&mut c, 0.5);
    c.push(0xa2);
    lset(&mut c, m);
    lget(&mut c, e);
    i64c(&mut c, 1);
    c.push(0x7c);
    lset(&mut c, e);
    c.push(0x0b);

    lget(&mut c, m);
    f64c(&mut c, 1.0);
    c.push(0xa1);
    lget(&mut c, m);
    f64c(&mut c, 1.0);
    c.push(0xa0);
    c.push(0xa3);
    ltee(&mut c, t);
    lget(&mut c, t);
    c.push(0xa2);
    lset(&mut c, t2);

    f64c(&mut c, 1.0 / 15.0);
    lset(&mut c, s);
    for coeff in [
        1.0 / 13.0,
        1.0 / 11.0,
        1.0 / 9.0,
        1.0 / 7.0,
        1.0 / 5.0,
        1.0 / 3.0,
        1.0,
    ] {
        lget(&mut c, s);
        lget(&mut c, t2);
        c.push(0xa2);
        f64c(&mut c, coeff);
        c.push(0xa0);
        lset(&mut c, s);
    }

    lget(&mut c, e);
    c.push(0xb9);
    ltee(&mut c, ef);
    f64c(&mut c, 0.693_147_180_369_123_8);
    c.push(0xa2);
    lget(&mut c, ef);
    f64c(&mut c, 1.908_214_929_270_587_7e-10);
    c.push(0xa2);
    f64c(&mut c, 2.0);
    lget(&mut c, t);
    c.push(0xa2);
    lget(&mut c, s);
    c.push(0xa2);
    c.push(0xa0);
    c.push(0xa0);
    c.push(0x0b);

    let mut out = Vec::new();
    uleb(&mut out, 2);
    uleb(&mut out, 5);
    out.push(F64);
    uleb(&mut out, 2);
    out.push(I64);
    out.extend_from_slice(&c);
    out
}

/// Pure WASM 1.0 helper `(ptr: i32) -> i32`: converts a freshly allocated
/// 4-element `Vec Nat 4` at `ptr` in-place into `Vec f64 4` uniform in `[0, 1)`
/// via `((w >> 11) as f64) * 2^-53`. Bit-exact with `threefry_f64` across VM/JIT/Rust.
pub(super) fn build_u64x4_to_f64x4_helper_body() -> Vec<u8> {
    const SCALE: f64 = 1.0 / 9_007_199_254_740_992.0;
    let mut c = Vec::new();
    for off in [8u8, 16, 24, 32] {
        lget(&mut c, 0);
        lget(&mut c, 0);
        c.extend_from_slice(&[0x29, 0x03, off]); // i64.load align=3 offset=off
        i64c(&mut c, 11);
        c.push(0x88); // i64.shr_u
        c.push(0xba); // f64.convert_i64_u
        f64c(&mut c, SCALE);
        c.push(0xa2); // f64.mul
        c.extend_from_slice(&[0x39, 0x03, off]); // f64.store align=3 offset=off
    }
    lget(&mut c, 0);
    c.push(0x0b);
    let mut out = Vec::new();
    uleb(&mut out, 0);
    out.extend_from_slice(&c);
    out
}
