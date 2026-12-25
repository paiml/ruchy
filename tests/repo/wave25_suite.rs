//! Wave 39+40+41 (v5.25.0) 60-Flagship-Sim 30x mega-milestone test suite:
//! - Native x86-64 & ARM64 JIT Ins::Move on Value::Variant (zero-deopt refcount increment)
//! - Prover Power 21.0: Exact linear `k * (x / k)` bounds for constant divisors (binary search midpoint & stride proofs in Lean)
//! - 60-Flagship-Sim Milestone: 5 new < 4 KiB zero-WASI Direct-WASM sims (4-way bit-exact)

use crate::four::{engines, proven};

#[test]
fn wave25_jit_move_variant_aliasing_parity() {
    let src = "\
type Step := | Stay Int | Jump Int Int

def eval_steps (n : Int) : Int :=
  let mut acc := 0
  for i in 0..n do
    let s := if i % 2 == 0 then Stay i else Jump i (i * 2)
    let alias1 := s
    let alias2 := alias1
    let v := match alias2
      | Stay a => a
      | Jump a b => a + b
    acc := acc + v
  acc

def main : Int := eval_steps 10
";
    assert_eq!(engines(src), "95");
}

#[test]
fn wave25_prover_binary_search_midpoint_proven_by_lean() {
    proven(
        "\
def midpoint_read (v : Vec Int 8) (lo : Nat) (hi : Nat) : Int :=
  if lo < hi && hi <= 8 then
    let mid : Nat := lo + (hi - lo) / 2
    -- With Prover Power 21.0 (2 * q <= hi - lo), Lean omega proves mid < hi <= 8!
    v[mid]
  else
    0

def main : Int := midpoint_read [10, 20, 30, 40, 50, 60, 70, 80] 2 7
",
    );
}
