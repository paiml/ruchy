//! R6: corpus programs have at least 30% fewer lexical tokens than the
//! same programs in the old brace/semicolon grammar (`v5.0.0-beta.3`),
//! counting lexical tokens only (no indent, dedent or newline tokens).

use ruchy::lex::{lex, Tok};
use std::fs;
use std::path::PathBuf;

fn corpus_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("corpus")
}

/// Counts lexical tokens of a 5.0 program, excluding layout tokens.
fn count_new(src: &str) -> usize {
    lex(src)
        .expect("lex 5.0")
        .into_iter()
        .filter(|(tok, _)| !matches!(tok, Tok::Newline | Tok::Indent | Tok::Dedent | Tok::Eof))
        .count()
}

fn skip_line_comment(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && b[i] != b'\n' {
        i += 1;
    }
    i
}

fn skip_string(b: &[u8], mut i: usize) -> usize {
    i += 1;
    while i < b.len() && b[i] != b'"' {
        i += if b[i] == b'\\' { 2 } else { 1 };
    }
    (i + 1).min(b.len())
}

fn skip_ident(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
        i += 1;
    }
    i
}

fn skip_number(b: &[u8], i: usize) -> usize {
    let mut j = skip_ident(b, i);
    if b.get(j) == Some(&b'.') && b.get(j + 1).is_some_and(u8::is_ascii_digit) {
        j = skip_ident(b, j + 1);
    }
    j
}

fn is_two_char_op(pair: Option<&[u8]>) -> bool {
    matches!(
        pair,
        Some(
            b"->"
                | b"=>"
                | b"::"
                | b".."
                | b"=="
                | b"!="
                | b"<="
                | b">="
                | b"+="
                | b"-="
                | b"*="
                | b"/="
                | b"&&"
                | b"||"
        )
    )
}

/// Counts lexical tokens of a brace/semicolon old-grammar (beta.3/Rust)
/// program, excluding whitespace and comments.
fn count_old(src: &str) -> usize {
    let b = src.as_bytes();
    let (mut i, mut count) = (0, 0);
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_whitespace() {
            i += 1;
        } else if c == b'/' && b.get(i + 1) == Some(&b'/') {
            i = skip_line_comment(b, i);
        } else if c == b'"' {
            i = skip_string(b, i);
            count += 1;
        } else if c.is_ascii_alphabetic() || c == b'_' {
            i = skip_ident(b, i);
            count += 1;
        } else if c.is_ascii_digit() {
            i = skip_number(b, i);
            count += 1;
        } else {
            i += if is_two_char_op(b.get(i..i + 2)) {
                2
            } else {
                1
            };
            count += 1;
        }
    }
    count
}

#[test]
fn corpus_uses_at_least_thirty_percent_fewer_lexical_tokens() {
    let (mut new_total, mut old_total, mut compared) = (0usize, 0usize, 0usize);

    for entry in fs::read_dir(corpus_dir()).expect("corpus") {
        let path = entry.expect("entry").path();
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let stem = path.file_stem().unwrap().to_str().unwrap();
        let new_src = fs::read_to_string(corpus_dir().join(format!("{stem}.ruchy"))).expect("new");
        let old_src = fs::read_to_string(&path).expect("old");
        let (n, o) = (count_new(&new_src), count_old(&old_src));
        assert!(n > 0 && o > 0, "{stem}");
        new_total += n;
        old_total += o;
        compared += 1;
    }

    assert!(compared >= 7, "expected >= 7 corpus pairs, got {compared}");
    let reduction = 1.0 - (new_total as f64 / old_total as f64);
    assert!(
        reduction >= 0.30,
        "R6 token reduction {:.1}% < 30% ({new_total} new vs {old_total} old across {compared} programs)",
        reduction * 100.0
    );
}
