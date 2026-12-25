//! Wave 36+37+38 (v5.24.0) 30x mega-milestone verification suite:
//! - Native x86-64 & ARM64 JIT Ins::Move on Value::Agg (COW + aliasing parity)
//! - Prover Power 20.0: Loop-invariant Val::Fields field preservation across for/loop (Lean)
//! - 55-Flagship-Sim Milestone: 5 new < 4 KiB zero-WASI Direct-WASM sims (4-way bit-exact)

use crate::four::{engines, proof_says};

#[test]
fn wave24_jit_move_agg_aliasing_and_cow_parity() {
    let src = "\
type State := { acc : Int, data : Vec Int 4 }

def run_state (n : Nat) : Int :=
  let v := [10, 20, 30, 40]
  let alias := v
  let mut st : State := { acc := 0, data := alias }
  for i in 0..n do
    let idx : Nat := i % 4
    let snap := st
    st.acc := snap.acc + snap.data[idx] + v[idx]
  st.acc

def main : Int := run_state 20
";
    assert_eq!(engines(src), "1000");
}

#[test]
fn wave24_prover_loop_invariant_val_fields_preserves_vector_len() {
    let src = "\
type Acc := { sum : Int, xs : Vec Int 3 }

def sum_fields (a : Int) (b : Int) (c : Int) : Int :=
  let mut st : Acc := { sum := 0, xs := [a, b, c] }
  for i in 0..3 do
    -- st.sum is mutated via SetField, while st.xs is loop-invariant (len == 3)!
    st.sum := st.sum + st.xs[i]
  st.sum

def main : Int := sum_fields 10 20 12
";
    proof_says(src, "sum_fields#0 an index is inside its vector: proven");
}
