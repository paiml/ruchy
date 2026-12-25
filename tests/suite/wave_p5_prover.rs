//! Wave v5.7.0 Pillar 5: Str length and byte-range [0..=255] Lean proofs.

use crate::four::marked;
use ruchy::check::check;
use ruchy::ir::Module;
use ruchy::lower::lower;
use ruchy::oblige::Status;
use ruchy::parse::parse;
use ruchy::vc::goals;

fn module(src: &str) -> Module {
    let prog = parse(src).unwrap_or_else(|e| panic!("parse: {e}\n{src}"));
    let checked = check(&prog).unwrap_or_else(|e| panic!("check: {e}\n{src}"));
    lower(&checked)
}

#[test]
fn str_literal_and_loop_index_emit_proveable_goals() {
    let src = r#"
def first_byte_plus_one (s : Str) : Nat :=
  if s.len > 0 then s[0] + 1 else 0

def literal_byte : Nat :=
  let s : Str := "hello"
  s[4] * 2

def main : Nat := first_byte_plus_one "ok" + literal_byte
"#;
    let m = module(src);
    let mut count = 0;
    for func in &m.fns {
        for g in goals(func) {
            if func.name != "main" {
                assert!(
                    g.lean.is_some(),
                    "goal in {} should have a Lean proof obligation: {g:?}",
                    func.name
                );
                count += 1;
            }
        }
    }
    assert!(count >= 4, "expected >= 4 goals, got {count}");
}

#[test]
#[ignore = "needs RUCHY_LEAN=/path/to/lean"]
fn lean_proves_str_bounds_and_byte_arithmetic_and_rejects_oob() {
    let lean = std::env::var("RUCHY_LEAN").expect("RUCHY_LEAN must be set");
    let safe_src = r#"
def first_byte_plus_one (s : Str) : Nat :=
  if s.len > 0 then s[0] + 1 else 0

def literal_byte : Nat :=
  let s : Str := "hello"
  s[4] * 2

def scan_str (s : Str) : Nat :=
  let mut acc : Nat := 0
  for i in 0..s.len do
    let b : Nat := s[i]
    let next : Nat := b + 1
    if next > acc then
      acc := next
    else
      acc := acc
  acc

def main : Nat := first_byte_plus_one "ok"
"#;
    let m = module(safe_src);
    let obs = marked(&m, &lean);
    let proven = obs.iter().filter(|o| o.status == Status::Proven).count();
    assert_eq!(
        proven,
        obs.len(),
        "all Str index and byte-arithmetic sites must be proven by Lean ({proven}/{}): {obs:#?}",
        obs.len()
    );
    assert!(obs.len() >= 6);

    // Falsification: out-of-bounds literal index MUST NOT be proven.
    let oob_src = r#"
def bad : Nat := "abc"[3]
def main : Nat := bad
"#;
    let m_oob = module(oob_src);
    let obs_oob = marked(&m_oob, &lean);
    let oob_proven = obs_oob
        .iter()
        .filter(|o| o.status == Status::Proven)
        .count();
    assert!(
        oob_proven < obs_oob.len(),
        "out-of-bounds Str index must fail Lean proof ({oob_proven}/{})",
        obs_oob.len()
    );
}
