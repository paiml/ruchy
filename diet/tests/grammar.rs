//! R6: the core grammar file has at most 60 productions, and every
//! keyword it uses is one the lexer knows.

const GRAMMAR: &str = include_str!("../grammar/core.ebnf");

fn productions() -> Vec<&'static str> {
    GRAMMAR
        .lines()
        .filter_map(|l| l.split_once("::=").map(|(name, _)| name.trim()))
        .collect()
}

#[test]
fn at_most_sixty_productions() {
    let n = productions().len();
    assert!(n > 0 && n <= 60, "{n} productions");
}

#[test]
fn production_names_are_unique_and_all_are_used() {
    let names = productions();
    for (i, n) in names.iter().enumerate() {
        assert!(!names[..i].contains(n), "duplicate production {n}");
        assert!(n.chars().all(|c| c.is_ascii_lowercase()), "bad name {n}");
    }
    for n in &names[1..] {
        let used = GRAMMAR
            .lines()
            .filter_map(|l| l.split_once("::="))
            .any(|(_, rhs)| {
                rhs.split(|c: char| !c.is_ascii_lowercase())
                    .any(|w| w == *n)
            });
        assert!(used, "production {n} is never used");
    }
}

#[test]
fn every_word_in_quotes_is_a_lexer_keyword() {
    for (_, rhs) in GRAMMAR.lines().filter_map(|l| l.split_once("::=")) {
        for (i, part) in rhs.split('"').enumerate() {
            if i % 2 == 1 && part.chars().all(|c| c.is_ascii_lowercase()) {
                assert!(
                    ruchy::lex::KEYWORDS.contains(&part),
                    "`{part}` is not a keyword"
                );
            }
        }
    }
}

#[test]
fn every_keyword_appears_in_the_grammar() {
    for k in ruchy::lex::KEYWORDS {
        assert!(
            GRAMMAR.contains(&format!("\"{k}\"")),
            "keyword `{k}` is not in the grammar"
        );
    }
}

#[test]
fn the_spec_examples_parse() {
    let src = "\
def dot (a b : Vec f64 n) : f64 :=
  sum (a * b)

total def fact (n : Nat) : Nat :=
  match n
  | 0 => 1
  | k + 1 => (k + 1) * fact k

tool def classify (text : Str) : Result Label Err
  requires text.len > 0 :=
  model \"sentiment\" |> predict text
";
    let p = ruchy::parse::parse(src).unwrap();
    assert_eq!(p.decls.len(), 3);
}
