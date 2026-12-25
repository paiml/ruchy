use crate::four::proven;

#[test]
#[ignore = "requires RUCHY_LEAN"]
fn lean_proves_symbolic_self_cancel_and_reflexive_dead_branch() {
    std::env::var_os("RUCHY_LEAN").expect("RUCHY_LEAN");
    proven(
        "\
def self_safe (xs : Vec Int 4) (x : Nat) : Int :=
  let zero := x - x
  if x != x then
    xs[99]
  else
    xs[zero]

def main : Int :=
  let v := [10, 20, 30, 40]
  self_safe v 7
",
    );
}
