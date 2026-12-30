//! Comprehensive unit and differential tests for `ruchy-grammar-oracle`.

use ruchy_grammar_oracle::{
    canonical_dump, compare_corpus, compare_program, compare_with_ruchy_binary, lex, parse_ebnf,
    parse_program, run_oracle, run_ruchy_check_binary, verify_ruchy_binary_canary, CaseOutcome,
    DivergenceKind, ErrorKind, OracleReport, ParserOutcome, TokenKind, MAX_CHAIN, MAX_EBNF_DEPTH,
    MAX_NESTING,
};
use std::path::{Path, PathBuf};

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .to_path_buf()
}

fn find_ruchy_binary() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("RUCHY_BIN") {
        let path = PathBuf::from(p);
        if path.is_file() {
            return Some(path);
        }
    }
    let root = workspace_root();
    for rel in ["target/debug/ruchy", "target/release/ruchy"] {
        let candidate = root.join(rel);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn collect_ruchy_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_ruchy_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "ruchy") {
            out.push(path);
        }
    }
}

/// Embedded well-typed positive programs covering every production of `grammar/core.ebnf`.
const POSITIVE_PROGRAMS: &[(&str, &str)] = &[
    (
        "simple_fn",
        "def main : Int := 42\n",
    ),
    (
        "fib_and_main",
        "def fib (n : Int) : Int := if n < 2 then n else fib (n - 1) + fib (n - 2)\ndef main : Int := fib 10\n",
    ),
    (
        "record_type_and_lit",
        "type Pt := {x : Int, y : Int}\ndef step (p : Pt) : Pt := {x := p.y + 1, y := p.x}\ndef main : Int :=\n  let mut p := {x := 0, y := 0}\n  for i in 0..5 do\n    p := step p\n  p.x + p.y\n",
    ),
    (
        "variants_inline_and_match",
        "type L := | Nil | Cons Int L\ndef total_of (l : L) (acc : Int) : Int := match l | Nil => acc | Cons x rest => total_of rest (acc + x)\ndef main : Int := total_of (Cons 1 (Cons 2 Nil)) 0\n",
    ),
    (
        "variants_indented_and_indented_match",
        "type Tree a :=\n  | Leaf a\n  | Node (Tree a) (Tree a)\ndef sum_tree (t : Tree Int) : Int :=\n  match t\n  | Leaf x => x\n  | Node l r => sum_tree l + sum_tree r\ndef main : Int := sum_tree (Node (Leaf 3) (Leaf 4))\n",
    ),
    (
        "total_fact_succ_pattern",
        "total def fact (n : Nat) : Nat :=\n  match n\n  | 0 => 1\n  | k + 1 => (k + 1) * fact k\ndef main : Nat := fact 5\n",
    ),
    (
        "contracts_inline_and_header",
        "def clamp (x : Int) (lo hi : Int) : Int\n  requires lo <= hi\n  ensures result >= lo && result <= hi :=\n  if x < lo then lo\n  else if x > hi then hi\n  else x\ndef main : Int := clamp 5 0 10\n",
    ),
    (
        "while_and_for_loops",
        "def main : Int :=\n  let mut i := 0\n  let mut acc := 0\n  while i < 10 do\n    acc := acc + i\n    i := i + 1\n  for j in 0..5 do acc := acc + j\n  acc\n",
    ),
    (
        "lambda_and_pipe",
        "def apply (f : Int -> Int) (x : Int) : Int := f x\ndef inc (x : Int) : Int := x + 1\ndef main : Int :=\n  let g := fun x => x * 2\n  5 |> g |> inc |> apply (fun _ => 7)\n",
    ),
    (
        "tuple_and_indexing",
        "def main : Int :=\n  let t := (10, 20)\n  let mut xs := [1, 2, 3]\n  xs[0] := t.0 + t.1\n  xs[0]\n",
    ),
    (
        "unary_and_booleans",
        "def main : Bool :=\n  let x := -5\n  let ok := !(x == 0) && (x < 0 || false)\n  ok\n",
    ),
    (
        "open_existential_and_vec",
        "def head_or_zero (xs : Vec Int ?) : Int :=\n  let ⟨n, v⟩ := xs\n  if n > 0 then v[0] else 0\ndef main : Int := head_or_zero [9, 8, 7]\n",
    ),
    (
        "comments_and_continuation",
        "-- leading comment\ndef main : Int :=\n  let x := 1\n    + 2\n    + 3\n  -- trailing comment\n  x\n",
    ),
    (
        "empty_list_and_unit",
        "def noop (u : ()) : () := ()\ndef main : Nat :=\n  let _ := noop ()\n  let xs : Vec Int ? := []\n  xs.len\n",
    ),
    (
        "string_escapes",
        "def main : Str := \"hello\\n\\t\\\"world\\\\\"\n",
    ),
];

/// Syntactically valid programs using features like remote tools, `secret.matches`,
/// `declassify authorization`, and `?` try postfix.
const SYNTAX_ONLY_POSITIVE: &[(&str, &str)] = &[
    (
        "remote_tool",
        "tool def ping (msg : Str) : Result Str McpError := tool \"http://127.0.0.1:8080/mcp\"\n",
    ),
    (
        "secret_matches_and_declassify",
        "def check_secret (s : secret Str) : Bool :=\n  let _ := declassify authorization s\n  secret.matches s \"ok\"\n",
    ),
    (
        "try_postfix",
        "def f (x : Result Int Str) : Result Int Str :=\n  let v := x?\n  Ok (v + 1)\n",
    ),
    (
        "header_inline_expr",
        "def f (x : Int) : Int\n  requires x > 0 := x + 1\n",
    ),
    (
        "if_without_else",
        "def f (x : Int) : () :=\n  if x > 0 then print x\n",
    ),
];

/// Syntactically malformed programs that BOTH the independent oracle and the
/// Ruchy parser MUST reject.
const NEGATIVE_PROGRAMS: &[(&str, &str)] = &[
    ("missing_assign_in_def", "def main : Int 42\n"),
    ("missing_colon_in_def", "def main Int := 42\n"),
    ("missing_then_in_if", "def main : Int := if true 1 else 2\n"),
    (
        "missing_do_in_for",
        "def main : Int :=\n  for i in 0..10\n    i\n",
    ),
    (
        "missing_dotdot_in_for",
        "def main : Int :=\n  for i in 0 10 do i\n",
    ),
    (
        "missing_do_in_while",
        "def main : Int :=\n  while true\n    1\n",
    ),
    ("chained_comparison", "def main : Bool := 1 < 2 < 3\n"),
    ("chained_equality", "def main : Bool := 1 == 2 == 3\n"),
    ("trailing_comma_list", "def main : Vec Int ? := [1, 2,]\n"),
    ("trailing_comma_tuple", "def main : (Int, Int) := (1, 2,)\n"),
    (
        "trailing_comma_record_lit",
        "def main : Int := {x := 1,}.x\n",
    ),
    ("trailing_comma_record_type", "type Pt := {x : Int,}\n"),
    (
        "trailing_comma_tuple_type",
        "def f (x : (Int, Int,)) : Int := 0\n",
    ),
    (
        "trailing_comma_tuple_pat",
        "def main : Int := match (1, 2) | (a, b,) => a\n",
    ),
    (
        "secret_invalid_member",
        "def main : Bool := secret.leak 1\n",
    ),
    (
        "declassify_invalid_arg",
        "def main : Int := declassify anything\n",
    ),
    (
        "zero_succ_pattern",
        "def main : Nat := match 1 | k + 0 => k | _ => 0\n",
    ),
    ("tab_indentation", "def main : Int :=\n\t1\n"),
    (
        "inconsistent_dedent",
        "def main : Int :=\n    let x := 1\n  x\n",
    ),
    ("unclosed_paren", "def main : Int := (1 + 2\n"),
    ("mismatched_bracket", "def main : Int := (1 + 2]\n"),
    ("unclosed_string", "def main : Str := \"unterminated\n"),
    ("unknown_string_escape", "def main : Str := \"bad\\q\"\n"),
    (
        "int_overflow",
        "def main : Int := 999999999999999999999999999\n",
    ),
    ("non_finite_float", "def main : f64 := 1e999\n"),
    ("empty_fun_params", "def main : Int := (fun => 1) 0\n"),
    ("match_without_arms", "def main : Int := match 1\n"),
    ("type_lowercase_name", "type bad := {x : Int}\n"),
    ("def_uppercase_name", "def Bad : Int := 1\n"),
];

#[test]
fn ebnf_reader_validates_core_grammar_file() {
    let grammar_path = workspace_root().join("grammar/core.ebnf");
    if !grammar_path.is_file() {
        return;
    }
    let src = std::fs::read_to_string(&grammar_path).expect("read grammar/core.ebnf");
    let grammar = parse_ebnf(&src).expect("parse grammar/core.ebnf");
    grammar.validate().expect("validate grammar/core.ebnf");

    let names = grammar.production_names();
    assert_eq!(names[0], "program");
    assert!(
        names.len() <= 60,
        "expected <= 60 productions, got {}",
        names.len()
    );

    let keywords = grammar.keywords();
    for kw in [
        "def",
        "total",
        "tool",
        "type",
        "let",
        "mut",
        "if",
        "then",
        "else",
        "match",
        "fun",
        "for",
        "in",
        "while",
        "do",
        "requires",
        "ensures",
        "true",
        "false",
        "secret",
        "declassify",
    ] {
        assert!(
            keywords.contains(kw),
            "missing keyword `{kw}` in parsed EBNF"
        );
    }
}

#[test]
fn ebnf_reader_rejects_malformed_grammars() {
    let unclosed = "(* unclosed comment\nprogram ::= \"a\"\n";
    assert_eq!(
        parse_ebnf(unclosed).unwrap_err().kind,
        ErrorKind::GrammarSpec
    );

    let dup = parse_ebnf("a ::= \"x\"\na ::= \"y\"\n").unwrap();
    assert_eq!(dup.validate().unwrap_err().kind, ErrorKind::GrammarSpec);

    let undef = parse_ebnf("a ::= missing\n").unwrap();
    assert_eq!(undef.validate().unwrap_err().kind, ErrorKind::GrammarSpec);

    let unreachable = parse_ebnf("a ::= \"x\"\nb ::= \"y\"\n").unwrap();
    assert_eq!(
        unreachable.validate().unwrap_err().kind,
        ErrorKind::GrammarSpec
    );
}

#[test]
fn lexer_distinguishes_ixopen_from_list_bracket() {
    let toks_idx = lex("xs[0]\n").expect("lex xs[0]");
    assert!(toks_idx.iter().any(|t| t.kind == TokenKind::IxOpen));

    let toks_list = lex("f [0]\n").expect("lex f [0]");
    assert!(!toks_list.iter().any(|t| t.kind == TokenKind::IxOpen));

    let toks_kw = lex("in[0]\n").expect("lex in[0]");
    assert!(!toks_kw.iter().any(|t| t.kind == TokenKind::IxOpen));
}

#[test]
fn oracle_accepts_all_positive_programs_and_produces_deterministic_dump() {
    for &(name, src) in POSITIVE_PROGRAMS.iter().chain(SYNTAX_ONLY_POSITIVE.iter()) {
        let p1 = parse_program(src).unwrap_or_else(|e| panic!("{name} failed: {e}"));
        let p2 = parse_program(src).unwrap_or_else(|e| panic!("{name} re-parse failed: {e}"));
        assert_eq!(p1, p2, "{name}: AST not deterministic");
        let d1 = canonical_dump(&p1);
        let d2 = canonical_dump(&p2);
        assert_eq!(d1, d2, "{name}: canonical dump not deterministic");
        assert!(d1.starts_with("(program"), "{name}: bad canonical dump");
    }
}

#[test]
fn oracle_rejects_all_negative_programs() {
    for &(name, src) in NEGATIVE_PROGRAMS {
        let res = parse_program(src);
        assert!(
            res.is_err(),
            "negative program `{name}` was unexpectedly accepted:\n{src}"
        );
    }
}

#[test]
fn oracle_enforces_nesting_and_chain_limits() {
    // Nesting > 200 levels must be refused with LimitExceeded.
    let deep = format!(
        "def main : Int := {}1{}\n",
        "(".repeat(MAX_NESTING + 10),
        ")".repeat(MAX_NESTING + 10)
    );
    let err = parse_program(&deep).expect_err("deep nesting must be refused");
    assert_eq!(err.kind, ErrorKind::LimitExceeded, "got {err}");

    // Chain > 1000 infix links must be refused with LimitExceeded.
    let mut long_chain = String::from("def main : Int := 1");
    for _ in 0..=(MAX_CHAIN + 5) {
        long_chain.push_str(" + 1");
    }
    long_chain.push('\n');
    let err = parse_program(&long_chain).expect_err("long chain must be refused");
    assert_eq!(err.kind, ErrorKind::LimitExceeded, "got {err}");
}

#[test]
fn oracle_parses_all_workspace_corpus_and_benchmark_ruchy_files() {
    let root = workspace_root();
    let dirs = [
        "corpus",
        "bench/r4",
        "bench/r5",
        "bench/kernels",
        "bench/vs_rust_c",
        "lean/asm",
    ];
    let mut files = Vec::new();
    for rel in dirs {
        let p = root.join(rel);
        if p.is_dir() {
            collect_ruchy_files(&p, &mut files);
        }
    }
    if files.is_empty() {
        return;
    }
    for file in &files {
        let src = std::fs::read_to_string(file)
            .unwrap_or_else(|e| panic!("read {}: {e}", file.display()));
        parse_program(&src).unwrap_or_else(|e| {
            panic!(
                "independent grammar reader failed on {}: {e}",
                file.display()
            )
        });
    }
}

#[test]
fn differential_harness_reports_agreements_and_planted_divergences() {
    // Agreement check (oracle vs itself as reference).
    let mut cases: Vec<(&str, &str)> = Vec::new();
    cases.extend_from_slice(POSITIVE_PROGRAMS);
    cases.extend_from_slice(NEGATIVE_PROGRAMS);
    let report = compare_corpus(&cases, run_oracle);
    assert!(report.is_clean(), "{report}");
    assert_eq!(report.agreed_accept, POSITIVE_PROGRAMS.len());
    assert_eq!(report.agreed_reject, NEGATIVE_PROGRAMS.len());

    // Planted divergence: oracle accepts, reference rejects.
    let out1 = compare_program("planted_accept_vs_reject", "def main : Int := 1\n", |_| {
        ParserOutcome::Reject {
            reason: "planted rejection".to_string(),
        }
    });
    match out1 {
        CaseOutcome::Diverged(d) => {
            assert_eq!(d.kind, DivergenceKind::OracleAcceptedReferenceRejected);
            assert_eq!(d.name, "planted_accept_vs_reject");
        }
        other => panic!("expected divergence, got {other:?}"),
    }

    // Planted divergence: oracle rejects, reference accepts.
    let out2 = compare_program("planted_reject_vs_accept", "def main : Int 1\n", |_| {
        ParserOutcome::Accept { dump: None }
    });
    match out2 {
        CaseOutcome::Diverged(d) => {
            assert_eq!(d.kind, DivergenceKind::OracleRejectedReferenceAccepted);
            assert_eq!(d.name, "planted_reject_vs_accept");
        }
        other => panic!("expected divergence, got {other:?}"),
    }
}

#[test]
fn differential_comparison_against_ruchy_binary_when_available() {
    let Some(ruchy_bin) = find_ruchy_binary() else {
        // Standalone crate packaging or build without workspace `ruchy` binary.
        return;
    };

    let mut owned_corpus: Vec<(String, String)> = Vec::new();
    let corpus_dir = workspace_root().join("corpus");
    if corpus_dir.is_dir() {
        let mut files = Vec::new();
        collect_ruchy_files(&corpus_dir, &mut files);
        for f in files {
            let name = f
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("corpus")
                .to_string();
            let src = std::fs::read_to_string(&f).expect("read corpus file");
            owned_corpus.push((name, src));
        }
    }

    let mut cases: Vec<(&str, &str)> = Vec::new();
    for (n, s) in &owned_corpus {
        cases.push((n.as_str(), s.as_str()));
    }
    cases.extend_from_slice(POSITIVE_PROGRAMS);
    cases.extend_from_slice(NEGATIVE_PROGRAMS);

    let report = compare_with_ruchy_binary(&ruchy_bin, &cases)
        .expect("differential run against ruchy binary");
    assert!(report.is_clean(), "{report}");
    assert_eq!(
        report.agreed_accept,
        owned_corpus.len() + POSITIVE_PROGRAMS.len()
    );
    assert_eq!(report.agreed_reject, NEGATIVE_PROGRAMS.len());
}

struct SeededRng(u64);

impl SeededRng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn range(&mut self, bound: u64) -> u64 {
        self.next() % bound
    }
}

fn gen_int_expr(rng: &mut SeededRng, depth: usize) -> String {
    if depth == 0 {
        return match rng.range(4) {
            0 => "x".to_string(),
            1 => "y".to_string(),
            2 => format!("{}", rng.range(20)),
            _ => format!("(-{})", rng.range(10) + 1),
        };
    }
    match rng.range(5) {
        0 => {
            let ops = ["+", "-", "*"];
            let op = ops[rng.range(ops.len() as u64) as usize];
            format!(
                "({} {} {})",
                gen_int_expr(rng, depth - 1),
                op,
                gen_int_expr(rng, depth - 1)
            )
        }
        1 => {
            let cmp = ["==", "!=", "<", "<=", ">", ">="][rng.range(6) as usize];
            format!(
                "(if {} {} {} then {} else {})",
                gen_int_expr(rng, depth - 1),
                cmp,
                gen_int_expr(rng, depth - 1),
                gen_int_expr(rng, depth - 1),
                gen_int_expr(rng, depth - 1)
            )
        }
        2 => format!(
            "(helper {} {})",
            gen_int_expr(rng, depth - 1),
            gen_int_expr(rng, depth - 1)
        ),
        3 => format!("({}.0 + {}.1)", "(x, y)", "(y, x)"),
        _ => gen_int_expr(rng, 0),
    }
}

#[test]
fn differential_generated_programs_against_ruchy_binary() {
    let mut rng = SeededRng(0x7410_2026_1230_5555);
    let mut generated: Vec<(String, String)> = Vec::new();

    for i in 0..30 {
        let body = gen_int_expr(&mut rng, 2);
        let prog = format!(
            "def helper (a : Int) (b : Int) : Int := a + b\ndef main : Int :=\n  let x := {}\n  let mut y := {}\n  for k in 0..3 do\n    y := y + k\n  {}\n",
            rng.range(10),
            rng.range(10),
            body
        );
        // Always assert the independent oracle parses every generated valid program.
        parse_program(&prog).unwrap_or_else(|e| panic!("gen_valid_{i} failed: {e}\n{prog}"));
        generated.push((format!("gen_valid_{i}"), prog));
    }

    // Mutated malformed programs.
    let bad_templates = [
        "def main : Int := (1 + 2\n",
        "def main : Int := 1 < 2 < 3\n",
        "def main : Int := [1, 2,][0]\n",
        "def main : Int :=\n  let x :=\n",
        "def main : Int := match 1 | k + 0 => k\n",
        "def main : Int := if true 1 else 2\n",
    ];
    for (i, &bad) in bad_templates.iter().enumerate() {
        assert!(parse_program(bad).is_err(), "gen_bad_{i} must be rejected");
        generated.push((format!("gen_bad_{i}"), bad.to_string()));
    }

    let Some(ruchy_bin) = find_ruchy_binary() else {
        return;
    };

    let cases: Vec<(&str, &str)> = generated
        .iter()
        .map(|(n, s)| (n.as_str(), s.as_str()))
        .collect();
    let report = compare_with_ruchy_binary(&ruchy_bin, &cases)
        .expect("differential run on generated programs");
    assert!(report.is_clean(), "{report}");
    assert_eq!(report.agreed_accept, 30);
    assert_eq!(report.agreed_reject, bad_templates.len());
}

#[test]
fn ebnf_depth_bound_prevents_stack_overflow_and_comment_quoting_works() {
    let deep = format!(
        "a ::= {}\"x\"{}\n",
        "(".repeat(MAX_EBNF_DEPTH + 100),
        ")".repeat(MAX_EBNF_DEPTH + 100)
    );
    let err = parse_ebnf(&deep).expect_err("deep EBNF nesting must be refused");
    assert_eq!(err.kind, ErrorKind::LimitExceeded, "got {err}");

    let quoted_comment = "a ::= \"(*\" \"x\" \"*)\"\n";
    let g = parse_ebnf(quoted_comment).expect("quoted (* must not start a comment");
    g.validate().expect("valid grammar");

    let separated = "a ::= b(*comment*)d\nb ::= \"x\"\nd ::= \"y\"\n";
    let g2 = parse_ebnf(separated).expect("comment must separate adjacent tokens");
    g2.validate().expect("b and d must remain distinct tokens");
}

#[test]
fn type_arrow_chain_bound_prevents_stack_overflow() {
    let deep_arrows = format!("def f : {}Int := 0\n", "Int -> ".repeat(MAX_CHAIN + 50));
    let err = parse_program(&deep_arrows).expect_err("unbounded arrow chain must be refused");
    assert_eq!(err.kind, ErrorKind::LimitExceeded, "got {err}");
}

#[test]
fn chained_tuple_indexing_parses_correctly() {
    let src = "\
def deep (p : ((Int, Int), Int)) (t : ((Int, Int), (Int, Int))) : Int :=
  p.0.1 + t.0.0 + t.1.1

def main : Int :=
  let a := ((1, 2), 3)
  let b := ((4, 5), (6, 7))
  deep a b
";
    let prog = parse_program(src).expect("chained tuple indexing must parse");
    let dump = canonical_dump(&prog);
    assert!(dump.contains("(. (. p 0) 1)"), "unexpected dump: {dump}");
    assert!(dump.contains("(. (. t 0) 0)"), "unexpected dump: {dump}");

    let triple = "def f (x : (((Int, Int), Int), Int)) : Int := x.0.0.1\n";
    let prog3 = parse_program(triple).expect("3-level tuple indexing must parse");
    assert!(canonical_dump(&prog3).contains("(. (. (. x 0) 0) 1)"));

    if let Some(ruchy_bin) = find_ruchy_binary() {
        let report = compare_with_ruchy_binary(&ruchy_bin, &[("chained_tuple_index", src)])
            .expect("differential check on chained tuple indexing");
        assert!(report.is_clean(), "{report}");
        assert_eq!(report.agreed_accept, 1);
    }
}

#[test]
fn nesting_limit_is_not_overcounted_and_chain_does_not_sum_siblings() {
    // 150 nested parens must PASS (single-counted, well below MAX_NESTING=200).
    let ok_expr = format!(
        "def main : Int := {}1{}\n",
        "(".repeat(150),
        ")".repeat(150)
    );
    parse_program(&ok_expr).expect("150 nested expression parens must pass");

    let ok_type = format!(
        "def f (x : {}Int{}) : Int := x\n",
        "(".repeat(150),
        ")".repeat(150)
    );
    parse_program(&ok_type).expect("150 nested type parens must pass");

    let ok_pat = format!(
        "def main : Int := match 1 | {}_ {} => 0\n",
        "(".repeat(150),
        ")".repeat(150)
    );
    parse_program(&ok_pat).expect("150 nested pattern parens must pass");

    // 201 nested parens must FAIL with LimitExceeded.
    let bad_expr = format!(
        "def main : Int := {}1{}\n",
        "(".repeat(MAX_NESTING + 1),
        ")".repeat(MAX_NESTING + 1)
    );
    assert_eq!(
        parse_program(&bad_expr).unwrap_err().kind,
        ErrorKind::LimitExceeded
    );

    // 1,001-element list with chain-1 expressions must PASS (no sibling summing).
    let mut wide_list = String::from("def main : Vec Int ? := [");
    for i in 0..1001 {
        if i > 0 {
            wide_list.push_str(", ");
        }
        wide_list.push_str("a + 1");
    }
    wide_list.push_str("]\n");
    parse_program(&wide_list).expect("1001-element list must not hit MAX_CHAIN");

    // >1,000-step assignment place must FAIL with LimitExceeded.
    let mut long_place = String::from("def main : Int :=\n  x");
    for _ in 0..=(MAX_CHAIN + 5) {
        long_place.push_str(".a");
    }
    long_place.push_str(" := 1\n  0\n");
    assert_eq!(
        parse_program(&long_place).unwrap_err().kind,
        ErrorKind::LimitExceeded
    );
}

#[test]
fn oracle_anti_vacuity_dump_mismatch_and_broken_binary_rejection() {
    // Empty report is never clean (anti-vacuity).
    assert!(!OracleReport::default().is_clean());
    let empty_report = compare_corpus(&[], run_oracle);
    assert!(!empty_report.is_clean());

    // Canonical dump mismatch is detected when reference provides a differing dump.
    let mismatch = compare_program("dump_diff", "def main : Int := 1\n", |_| {
        ParserOutcome::Accept {
            dump: Some("(program (different))".to_string()),
        }
    });
    match mismatch {
        CaseOutcome::Diverged(d) => assert_eq!(d.kind, DivergenceKind::CanonicalDumpMismatch),
        other => panic!("expected CanonicalDumpMismatch, got {other:?}"),
    }

    // A non-ruchy binary like /bin/false must fail canary with Io error, never AgreedReject.
    let false_bin = Path::new("/bin/false");
    if false_bin.is_file() {
        let err = compare_with_ruchy_binary(false_bin, &[("bad", "def main : Int 0\n")])
            .expect_err("/bin/false must fail canary");
        assert_eq!(err.kind, ErrorKind::Io);
    }

    // /bin/true accepts everything, so the known-bad canary must fail with Io error.
    let true_bin = Path::new("/bin/true");
    if true_bin.is_file() {
        let err =
            verify_ruchy_binary_canary(true_bin).expect_err("/bin/true must fail known-bad canary");
        assert_eq!(err.kind, ErrorKind::Io);
    }

    // Exit code 101 (Rust panic) or 2 (CLI usage error) must return Err(Io) naming the exit code,
    // exit 1 with an anchored panic marker must return Err(Io), and exit 0 with stderr noise
    // must still return Ok(Accept).
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let run_fake = |tag: &str, body: &str| {
            let dir = std::env::temp_dir();
            let pid = std::process::id();
            let tmp = dir.join(format!("ruchy_oracle_fake_{pid}_{tag}.tmp"));
            let script = dir.join(format!("ruchy_oracle_fake_{pid}_{tag}.sh"));
            std::fs::write(&tmp, body).expect("write fake bin");
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))
                .expect("chmod fake bin");
            std::fs::rename(&tmp, &script).expect("rename fake bin");
            let mut res = run_ruchy_check_binary(&script, "def main : Int := 0\n");
            for _ in 0..5 {
                match &res {
                    Err(e) if e.message.contains("Text file busy") => {
                        std::thread::sleep(std::time::Duration::from_millis(5));
                        res = run_ruchy_check_binary(&script, "def main : Int := 0\n");
                    }
                    _ => break,
                }
            }
            let _ = std::fs::remove_file(&script);
            res
        };

        for code in [2u8, 101u8] {
            let err = run_fake(
                &format!("exit_{code}"),
                &format!("#!/bin/sh\nexit {code}\n"),
            )
            .expect_err("exit 2/101 must fail with Io error");
            assert_eq!(err.kind, ErrorKind::Io);
            assert!(
                err.message.contains(&format!("status {code}")),
                "expected status {code} in error, got: {}",
                err.message
            );
        }

        let err = run_fake(
            "panic1",
            "#!/bin/sh\necho \"thread 'main' panicked at src/main.rs:1\" >&2\nexit 1\n",
        )
        .expect_err("exit 1 + anchored panic marker must fail with Io error");
        assert_eq!(err.kind, ErrorKind::Io);
        assert!(err.message.contains("panicked"), "got: {}", err.message);

        let res = run_fake(
            "ok0",
            "#!/bin/sh\necho \"thread 'main' panicked at note\" >&2\nexit 0\n",
        );
        assert!(
            res.expect("exit 0 must not false-positive panic")
                .is_accept(),
            "exit 0 must be Accept"
        );
    }
}

#[test]
fn multiplicative_nesting_times_chain_is_capped_by_ast_height() {
    // Nested parenthesized 600-arrow type chains (height > 1000, nesting <= 200):
    // must be rejected cleanly with LimitExceeded (no stack overflow in dump or Drop).
    let half_arrows = "Int -> ".repeat(600);
    let nested_arrows = format!("def f : {half_arrows}({half_arrows}Int) := 0\n");
    let err = parse_program(&nested_arrows).expect_err("nested arrow chain must fail");
    assert_eq!(err.kind, ErrorKind::LimitExceeded, "got {err}");

    // Nested parenthesized + chains (10 parens * 120 adds = height 1200 > MAX_CHAIN):
    let mut nested_adds = String::from("1");
    for _ in 0..10 {
        let mut layer = format!("({nested_adds})");
        for _ in 0..120 {
            layer.push_str(" + 1");
        }
        nested_adds = layer;
    }
    let add_prog = format!("def main : Int := {nested_adds}\n");
    let err = parse_program(&add_prog).expect_err("nested additive chain must fail");
    assert_eq!(err.kind, ErrorKind::LimitExceeded, "got {err}");

    // Nested parenthesized postfix field chains (10 parens * 120 `.a` = height 1200):
    let mut nested_dots = String::from("x");
    for _ in 0..10 {
        let mut layer = format!("({nested_dots})");
        for _ in 0..120 {
            layer.push_str(".a");
        }
        nested_dots = layer;
    }
    let dot_prog = format!("def main : Int := {nested_dots}\n");
    let err = parse_program(&dot_prog).expect_err("nested postfix chain must fail");
    assert_eq!(err.kind, ErrorKind::LimitExceeded, "got {err}");

    // Stmt::Assign must propagate PlaceStep::Index(ix) height (no height reset):
    // 998 adds (height 998 <= 1000) inside `a[...]` + Assign (999) + Block (1000) + If (1001 > 1000).
    let mut deep_ix = String::from("1");
    for _ in 0..998 {
        deep_ix.push_str(" + 1");
    }
    let assign_height_prog =
        format!("def main : Int :=\n  if true then\n    a[{deep_ix}] := 0\n    0\n  else 0\n");
    let err = parse_program(&assign_height_prog)
        .expect_err("assign index height must propagate to enclosing expression");
    assert_eq!(err.kind, ErrorKind::LimitExceeded, "got {err}");

    // LimitExceeded inside a place index must propagate directly.
    let mut over_ix = String::from("1");
    for _ in 0..=(MAX_CHAIN + 5) {
        over_ix.push_str(" + 1");
    }
    let assign_over_ix = format!("def main : Int :=\n  a[{over_ix}] := 0\n  0\n");
    let err = parse_program(&assign_over_ix)
        .expect_err("LimitExceeded inside place index must be refused");
    assert_eq!(err.kind, ErrorKind::LimitExceeded, "got {err}");
}

#[test]
fn ebnf_escaped_quotes_and_exact_depth_boundary() {
    // Escaped quotes inside EBNF terminals must not confuse comment stripping.
    let escaped_1 = "q ::= \"\\\"\" (* comment *)\n";
    let g1 = parse_ebnf(escaped_1).expect("escaped quote before comment must parse");
    g1.validate().expect("valid grammar");

    let escaped_2 = "q ::= \"\\\"(*\"\n";
    let g2 = parse_ebnf(escaped_2).expect("escaped quote before (* inside terminal must parse");
    g2.validate().expect("valid grammar");

    // Backslash-newline inside an EBNF terminal must be rejected cleanly.
    let escaped_nl = "a ::= \"\\\n\" (* comment *)\n";
    assert_eq!(
        parse_ebnf(escaped_nl).unwrap_err().kind,
        ErrorKind::GrammarSpec
    );

    // Exact MAX_EBNF_DEPTH boundary: 64 passes, 65 fails.
    let ok_64 = format!(
        "a ::= {}\"x\"{}\n",
        "(".repeat(MAX_EBNF_DEPTH),
        ")".repeat(MAX_EBNF_DEPTH)
    );
    parse_ebnf(&ok_64).expect("MAX_EBNF_DEPTH (64) must pass");

    let fail_65 = format!(
        "a ::= {}\"x\"{}\n",
        "(".repeat(MAX_EBNF_DEPTH + 1),
        ")".repeat(MAX_EBNF_DEPTH + 1)
    );
    assert_eq!(
        parse_ebnf(&fail_65).unwrap_err().kind,
        ErrorKind::LimitExceeded
    );
}

#[test]
fn nesting_limit_boundaries_for_types_patterns_loops_and_mixed_dot_syntax() {
    // MAX_NESTING + 1 on types, patterns, and loops must fail with LimitExceeded.
    let bad_type = format!(
        "def f (x : {}Int{}) : Int := x\n",
        "(".repeat(MAX_NESTING + 1),
        ")".repeat(MAX_NESTING + 1)
    );
    assert_eq!(
        parse_program(&bad_type).unwrap_err().kind,
        ErrorKind::LimitExceeded
    );

    let bad_pat = format!(
        "def main : Int := match 1 | {}_ {} => 0\n",
        "(".repeat(MAX_NESTING + 1),
        ")".repeat(MAX_NESTING + 1)
    );
    assert_eq!(
        parse_program(&bad_pat).unwrap_err().kind,
        ErrorKind::LimitExceeded
    );

    let mut bad_loop = String::from("def main : Int :=\n  ");
    for _ in 0..=(MAX_NESTING + 1) {
        bad_loop.push_str("for i in 0..1 do ");
    }
    bad_loop.push_str("0\n");
    assert_eq!(
        parse_program(&bad_loop).unwrap_err().kind,
        ErrorKind::LimitExceeded
    );

    // Chained tuple indexing combined with floats and ranges.
    let mixed = "\
def main : f64 :=
  let p := ((0, 1), 2)
  let mut acc := 0.5
  for i in p.0.0..10 do
    acc := acc + 1.0
  for j in 0..10 do
    acc := acc + 0.5
  acc
";
    parse_program(mixed).expect("chained tuple index + floats + ranges must parse");
    if let Some(ruchy_bin) = find_ruchy_binary() {
        let report = compare_with_ruchy_binary(&ruchy_bin, &[("mixed_dot_float_range", mixed)])
            .expect("differential check on mixed dot/float/range");
        assert!(report.is_clean(), "{report}");
        assert_eq!(report.agreed_accept, 1);
    }
}
