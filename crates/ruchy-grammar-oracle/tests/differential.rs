//! Comprehensive unit and differential tests for `ruchy-grammar-oracle`.

use ruchy_grammar_oracle::{
    canonical_dump, compare_corpus, compare_program, compare_with_ruchy_binary, lex, parse_ebnf,
    parse_program, run_oracle, CaseOutcome, DivergenceKind, ErrorKind, ParserOutcome, TokenKind,
    MAX_CHAIN, MAX_NESTING,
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
