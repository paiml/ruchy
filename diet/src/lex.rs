//! Lexer. Turns source text into tokens, with layout tokens
//! (`Newline`, `Indent`, `Dedent`) taken from indentation.
//!
//! Layout rules:
//! - blank lines and `--` comments produce nothing;
//! - inside `(`, `[` or `{` there is no layout;
//! - `[` directly after a name, `)`, `]` or a string is the index bracket `#[`;
//!   after a space it opens a list;
//! - a line that starts with a binary operator other than `|` or `-`
//!   continues the previous line.

use crate::Error;

/// A source position, 1-based.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Pos {
    pub line: u32,
    pub col: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Int(u64),
    Float(f64),
    Str(String),
    /// Identifier starting with a lower-case letter or `_` followed by a letter.
    Lower(String),
    /// Identifier starting with an upper-case letter.
    Upper(String),
    /// Keyword or punctuation, by its spelling.
    Sym(&'static str),
    Newline,
    Indent,
    Dedent,
    Eof,
}

pub const KEYWORDS: &[&str] = &[
    "def", "total", "tool", "type", "let", "mut", "if", "then", "else", "match", "fun", "for",
    "in", "while", "do", "requires", "ensures", "true", "false", "secret",
];

/// Longest first, so that `:=` wins over `:`.
const SYMBOLS: &[&str] = &[
    ":=", "=>", "->", "|>", "||", "&&", "==", "!=", "<=", ">=", "..", ":", "|", "<", ">", "+", "-",
    "*", "/", "%", "!", ".", ",", "(", ")", "[", "]", "{", "}", "?", "_", "⟨", "⟩",
];

/// Operators that continue the previous line when they start a line.
const CONTINUES: &[&str] = &[
    "|>", "||", "&&", "==", "!=", "<=", ">=", "<", ">", "+", "*", "/", "%", ".", "=>", "->",
];

pub fn lex(src: &str) -> Result<Vec<(Tok, Pos)>, Error> {
    let mut out: Vec<(Tok, Pos)> = Vec::new();
    let mut indents: Vec<u32> = vec![0];
    let mut depth = 0u32;
    for (ln, line) in src.lines().enumerate() {
        lex_layout_line(line, ln as u32 + 1, &mut indents, &mut depth, &mut out)?;
    }
    let end = Pos {
        line: src.lines().count() as u32 + 1,
        col: 1,
    };
    if depth != 0 {
        return Err(Error::at(end, "unclosed bracket at end of file"));
    }
    if !out.is_empty() {
        out.push((Tok::Newline, end));
    }
    close_blocks(0, end, &mut indents, &mut out);
    out.push((Tok::Eof, end));
    Ok(out)
}

/// Lexes one source line, with the layout tokens that come before it.
fn lex_layout_line(
    line: &str,
    line_no: u32,
    indents: &mut Vec<u32>,
    depth: &mut u32,
    out: &mut Vec<(Tok, Pos)>,
) -> Result<(), Error> {
    let body = line.trim_start_matches(' ');
    let indent = (line.len() - body.len()) as u32;
    let pos = Pos {
        line: line_no,
        col: indent + 1,
    };
    if body.starts_with('\t') {
        return Err(Error::at(pos, "tab in indentation"));
    }
    if body.is_empty() || body.starts_with("--") {
        return Ok(());
    }
    if out.is_empty() && indent != 0 {
        return Err(Error::at(pos, "the first line must not be indented"));
    }
    let continues = CONTINUES.iter().any(|op| body.starts_with(op)) && !body.starts_with("..");
    if *depth == 0 && !continues && !out.is_empty() {
        layout(indent, pos, indents, out)?;
    }
    lex_line(body, line_no, indent, depth, out)
}

/// Emits the layout tokens for a new logical line at `indent`.
fn layout(
    indent: u32,
    pos: Pos,
    indents: &mut Vec<u32>,
    out: &mut Vec<(Tok, Pos)>,
) -> Result<(), Error> {
    out.push((Tok::Newline, pos));
    let top = indents.last().copied().unwrap_or(0);
    if indent > top {
        indents.push(indent);
        out.push((Tok::Indent, pos));
        return Ok(());
    }
    close_blocks(indent, pos, indents, out);
    if indent != indents.last().copied().unwrap_or(0) {
        return Err(Error::at(pos, "indentation matches no enclosing block"));
    }
    Ok(())
}

/// Closes every open block that is indented deeper than `indent`.
fn close_blocks(indent: u32, pos: Pos, indents: &mut Vec<u32>, out: &mut Vec<(Tok, Pos)>) {
    while indents.len() > 1 && indent < indents.last().copied().unwrap_or(0) {
        indents.pop();
        out.push((Tok::Dedent, pos));
        out.push((Tok::Newline, pos));
    }
}

fn lex_line(
    body: &str,
    line: u32,
    indent: u32,
    depth: &mut u32,
    out: &mut Vec<(Tok, Pos)>,
) -> Result<(), Error> {
    let chars: Vec<char> = body.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        let pos = Pos {
            line,
            col: indent + i as u32 + 1,
        };
        if c == ' ' {
            i += 1;
        } else if c == '-' && chars.get(i + 1) == Some(&'-') {
            break;
        } else if c.is_ascii_digit() {
            i = lex_number(&chars, i, pos, out)?;
        } else if c == '"' {
            i = lex_string(&chars, i, pos, out)?;
        } else if c.is_alphabetic() || (c == '_' && chars.get(i + 1).is_some_and(|n| is_ident(*n)))
        {
            i = lex_word(&chars, i, pos, out);
        } else {
            i = lex_symbol(&chars, i, pos, depth, out)?;
        }
    }
    Ok(())
}

fn lex_word(chars: &[char], start: usize, pos: Pos, out: &mut Vec<(Tok, Pos)>) -> usize {
    let len = chars[start..].iter().take_while(|c| is_ident(**c)).count();
    let word: String = chars[start..start + len].iter().collect();
    let tok = match KEYWORDS.iter().find(|k| **k == word) {
        Some(k) => Tok::Sym(k),
        None if chars[start].is_uppercase() => Tok::Upper(word),
        None => Tok::Lower(word),
    };
    out.push((tok, pos));
    start + len
}

fn lex_symbol(
    chars: &[char],
    i: usize,
    pos: Pos,
    depth: &mut u32,
    out: &mut Vec<(Tok, Pos)>,
) -> Result<usize, Error> {
    let rest: String = chars[i..chars.len().min(i + 2)].iter().collect();
    let Some(sym) = SYMBOLS.iter().find(|s| rest.starts_with(**s)) else {
        return Err(Error::at(
            pos,
            format!("unexpected character `{}`", chars[i]),
        ));
    };
    let glued = i > 0 && (is_ident(chars[i - 1]) || matches!(chars[i - 1], ')' | ']' | '"'));
    let sym: &'static str = if *sym == "[" && glued { "#[" } else { sym };
    if matches!(sym, "(" | "[" | "#[" | "{") {
        *depth += 1;
    } else if matches!(sym, ")" | "]" | "}") {
        *depth = depth
            .checked_sub(1)
            .ok_or_else(|| Error::at(pos, format!("unmatched `{sym}`")))?;
    }
    out.push((Tok::Sym(sym), pos));
    Ok(i + sym.trim_start_matches('#').chars().count())
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn lex_number(
    chars: &[char],
    mut i: usize,
    pos: Pos,
    out: &mut Vec<(Tok, Pos)>,
) -> Result<usize, Error> {
    let start = i;
    while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '_') {
        i += 1;
    }
    let mut float = false;
    // `1.5` is a float; `1..n` and `xs.0` are not.
    if chars.get(i) == Some(&'.') && chars.get(i + 1).is_some_and(char::is_ascii_digit) {
        float = true;
        i += 1;
        while i < chars.len() && chars[i].is_ascii_digit() {
            i += 1;
        }
    }
    if matches!(chars.get(i), Some('e' | 'E')) {
        let mut j = i + 1;
        if matches!(chars.get(j), Some('+' | '-')) {
            j += 1;
        }
        if chars.get(j).is_some_and(char::is_ascii_digit) {
            float = true;
            i = j;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
        }
    }
    if chars.get(i).is_some_and(|c| is_ident(*c)) {
        return Err(Error::at(pos, "letters directly after a number"));
    }
    let text: String = chars[start..i].iter().filter(|c| **c != '_').collect();
    let tok = if float {
        Tok::Float(
            text.parse()
                .map_err(|_| Error::at(pos, "malformed float literal"))?,
        )
    } else {
        Tok::Int(
            text.parse()
                .map_err(|_| Error::at(pos, "integer literal exceeds 64 bits"))?,
        )
    };
    out.push((tok, pos));
    Ok(i)
}

fn lex_string(
    chars: &[char],
    mut i: usize,
    pos: Pos,
    out: &mut Vec<(Tok, Pos)>,
) -> Result<usize, Error> {
    let mut s = String::new();
    i += 1;
    loop {
        match chars.get(i) {
            None => return Err(Error::at(pos, "string not closed on its line")),
            Some('"') => break,
            Some('\\') => {
                let e = match chars.get(i + 1) {
                    Some('n') => '\n',
                    Some('t') => '\t',
                    Some('r') => '\r',
                    Some('0') => '\0',
                    Some('\\') => '\\',
                    Some('"') => '"',
                    _ => return Err(Error::at(pos, "unknown escape in string")),
                };
                s.push(e);
                i += 2;
            }
            Some(c) => {
                s.push(*c);
                i += 1;
            }
        }
    }
    out.push((Tok::Str(s), pos));
    Ok(i + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toks(src: &str) -> Vec<Tok> {
        lex(src).unwrap().into_iter().map(|(t, _)| t).collect()
    }

    fn low(s: &str) -> Tok {
        Tok::Lower(s.to_string())
    }

    #[test]
    fn empty_source_is_only_eof() {
        assert_eq!(toks(""), vec![Tok::Eof]);
        assert_eq!(toks("\n  \n-- note\n"), vec![Tok::Eof]);
    }

    #[test]
    fn words_numbers_and_symbols() {
        assert_eq!(
            toks("def f (x : Int) : Int := x + 1"),
            vec![
                Tok::Sym("def"),
                low("f"),
                Tok::Sym("("),
                low("x"),
                Tok::Sym(":"),
                Tok::Upper("Int".into()),
                Tok::Sym(")"),
                Tok::Sym(":"),
                Tok::Upper("Int".into()),
                Tok::Sym(":="),
                low("x"),
                Tok::Sym("+"),
                Tok::Int(1),
                Tok::Newline,
                Tok::Eof
            ]
        );
    }

    #[test]
    fn numbers() {
        assert_eq!(toks("1_000")[0], Tok::Int(1000));
        assert_eq!(toks("1.5")[0], Tok::Float(1.5));
        assert_eq!(toks("2e3")[0], Tok::Float(2000.0));
        assert_eq!(toks("1.5e-1")[0], Tok::Float(0.15));
        assert_eq!(toks("0..n")[..3], [Tok::Int(0), Tok::Sym(".."), low("n")]);
        assert_eq!(toks("t.0")[..3], [low("t"), Tok::Sym("."), Tok::Int(0)]);
        assert!(lex("12ab").is_err());
        assert!(lex("99999999999999999999").is_err());
    }

    #[test]
    fn strings_and_escapes() {
        assert_eq!(toks(r#""a\n\"b\\""#)[0], Tok::Str("a\n\"b\\".into()));
        assert!(lex("\"open").is_err());
        assert!(lex(r#""\q""#).is_err());
    }

    #[test]
    fn layout_indent_and_dedent() {
        let t = toks("a\n  b\n  c\nd");
        assert_eq!(
            t,
            vec![
                low("a"),
                Tok::Newline,
                Tok::Indent,
                low("b"),
                Tok::Newline,
                low("c"),
                Tok::Newline,
                Tok::Dedent,
                Tok::Newline,
                low("d"),
                Tok::Newline,
                Tok::Eof
            ]
        );
    }

    #[test]
    fn layout_closes_open_blocks_at_eof() {
        let t = toks("a\n  b\n    c");
        let dedents = t.iter().filter(|t| **t == Tok::Dedent).count();
        let indents = t.iter().filter(|t| **t == Tok::Indent).count();
        assert_eq!((indents, dedents), (2, 2));
        assert_eq!(t.last(), Some(&Tok::Eof));
    }

    #[test]
    fn no_layout_inside_brackets() {
        let t = toks("f (a,\n     b)\ng");
        assert!(!t.contains(&Tok::Indent));
        assert_eq!(t.iter().filter(|t| **t == Tok::Newline).count(), 2);
    }

    #[test]
    fn leading_operator_continues_the_line() {
        let t = toks("a\n  |> f\n  + 1\nb");
        assert!(!t.contains(&Tok::Indent));
        assert_eq!(t.iter().filter(|t| **t == Tok::Newline).count(), 2);
    }

    #[test]
    fn match_bar_and_minus_start_new_lines() {
        let t = toks("match n\n| 0 => 1\n| _ => 2");
        assert_eq!(t.iter().filter(|t| **t == Tok::Newline).count(), 3);
        let t = toks("a\n-1");
        assert_eq!(t.iter().filter(|t| **t == Tok::Newline).count(), 2);
    }

    #[test]
    fn comments_are_dropped() {
        assert_eq!(
            toks("a -- note\nb"),
            vec![low("a"), Tok::Newline, low("b"), Tok::Newline, Tok::Eof]
        );
    }

    #[test]
    fn errors_carry_positions() {
        let e = lex("a\n   b\n  c").unwrap_err();
        assert_eq!(e.pos.line, 3);
        assert!(lex("\tx").is_err());
        assert!(lex("  x").is_err());
        assert!(lex("a)").is_err());
        assert!(lex("(a").is_err());
        assert!(lex("a # b").is_err());
    }

    #[test]
    fn index_bracket_is_glued() {
        assert_eq!(toks("xs[0]")[1], Tok::Sym("#["));
        assert_eq!(toks("f [0]")[1], Tok::Sym("["));
        assert_eq!(toks("(a)[0]")[3], Tok::Sym("#["));
        assert_eq!(toks("[[1]]")[..2], [Tok::Sym("["), Tok::Sym("[")]);
    }

    #[test]
    fn keywords_and_wildcard() {
        assert_eq!(toks("_")[0], Tok::Sym("_"));
        assert_eq!(toks("_x")[0], low("_x"));
        for k in KEYWORDS {
            assert_eq!(toks(k)[0], Tok::Sym(k));
        }
        assert_eq!(toks("⟨n, v⟩")[0], Tok::Sym("⟨"));
    }
}
