//! Wave 48 (v5.48.0) Mega-Milestone:
//! 1. 180-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM known-length `Op::Len` constant folding (`List`, `zeros`, `fill`, `Move`, `SetIndex`).
//! 3. Prover Power 33.0: exact symbolic `x / 1 == x`, `x % 1 == 0`, `0 / y == 0`, `0 % y == 0` in `vc::divided`.

use crate::four::{direct, in_wasmtime, proven};

#[test]
fn wave48_direct_wasm_folded_vec_len_prunes_dead_branch() {
    let big_dead = r#"def main : Int :=
  let v := [10, 20, 30, 40, 50]
  if v.len == 5 then 77 else
    let mut s := 0
    for i in 0..40 do
      s := s + i * 5 + 3
    s
"#;
    let small_dead = r#"def main : Int :=
  let v := [10, 20, 30, 40, 50]
  if v.len == 5 then 77 else 0
"#;
    let b_big = direct(big_dead);
    let b_small = direct(small_dead);
    assert!(
        b_big.len() < b_small.len() + 32,
        "expected folded v.len to prune dead loop: big={} vs small={}",
        b_big.len(),
        b_small.len()
    );
    if let Some(out) = in_wasmtime(&b_big) {
        assert_eq!(out, "77");
    }
}

#[test]
fn wave48_prover_power_33_div_rem_identities() {
    let src = r#"def pick (v : Vec Int 4) (i : Fin 4) : Int :=
  let j := nat i
  let q := j / 1
  let r := j % 1
  let z := 0 / (j + 1)
  if r == z then v[q] else v[z]

def main : Int := 0
"#;
    proven(src);
}
