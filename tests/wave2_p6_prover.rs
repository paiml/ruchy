//! Wave 2 Pillar 6: Lean 4.15.0 length preservation for `map(f, xs)` and
//! elementwise vector arithmetic after existential unpack (`let ⟨n, v⟩ := xs`).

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
        "ruchy_w2p6_{}_{}.lean",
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
fn map_and_elementwise_vec_emit_proveable_index_goals() {
    let src = r#"
def sq (x : f64) : f64 := x * x

def map_and_add_indexed (xs : Vec f64 ?) : f64 :=
  let ⟨n, v⟩ := xs
  let ys := map sq v
  let zs := v + ys
  let mut acc : f64 := 0.0
  for i in 0..v.len do
    acc := acc + ys[i] + zs[i]
  acc

def main : f64 := map_and_add_indexed [1.0, 2.0, 3.0]
"#;
    let m = module(src);
    let f = m
        .fns
        .iter()
        .find(|f| f.name == "map_and_add_indexed")
        .unwrap();
    let gs = goals(f);
    assert_eq!(gs.len(), 2, "expected 2 index goals (ys[i], zs[i])");
    for g in &gs {
        assert!(g.lean.is_some(), "expected Lean goal for {g:?}");
    }
}

#[test]
#[ignore = "needs RUCHY_LEAN=/path/to/lean-4.15.0"]
fn lean_proves_map_and_vec_add_indexing_and_rejects_oob() {
    let lean = std::env::var("RUCHY_LEAN").expect("RUCHY_LEAN must be set");
    let safe_src = r#"
def sq (x : f64) : f64 := x * x

def map_and_add_indexed (xs : Vec f64 ?) : f64 :=
  let ⟨n, v⟩ := xs
  let ys := map sq v
  let zs := v + ys
  let mut acc : f64 := 0.0
  for i in 0..v.len do
    acc := acc + ys[i] + zs[i]
  acc

def main : f64 := map_and_add_indexed [1.0, 2.0, 3.0]
"#;
    let m = module(safe_src);
    let obs = run_lean_prove(&m, &lean);
    let proven = obs.iter().filter(|o| o.status == Status::Proven).count();
    assert_eq!(
        proven,
        obs.len(),
        "both ys[i] and zs[i] must be proven by Lean 4.15.0 ({proven}/{})",
        obs.len()
    );
    assert_eq!(obs.len(), 2);

    // Falsification: indexing `ys[v.len]` MUST NOT be proven.
    let oob_src = r#"
def sq (x : f64) : f64 := x * x
def bad (xs : Vec f64 ?) : f64 :=
  let ⟨n, v⟩ := xs
  let ys := map sq v
  ys[v.len]
def main : f64 := bad [1.0]
"#;
    let m_oob = module(oob_src);
    let obs_oob = run_lean_prove(&m_oob, &lean);
    let oob_proven = obs_oob
        .iter()
        .filter(|o| o.status == Status::Proven)
        .count();
    assert_eq!(
        oob_proven, 0,
        "out-of-bounds ys[v.len] must fail Lean proof"
    );
}
