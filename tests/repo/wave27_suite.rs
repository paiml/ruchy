//! Wave 45+46+47 (v5.27.0) 70-Flagship-Sim 30x mega-milestone test suite:
//! - Native x86-64 & ARM64 JIT zero-deopt Prim::Fin and Prim::Sum (Vec f64)
//! - 70-Flagship-Sim Milestone: 5 new < 4 KiB zero-WASI Direct-WASM sims (4-way bit-exact)

use crate::four::engines;

#[test]
fn wave27_jit_prim_fin_and_prim_sum_parity() {
    let src = "\
def score (v : Vec f64 5) : f64 :=
  let mut acc := 0.0
  for i in 0..5 do
    let idx := fin v i
    acc := acc + v[idx]
  acc + sum v

def main : f64 := score [1.25, 2.5, -0.75, 4.0, 3.0]
";
    assert_eq!(engines(src), "20.0");
}
