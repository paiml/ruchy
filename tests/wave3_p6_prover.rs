//! Wave 3 Pillar 6: Lean 4.15.0 proofs for `-v` vector length preservation and
//! `fin(v, i)` post-condition bounds (`0 <= k < len(v)`).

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
        "ruchy_w3p6_{}_{}.lean",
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
fn lean_proves_neg_vec_and_fin_postcondition_indexing() {
    let lean = std::env::var("RUCHY_LEAN").expect("RUCHY_LEAN must be set");
    let src = r#"
def negated_at (xs : Vec f64 ?) (i : Nat) : f64 :=
  let ⟨n, v⟩ := xs
  let neg_v := -v
  let k := fin v i
  neg_v[k]

def main : f64 := negated_at [1.0, 2.0, 3.0] 1
"#;
    let m = module(src);
    let obs = run_lean_prove(&m, &lean);
    // Obligation 0 is `fin v i` (unproven runtime check because `i` is arbitrary);
    // Obligation 1 is `neg_v[k]` (MUST BE PROVEN by Lean 4.15.0!).
    assert_eq!(obs.len(), 2, "expected 2 obligations: {obs:#?}");
    assert_eq!(
        obs[0].status,
        Status::Checked,
        "fin v i on arbitrary i must stay Checked"
    );
    assert_eq!(
        obs[1].status,
        Status::Proven,
        "neg_v[k] after fin v i MUST be Proven by Lean 4.15.0"
    );
}
