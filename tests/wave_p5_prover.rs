//! Wave v5.7.0 Pillar 5: Str length and byte-range [0..=255] Lean 4.15.0 proofs.

use ruchy::check::check;
use ruchy::ir::Module;
use ruchy::lower::lower;
use ruchy::oblige::{all, Status};
use ruchy::parse::parse;
use ruchy::vc::{file, goals, mark};
use std::process::Command;

fn module(src: &str) -> Module {
    let prog = parse(src).unwrap_or_else(|e| panic!("parse: {e}\n{src}"));
    let checked = check(&prog).unwrap_or_else(|e| panic!("check: {e}\n{src}"));
    lower(&checked)
}

fn run_lean_prove(m: &Module, lean: &str) -> Vec<ruchy::oblige::Obligation> {
    let mut obs = all(m, &[]);
    let text = file(m, &obs);
    let tmp = std::env::temp_dir().join(format!(
        "ruchy_wave_p5_{}_{}.lean",
        std::process::id(),
        m.fns.len()
    ));
    std::fs::write(&tmp, &text).expect("write lean");
    let out = Command::new(lean).arg(&tmp).output().expect("run lean");
    let _ = std::fs::remove_file(&tmp);
    let _ = out.status;
    mark(m, &mut obs, &String::from_utf8_lossy(&out.stdout)).expect("mark");
    obs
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
#[ignore = "needs RUCHY_LEAN=/path/to/lean-4.15.0"]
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
    let obs = run_lean_prove(&m, &lean);
    let proven = obs.iter().filter(|o| o.status == Status::Proven).count();
    assert_eq!(
        proven,
        obs.len(),
        "all Str index and byte-arithmetic sites must be proven by Lean 4.15.0 ({proven}/{}): {obs:#?}",
        obs.len()
    );
    assert!(obs.len() >= 6);

    // Falsification: out-of-bounds literal index MUST NOT be proven.
    let oob_src = r#"
def bad : Nat := "abc"[3]
def main : Nat := bad
"#;
    let m_oob = module(oob_src);
    let obs_oob = run_lean_prove(&m_oob, &lean);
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
