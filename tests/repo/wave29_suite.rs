//! Wave 51+52+53 (v5.29.0) 80-Flagship-Sim 30x mega-milestone test suite:
//! - Native x86-64 & ARM64 JIT zero-deopt Index/Get/Payload on Value::Variant
//! - 80-Flagship-Sim Milestone: 5 new < 4 KiB zero-WASI Direct-WASM sims (4-way bit-exact)

use crate::four::engines;

#[test]
fn wave29_jit_vec_of_variants_end_to_end_parity() {
    let src = "\
type Cell := | Dead | Alive Int

def score_cells (cells : Vec Cell 4) : Int :=
  let mut s := 0
  for i in 0..4 do
    let c := cells[i]
    let v := match c
      | Alive x => x
      | Dead => 0
    s := s + v
  s

def main : Int :=
  score_cells [Alive 10, Dead, Alive 25, Alive 7]
";
    assert_eq!(engines(src), "42");
}
