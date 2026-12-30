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
    let word = recipe_word(&steps).expect("encode");
    assert_eq!(word, " recipe=fuse:sum2:0:1,jam:sum2:0:4");
    let parsed = parse_recipe_word(word.trim().strip_prefix("recipe=").unwrap()).unwrap();
    assert_eq!(parsed, steps);
    assert_eq!(recipe_word(&[]).unwrap(), "");

    // Delimiter injection in step identifiers must be rejected by recipe_word.
    for bad_name in ["Mod::helper", "a,b", "a b", ""] {
        let bad = vec![Step {
            func: bad_name.into(),
            what: What::Fuse(0, 1),
        }];
        assert!(recipe_word(&bad).is_err(), "should reject {bad_name:?}");
    }

    // Non-canonical / malformed / comment-injected recipe marks must be rejected.
    for raw in [
        "",
        "bogus:f:0",
        "jam:f:0:1",
        "fuse::sum2:0:1",
        ":fuse:sum2:0:1",
        "fuse:sum2:0:1:",
        "fuse:sum2:0:1,",
        ",fuse:sum2:0:1",
        "--comment,fuse:sum2:0:1",
        "fuse:sum2:0:1 --comment",
        "fuse:sum2:0:1\n",
    ] {
        assert!(parse_recipe_word(raw).is_err(), "should reject {raw:?}");
    }

    // Duplicate recipe= words on one mark must be rejected.
    let dup = mark("// ruchy replace r.ruchy:f as-written recipe=fuse:f:0:1 recipe=jam:f:0:4")
        .expect("mark");
    assert!(dup.recipe().is_err());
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
fn has_range_loop_and_allow_token_precision() {
    // False-positive cases for has_range_loop: comments, strings, slice loops, `_`.
    assert!(!has_range_loop("// note: for i in 0..n {\n0\n"));
    assert!(!has_range_loop("let s = \"err: for i in 0..n {\";\n0\n"));
    assert!(!has_range_loop("for x in &a[0..n] { s += x; }"));
    assert!(!has_range_loop("for c in x[..n].chunks_exact(4) { }"));
    assert!(!has_range_loop("for _ in 0..n { s += 1; }"));
    assert!(!has_range_loop("for (a, b) in xs.iter().zip(ys.iter()) {}"));

    // Positive cases: labeled, multiline, bound calling `.iter()`.
    assert!(has_range_loop("'lbl:for i in 0..n { s += a[i]; }"));
    assert!(has_range_loop("for i\n in 0..n { s += a[i]; }"));
    assert!(has_range_loop(
        "for i in 0..a.iter().count() { s += a[i]; }"
    ));
    assert!(has_range_loop("for i in 0..=n { s += a[i]; }"));

    // False-positive cases for has_range_loop_allow: comments, warn, deny.
    assert!(!has_range_loop_allow(
        "// TODO: avoid needless_range_loop\n"
    ));
    assert!(!has_range_loop_allow("/// needless_range_loop\n"));
    assert!(!has_range_loop_allow(
        "#[warn(clippy::needless_range_loop)]\n"
    ));
    assert!(!has_range_loop_allow(
        "#[deny(clippy::needless_range_loop)]\n"
    ));

    // Positive cases: multi-line allow, intervening multi-line attr, block comment, same-line item.
    assert!(has_range_loop_allow(
        "#[allow(\n    clippy::needless_range_loop,\n    clippy::too_many_arguments,\n)]\n"
    ));
    assert!(has_range_loop_allow(
        "#[allow(clippy::needless_range_loop)]\n#[deprecated(\n    note = \"x\"\n)]\n/* doc */\n"
    ));
    assert!(has_range_loop_allow(
        "const N: usize = 4; #[allow(clippy::needless_range_loop)] "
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
fn way_label_distinguishes_recipe_styles() {
    let plain = Way {
        style: "as-written",
        body: String::new(),
        words: String::new(),
        file: String::new(),
    };
    let fused = Way {
        style: "as-written",
        body: String::new(),
        words: " recipe=fuse:sum2:0:1".into(),
        file: String::new(),
    };
    assert_eq!(plain.label(), "as-written");
    assert_eq!(fused.label(), "as-written (fuse:sum2:0:1)");
}

#[test]
fn recipes_flag_validation_and_fail_closed_check() {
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
def other (xs : Vec Int n) : Int :=
  let mut a := 0
  for i in 0..xs.len do
    a := a + xs[i]
  let mut b := 0
  for j in 0..xs.len do
    b := b + xs[j]
  a + b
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
    let check_args = vec!["--check".into(), rs_path.display().to_string()];

    // Cross-function recipe mark (s.func != def) must be rejected.
    let rs_cross = "pub fn sum2(xs: &[i64]) -> i64 {\n    // ruchy replace r.ruchy:sum2 as-written recipe=fuse:other:0:1\n    0\n}\n";
    std::fs::write(&rs_path, rs_cross).expect("write cross-fn rs");
    let (res, code) = cli(&check_args, "");
    assert_ne!(code, 0, "cross-fn recipe must fail: {res:?}");
    assert!(
        res.unwrap_err().contains("must all target `sum2`"),
        "expected target mismatch error"
    );

    // Duplicate recipe= mark must be rejected.
    let rs_dup = "pub fn sum2(xs: &[i64]) -> i64 {\n    // ruchy replace r.ruchy:sum2 as-written recipe=fuse:sum2:0:1 recipe=jam:sum2:0:4\n    0\n}\n";
    std::fs::write(&rs_path, rs_dup).expect("write dup rs");
    let (res, code) = cli(&check_args, "");
    assert_ne!(code, 0, "duplicate recipe= must fail: {res:?}");
    assert!(res.unwrap_err().contains("more than one `recipe=`"));

    // Without RUCHY_LEAN, --check must fail closed on recipe= marks even if the body matches.
    if std::env::var_os(crate::lean::LEAN_VAR).is_none() {
        let m = module(ruchy_src, "r.ruchy").expect("compile");
        let steps = parse_recipe_word("fuse:sum2:0:1").expect("parse recipe");
        let (fast, _) = crate::recipe::apply(&m, &steps).expect("apply fuse");
        let f = definition(&fast, "sum2").expect("sum2");
        let body = plain::body(f, &["xs".into()], &Style::default()).expect("body");
        let rs_unproven = format!(
            "pub fn sum2(xs: &[i64]) -> i64 {{\n    // ruchy replace r.ruchy:sum2 as-written recipe=fuse:sum2:0:1\n{body}}}\n"
        );
        std::fs::write(&rs_path, &rs_unproven).expect("write unproven rs");
        let (res, code) = cli(&check_args, "");
        assert_ne!(
            code, 0,
            "--check without RUCHY_LEAN must fail closed: {res:?}"
        );
        assert!(res.unwrap_err().contains("nothing is judged without Lean"));
    }
}

#[test]
#[ignore = "needs RUCHY_LEAN to name the binary of the pinned Lean"]
fn lean_proves_valid_recipe_check_and_rejects_unsound_fuse() {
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
def dep (xs : Vec Int n) : Int :=
  let mut a := 0
  for i in 0..xs.len do
    a := a + xs[i]
  let mut b := 0
  for j in 0..xs.len do
    b := b + a * xs[j]
  b
";
    std::fs::write(&ruchy_path, ruchy_src).expect("write ruchy");
    let m = module(ruchy_src, "r.ruchy").expect("compile");
    let check_args = vec!["--check".into(), rs_path.display().to_string()];

    // Valid independent loop fusion must pass --check with Lean proof.
    let steps = parse_recipe_word("fuse:sum2:0:1").expect("parse");
    let (fast, _) = crate::recipe::apply(&m, &steps).expect("apply");
    let body = plain::body(
        definition(&fast, "sum2").unwrap(),
        &["xs".into()],
        &Style::default(),
    )
    .unwrap();
    let rs_ok = format!(
        "pub fn sum2(xs: &[i64]) -> i64 {{\n    // ruchy replace r.ruchy:sum2 as-written recipe=fuse:sum2:0:1\n{body}}}\n"
    );
    std::fs::write(&rs_path, &rs_ok).expect("write ok");
    let (res, code) = cli(&check_args, "");
    assert_eq!(code, 0, "valid proven recipe must pass --check: {res:?}");

    // Unsound dependent loop fusion must be rejected in --check.
    let rs_bad = "pub fn dep(xs: &[i64]) -> i64 {\n    // ruchy replace r.ruchy:dep as-written recipe=fuse:dep:0:1\n    0\n}\n";
    std::fs::write(&rs_path, rs_bad).expect("write unsound");
    let (res, code) = cli(&check_args, "");
    assert_ne!(code, 0, "unsound dependent fuse must be refused: {res:?}");
}
