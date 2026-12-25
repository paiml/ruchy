//! Wave 42+43+44 (v5.26.0) 65-Flagship-Sim 30x mega-milestone test suite:
//! - Native x86-64 & ARM64 JIT zero-deopt Index(Agg), Get(Agg), and Payload(Agg)
//! - 65-Flagship-Sim Milestone: 5 new < 4 KiB zero-WASI Direct-WASM sims (4-way bit-exact)

use crate::four::engines;

#[test]
fn wave26_jit_nested_matrix_and_record_vec_end_to_end_parity() {
    let src = "\
type Grid := { rows : Vec (Vec Int 3) 3 }
type Packet := | EmptyPkt | GridPkt Grid

def sum_grid (p : Packet) : Int :=
  match p
  | GridPkt g =>
    let mut s := 0
    for i in 0..3 do
      let row := g.rows[i]
      for j in 0..3 do
        s := s + row[j]
    s
  | EmptyPkt => 0

def main : Int :=
  let g : Grid := { rows := [[1, 2, 3], [4, 5, 6], [7, 8, 9]] }
  sum_grid (GridPkt g)
";
    assert_eq!(engines(src), "45");
}
