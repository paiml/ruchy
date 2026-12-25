//! Wave 48+49+50 (v5.28.0) 75-Flagship-Sim 30x mega-milestone test suite:
//! - Direct WASM 23.0: `fill(n, vec)` marks prototype Vec as shared so mutating one row triggers COW
//! - Prover Power 22.0: Recursive `join_val` across nested `Val::Fields` and `Val::Variant` (Lean `--strict`)
//! - 75-Flagship-Sim Milestone: 5 new < 4 KiB zero-WASI Direct-WASM sims (4-way bit-exact)

use crate::four::{engines, proven};

#[test]
fn wave28_direct_wasm_fill_nested_vec_cow_isolation() {
    let src = "\
def main : Int :=
  let proto := [1, 2, 3]
  let mut mat := fill 3 proto
  let mut row0 := mat[0]
  row0[1] := 99
  mat[0] := row0
  -- mat[1][1] and proto[1] MUST remain 2 (COW isolation), while mat[0][1] == 99!
  mat[0][1] * 100 + mat[1][1] * 10 + proto[1]
";
    assert_eq!(engines(src), "9922");
}

#[test]
fn wave28_prover_recursive_nested_fields_in_variant_branch_join() {
    proven(
        "\
type Inner := { idx : Nat, xs : Vec Int 3 }
type Wrap := | Boxed Inner | EmptyWrap

def read_joined (flag : Bool) : Int :=
  let w : Wrap := if flag then
    Boxed { idx := 1, xs := [10, 20, 30] }
  else
    Boxed { idx := 2, xs := [40, 50, 60] }
  match w
  | Boxed inner => inner.xs[inner.idx]
  | EmptyWrap => 0

def main : Int := read_joined true
",
    );
}
