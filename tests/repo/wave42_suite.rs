use crate::four::proven;

#[test]
#[ignore = "requires RUCHY_LEAN"]
fn lean_proves_dead_branch_vacuously_via_literal_comparison_folding() {
    std::env::var_os("RUCHY_LEAN").expect("RUCHY_LEAN");
    proven(
        "\
def pick_safe (xs : Vec Int 4) : Int :=
  if 16 / 2 == 8 then
    xs[2]
  else
    xs[99]

def main : Int :=
  let v := [10, 20, 30, 40]
  pick_safe v
",
    );
}
