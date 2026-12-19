//! Wave 4 Pillar 3: Lean 4.15.0 proofs for symbolic `Nat` modulo ring-buffer
//! indexing (`buf[i % buf.len]`) and `Nat` division bounds (`0 <= x / y <= x`).

use ruchy::check::check;
use ruchy::ir::Module;
use ruchy::lower::lower;
use ruchy::oblige::{all, Status};
use ruchy::parse::parse;
use ruchy::vc::{file, mark};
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
        "ruchy_w4p3_{}_{}.lean",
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
#[ignore = "needs RUCHY_LEAN=/path/to/lean-4.15.0"]
fn lean_proves_dynamic_ring_buffer_modulo_indexing() {
    let lean = std::env::var("RUCHY_LEAN").expect("RUCHY_LEAN must be set");
    let src = r#"
def ring_get (buf : Vec f64 ?) (i : Nat) : f64 :=
  if buf.len > 0 then
    let idx : Nat := i % buf.len
    buf[idx]
  else
    0.0

def main : f64 := ring_get [10.0, 20.0, 30.0] 7
"#;
    let m = module(src);
    let obs = run_lean_prove(&m, &lean);
    let proven = obs.iter().filter(|o| o.status == Status::Proven).count();
    assert_eq!(
        proven,
        obs.len(),
        "both `i % buf.len` (non-zero) and `buf[idx]` (in-bounds) MUST be proven by Lean 4.15.0 ({proven}/{}): {obs:#?}",
        obs.len()
    );
    assert_eq!(obs.len(), 2);
}
