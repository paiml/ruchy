//! Wave 5 P2: Lean 4.15.0 signed `Int` symbolic `%` bounds (`0 <= x /\ 0 < y -> 0 <= x % y < y`).

use ruchy::check::check;
use ruchy::cli;
use ruchy::lower::lower;
use ruchy::oblige::all;
use ruchy::parse::parse;
use ruchy::vc::file;

const SIGNED_REM_SRC: &str = r#"
def safe_rem_lo (idx : Int) (n : Int) : Int :=
  if idx >= 0 then
    if n > 0 then
      let k : Int := idx % n
      100 / (k + 1)
    else 0
  else 0

def safe_rem_hi (idx : Int) (n : Int) : Int :=
  if idx >= 0 then
    if n > 0 then
      let k : Int := idx % n
      100 / (n - k)
    else 0
  else 0

def main : Int := safe_rem_lo 7 3
"#;

#[test]
fn signed_int_symbolic_rem_emits_lean_implication() {
    let prog = parse(SIGNED_REM_SRC).expect("parse");
    let checked = check(&prog).expect("check");
    let module = lower(&checked);
    let obs = all(&module, &[]);
    let lean = file(&module, &obs);
    assert!(
        lean.contains("\\/") && lean.contains("/\\"),
        "expected signed Int symbolic % implication in Lean VC:\n{lean}"
    );
}

#[test]
#[ignore = "requires RUCHY_LEAN=lean-4.15.0"]
fn signed_int_symbolic_rem_is_proven_by_lean() {
    let lean = std::env::var("RUCHY_LEAN").expect("RUCHY_LEAN must be set");
    assert!(!lean.is_empty());
    let tmp = std::env::temp_dir().join("ruchy_w5_p2_signed_rem.ruchy");
    std::fs::write(&tmp, SIGNED_REM_SRC).unwrap();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let args = vec![
        "prove".to_string(),
        "--format".to_string(),
        "json".to_string(),
        tmp.to_string_lossy().into_owned(),
    ];
    let code = cli::run(&args, &mut out, &mut err);
    let _ = std::fs::remove_file(&tmp);
    let stdout = String::from_utf8(out).unwrap();
    let stderr = String::from_utf8(err).unwrap();
    assert_eq!(code, 0, "prove failed: stdout={stdout} stderr={stderr}");
    assert!(
        stdout.contains("\"checked_count\":0") && stdout.contains("\"all_proven\":true"),
        "expected all obligations proven for signed Int symbolic %: {stdout}"
    );
}
