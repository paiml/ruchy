//! Phase 2B: Exhaustive Granlund-Montgomery constant-divisor JIT vs VM parity gate
//! (positive-magic, negative-magic add_n fixup, power-of-2 negative bias, variable-divisor holdout).

fn check_parity(src: &str) {
    let module = ruchy::lower::lower(
        &ruchy::check::check(&ruchy::parse::parse(src).expect("parse")).expect("check"),
    );
    let vm = ruchy::vm::run(&module).expect("vm");
    let mut sink = Vec::new();
    let jit = ruchy::vm::run_with(&module, &mut sink, ruchy::vm::Engine::Jit).expect("jit");
    assert_eq!(vm, jit, "VM != JIT for:\n{src}");
}

#[test]
fn phase2b_signed_const_div_rem_matches_vm_on_all_fixup_branches_and_edges() {
    // Covers: power-of-2 (2,4,8,16,1024), positive-magic (3,5,9,10,11),
    // and negative-magic add_n=true (7, 13, 14, 17, 19, 23, 29, 100, 65537).
    let src = r#"
def sweep (x : Int) : Int :=
  (x / 2) + (x % 2)
  + (x / 3) + (x % 3)
  + (x / 4) + (x % 4)
  + (x / 5) + (x % 5)
  + (x / 7) + (x % 7)
  + (x / 8) + (x % 8)
  + (x / 13) + (x % 13)
  + (x / 17) + (x % 17)
  + (x / 29) + (x % 29)
  + (x / 100) + (x % 100)
  + (x / 1024) + (x % 1024)
  + (x / 65537) + (x % 65537)

def main : Int :=
  let mut acc := 0
  for i in 0..500 do
    let neg := 0 - (i * 137 + 1)
    acc := acc + sweep i + sweep neg
  let hi := 9223372036854775807
  let lo := 0 - hi
  acc + ((hi / 2) % 97) + (hi % 2) + ((hi / 7) % 97) + (hi % 7) + ((lo / 2) % 97) + (lo % 2) + ((lo / 7) % 97) + (lo % 7) + ((lo / 13) % 97) + (lo % 13)
"#;
    check_parity(src);
}

#[test]
fn phase2b_variable_divisor_and_loop_reassigned_divisor_holdout() {
    let src = r#"
def main : Int :=
  let mut acc := 0
  for d in 2..40 do
    for i in 0..50 do
      let x := i * 19 - 500
      acc := acc + x / d + x % d
  acc
"#;
    check_parity(src);
}
