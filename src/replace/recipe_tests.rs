use super::*;

#[test]
fn recipe_mark_round_trip_and_rejection() {
    use crate::recipe::{Step, What};
    let steps = vec![
        Step {
            func: "sum2".into(),
            what: What::Fuse(0, 1),
        },
        Step {
            func: "sum2".into(),
            what: What::Jam(0, 4),
        },
    ];
    let word = recipe_word(&steps);
    assert_eq!(word, " recipe=fuse:sum2:0:1,jam:sum2:0:4");
    let parsed = parse_recipe_word(word.trim().strip_prefix("recipe=").unwrap()).unwrap();
    assert_eq!(parsed, steps);
    assert_eq!(recipe_word(&[]), "");
    assert!(parse_recipe_word("").is_err());
    assert!(parse_recipe_word("bogus:f:0").is_err());
    assert!(parse_recipe_word("jam:f:0:1").is_err());
}

#[test]
fn recipe_candidates_target_only_named_function() {
    let src = "\
def helper (xs : Vec Int n) : Int :=
  let mut s := 0
  for i in 0..xs.len do
    s := s + xs[i]
  s
def other (xs : Vec Int n) : Int :=
  let mut a := 0
  for i in 0..xs.len do
    a := a + xs[i]
  let mut b := 0
  for j in 0..xs.len do
    b := b + xs[j]
  a + b
def target (xs : Vec Int n) : Int :=
  let mut a := helper xs
  for i in 0..xs.len do
    a := a + xs[i]
  let mut b := 0
  for j in 0..xs.len do
    b := b + xs[j]
  a + b
";
    let m = module(src, "r.ruchy").expect("compile");
    let cands = recipe_candidates(&m, "target");
    assert!(!cands.is_empty());
    assert!(cands.iter().all(|s| s.iter().all(|st| st.func == "target")));
    assert!(cands.iter().any(|s| matches!(
        s.as_slice(),
        [st] if matches!(st.what, crate::recipe::What::Inline(ref c) if c == "helper")
    )));
    assert!(cands.iter().any(
        |s| matches!(s.as_slice(), [st] if matches!(st.what, crate::recipe::What::Fuse(0, 1)))
    ));
}

#[test]
fn index_range_loops_emit_clippy_allow_on_function() {
    let src = "\
def add_all (a : Vec f64 n) : f64 :=
  let mut s := 0.0
  for i in 0..a.len do
    s := s + a[i]
  s
def repeat_add (n : Nat) : Nat :=
  let mut s := 0
  for k in 0..n do
    s := s + 1
  s
";
    let m = module(src, "a.ruchy").expect("compile");
    let f_sum = definition(&m, "add_all").expect("add_all");
    let body_sum = format!(
        "{MARK}a.ruchy:add_all as-written\n{}",
        plain::body(f_sum, &["a".into()], &Style::default()).expect("body")
    );
    let rs = "pub fn add_all(a: &[f64]) -> f64 {\n    0.0\n}\n";
    let found = source::find(rs, "add_all").expect("find");
    let replaced = with_body(rs, &found, &body_sum, Path::new("."), "2021");
    assert!(
        replaced.contains("#[allow(clippy::needless_range_loop)]\npub fn add_all"),
        "{replaced}"
    );
    // Re-replacing must not duplicate the allow attribute.
    let found2 = source::find(&replaced, "add_all").expect("find2");
    let replaced2 = with_body(&replaced, &found2, &body_sum, Path::new("."), "2021");
    assert_eq!(
        replaced2.matches("clippy::needless_range_loop").count(),
        1,
        "{replaced2}"
    );

    let f_rep = definition(&m, "repeat_add").expect("repeat_add");
    let body_rep = format!(
        "{MARK}a.ruchy:repeat_add as-written\n{}",
        plain::body(f_rep, &["n".into()], &Style::default()).expect("body")
    );
    let rs_rep = "pub fn repeat_add(n: u64) -> u64 {\n    0\n}\n";
    let found_rep = source::find(rs_rep, "repeat_add").expect("find");
    let replaced_rep = with_body(rs_rep, &found_rep, &body_rep, Path::new("."), "2021");
    assert!(
        !replaced_rep.contains("needless_range_loop"),
        "unused loop var should not emit allow: {replaced_rep}"
    );
}

#[test]
fn recipes_flag_validation_and_check_replay() {
    for bad in [
        &["--recipes", "--ptx", "a.ruchy:f", "a.rs:f"][..],
        &["--recipes", "--check", "a.rs"][..],
        &["--recipes", "--asm", "a.ruchy:f", "a.rs:f"][..],
        &["--recipes", "--avx2", "a.ruchy:f", "a.rs:f"][..],
    ] {
        let args: Vec<String> = bad.iter().map(|s| s.to_string()).collect();
        assert!(parse(&args).is_err(), "should reject {bad:?}");
    }
    let dir = measure::Folder::new().expect("temp dir");
    let ruchy_path = dir.0.join("r.ruchy");
    let rs_path = dir.0.join("r.rs");
    let ruchy_src = "\
def sum2 (xs : Vec Int n) : Int :=
  let mut a := 0
  for i in 0..xs.len do
    a := a + xs[i]
  let mut b := 0
  for j in 0..xs.len do
    b := b + xs[j]
  a + b
";
    std::fs::write(&ruchy_path, ruchy_src).expect("write ruchy");
    let m = module(ruchy_src, "r.ruchy").expect("compile");
    let steps = parse_recipe_word("fuse:sum2:0:1").expect("parse recipe");
    let (fast, _) = crate::recipe::apply(&m, &steps).expect("apply fuse");
    let f = definition(&fast, "sum2").expect("sum2");
    let body = plain::body(f, &["xs".into()], &Style::default()).expect("body");
    let rs_ok = format!(
        "pub fn sum2(xs: &[i64]) -> i64 {{\n    // ruchy replace r.ruchy:sum2 as-written recipe=fuse:sum2:0:1\n{body}}}\n"
    );
    std::fs::write(&rs_path, &rs_ok).expect("write rs");
    let check_args = vec!["--check".into(), rs_path.display().to_string()];
    let (res, code) = cli(&check_args, "");
    assert_eq!(code, 0, "check should pass: {res:?}");

    // Tampered body must fail --check.
    let rs_bad = "pub fn sum2(xs: &[i64]) -> i64 {\n    // ruchy replace r.ruchy:sum2 as-written recipe=fuse:sum2:0:1\n    0\n}\n";
    std::fs::write(&rs_path, rs_bad).expect("write tampered rs");
    let (res, code) = cli(&check_args, "");
    assert_ne!(code, 0, "tampered body must fail --check: {res:?}");
}
