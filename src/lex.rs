//! Lexer. Turns source text into tokens, with layout tokens
//! (`Newline`, `Indent`, `Dedent`) taken from indentation.
//!
//! Layout rules:
//! - blank lines and `--` comments produce nothing;
//! - inside `(`, `[` or `{` there is no layout;
//! - `[` directly after a name, a number, `)`, `]`, `}`, `?` or a string is
//!   the index bracket `#[`; anywhere else, also after a keyword, it opens
//!   a list;
//! - a line that starts with one of the symbols in `CONTINUES` continues
//!   the previous line. `|` and `-` are not among them: `|` starts a match
//!   arm and `-` may start a negative number.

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
    /// Identifier that does not start with an upper-case letter: it starts
    /// with another letter, or with `_` followed by a letter, a digit or `_`.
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
];

/// Longest first, so that `:=` wins over `:`.
const SYMBOLS: &[&str] = &[
    ":=", "=>", "->", "|>", "||", "&&", "==", "!=", "<=", ">=", "..", ":", "|", "<", ">", "+", "-",
    "*", "/", "%", "!", ".", ",", "(", ")", "[", "]", "{", "}", "?", "_", "⟨", "⟩",
];

/// Symbols that continue the previous line when they start a line.
const CONTINUES: &[&str] = &[
    "|>", "||", "&&", "==", "!=", "<=", ">=", "<", ">", "+", "*", "/", "%", ".", "=>", "->",
];

/// The keyword or symbol with this spelling, for a skin that writes
/// tokens itself. `#[` is the bracket that opens an index.
pub(crate) fn spelled(s: &str) -> Option<&'static str> {
    let all = KEYWORDS.iter().chain(SYMBOLS).chain(&["#["]);
    all.copied().find(|k| *k == s)
}

pub fn lex(src: &str) -> Result<Vec<(Tok, Pos)>, Error> {
    let mut st = Layout {
        out: Vec::new(),
        indents: vec![0],
        open: Vec::new(),
        eol: Pos { line: 1, col: 1 },
    };
    for (ln, line) in src.lines().enumerate() {
        if ln == 0 && line.starts_with("#!") {
            continue;
        }
        st.line(line, ln as u32 + 1)?;
    }
    if let Some(pos) = st.open.first() {
        return Err(Error::at(*pos, "unclosed bracket"));
    }
    let end = st.eol;
    if !st.out.is_empty() {
        st.out.push((Tok::Newline, end));
    }
    st.close_blocks(0, end);
    st.out.push((Tok::Eof, end));
    Ok(st.out)
}

struct Layout {
    out: Vec<(Tok, Pos)>,
    /// Indentation of each open block.
    indents: Vec<u32>,
    /// Positions of the brackets that are still open.
    open: Vec<Pos>,
    /// Just past the last token of the last line that had one.
    eol: Pos,
}

impl Layout {
    /// Lexes one source line, with the layout tokens that come before it.
    fn line(&mut self, line: &str, line_no: u32) -> Result<(), Error> {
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
        if self.out.is_empty() && indent != 0 {
            return Err(Error::at(pos, "the first line must not be indented"));
        }
        // Most lines differ from each of them in the first byte.
        let first = body.as_bytes()[0];
        let starts = |op: &&str| op.as_bytes()[0] == first && body.starts_with(*op);
        let continues = CONTINUES.iter().any(starts) && !body.starts_with("..");
        if self.open.is_empty() && !continues && !self.out.is_empty() {
            self.layout(indent, pos)?;
        }
        self.tokens(body, line_no, indent)
    }

    /// Emits the layout tokens for a new logical line at `indent`.
    fn layout(&mut self, indent: u32, pos: Pos) -> Result<(), Error> {
        self.out.push((Tok::Newline, self.eol));
        let top = self.indents.last().copied().unwrap_or(0);
        if indent > top {
            self.indents.push(indent);
            self.out.push((Tok::Indent, pos));
            return Ok(());
        }
        self.close_blocks(indent, pos);
        if indent != self.indents.last().copied().unwrap_or(0) {
            return Err(Error::at(pos, "indentation matches no enclosing block"));
        }
        Ok(())
    }

    /// Closes every open block that is indented deeper than `indent`.
    fn close_blocks(&mut self, indent: u32, pos: Pos) {
        while self.indents.len() > 1 && indent < self.indents.last().copied().unwrap_or(0) {
            self.indents.pop();
            self.out.push((Tok::Dedent, pos));
            self.out.push((Tok::Newline, pos));
        }
    }

    /// The tokens of one line, without layout.
    fn tokens(&mut self, body: &str, line: u32, indent: u32) -> Result<(), Error> {
        let mut chars = Vec::with_capacity(body.len());
        chars.extend(body.chars());
        let mut i = 0usize;
        while i < chars.len() {
            let c = chars[i];
            let pos = Pos {
                line,
                col: indent + i as u32 + 1,
            };
            if c == ' ' {
                i += 1;
                continue;
            }
            if c == '-' && chars.get(i + 1) == Some(&'-') {
                break;
            }
            i = if c.is_ascii_digit() {
                lex_number(&chars, i, pos, &mut self.out)?
            } else if c == '"' {
                lex_string(&chars, i, pos, &mut self.out)?
            } else if starts_word(&chars, i) {
                lex_word(&chars, i, pos, &mut self.out)
            } else {
                self.symbol(&chars, i, pos)?
            };
            self.eol = Pos {
                line,
                col: indent + i as u32 + 1,
            };
        }
        Ok(())
    }

    fn symbol(&mut self, chars: &[char], i: usize, pos: Pos) -> Result<usize, Error> {
        let Some(sym) = SYMBOLS.iter().find(|s| begins(&chars[i..], s)) else {
            return Err(Error::at(
                pos,
                format!("unexpected character `{}`", chars[i]),
            ));
        };
        // Glued to the end of a postfix: no space, and the token before is
        // a name, a literal or a closing symbol. A keyword is none of these.
        let glued = i > 0
            && !chars[i - 1].is_whitespace()
            && matches!(
                self.out.last(),
                Some((
                    Tok::Lower(_)
                        | Tok::Upper(_)
                        | Tok::Int(_)
                        | Tok::Float(_)
                        | Tok::Str(_)
                        | Tok::Sym(")" | "]" | "}" | "?"),
                    _
                ))
            );
        let sym: &'static str = if *sym == "[" && glued { "#[" } else { sym };
        if matches!(sym, "(" | "[" | "#[" | "{") {
            self.open.push(pos);
        } else if matches!(sym, ")" | "]" | "}") && self.open.pop().is_none() {
            return Err(Error::at(pos, format!("unmatched `{sym}`")));
        }
        self.out.push((Tok::Sym(sym), pos));
        Ok(i + sym.trim_start_matches('#').chars().count())
    }
}

/// Whether `chars` start with those of `s`.
fn begins(chars: &[char], s: &str) -> bool {
    let mut chars = chars.iter();
    s.chars().all(|c| chars.next() == Some(&c))
}

fn starts_word(chars: &[char], i: usize) -> bool {
    chars[i].is_alphabetic() || (chars[i] == '_' && chars.get(i + 1).is_some_and(|n| is_ident(*n)))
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

/// True when the digits at `i` follow a single `.`, as in `t.0.1`: they are
/// then a tuple position, never the start of a float.
fn after_dot(chars: &[char], i: usize) -> bool {
    i > 0 && chars[i - 1] == '.' && !(i > 1 && chars[i - 2] == '.')
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Where a float that has its integer digits before `i` ends; `i` itself
/// when no fraction or exponent follows.
/// The float a literal names, unless it is too large for an f64.
fn finite(text: &str) -> Option<f64> {
    text.parse::<f64>().ok().filter(|x| x.is_finite())
}

fn float_end(chars: &[char], mut i: usize) -> usize {
    let digits = |from: usize| {
        chars[from..]
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .count()
    };
    if chars.get(i) == Some(&'.') && digits(i + 1) > 0 {
        i += 1 + digits(i + 1);
    }
    if matches!(chars.get(i), Some('e' | 'E')) {
        let sign = usize::from(matches!(chars.get(i + 1), Some('+' | '-')));
        let from = (i + 1 + sign).min(chars.len());
        if digits(from) > 0 {
            i = from + digits(from);
        }
    }
    i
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
    // `1.5` is a float; `1..n`, `xs.0` and the `0` in `t.0.1` are not.
    let float = !after_dot(chars, start) && {
        let end = float_end(chars, i);
        let longer = end > i;
        i = end;
        longer
    };
    if chars.get(i).is_some_and(|c| is_ident(*c)) {
        return Err(Error::at(pos, "letters directly after a number"));
    }
    let text: String = chars[start..i].iter().filter(|c| **c != '_').collect();
    let tok = if float {
        Tok::Float(finite(&text).ok_or_else(|| Error::at(pos, "float literal exceeds f64"))?)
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
        assert_eq!(lex("1e400").unwrap_err().msg, "float literal exceeds f64");
        assert_eq!(toks("1e308")[0], Tok::Float(1e308));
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
        let open = lex("f (a\n  b").unwrap_err();
        assert_eq!((open.pos.line, open.pos.col), (1, 3));
        let stray = lex("a )").unwrap_err();
        assert_eq!((stray.pos.line, stray.pos.col), (1, 3));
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

    #[test]
    fn index_bracket_glues_after_every_postfix_end() {
        for src in [
            "x[0]",
            "f(x)[0]",
            "a[0][1]",
            "p?[0]",
            "{x := 1}[0]",
            "\"s\"[0]",
        ] {
            let t = toks(src);
            assert!(t.contains(&Tok::Sym("#[")), "{src}");
        }
        for src in [
            "f [0]", "[0]", "(f)([0])", "a + [0]", "then[0]", "do[0]", "true[0]", "_[0]",
        ] {
            assert!(!toks(src).contains(&Tok::Sym("#[")), "{src}");
        }
    }

    #[test]
    fn tuple_positions_are_never_floats() {
        assert_eq!(
            toks("t.0.1"),
            vec![
                low("t"),
                Tok::Sym("."),
                Tok::Int(0),
                Tok::Sym("."),
                Tok::Int(1),
                Tok::Newline,
                Tok::Eof
            ]
        );
        assert_eq!(toks("0..1.5")[2], Tok::Float(1.5));
        assert!(lex("x.1e3").is_err());
        assert!(lex("7e").is_err());
    }

    #[test]
    fn line_ends_are_placed_on_the_line_they_end() {
        let t = lex("a +\nb").unwrap();
        // The line break after `+` is where the first line stops.
        let nl = t.iter().find(|(k, _)| *k == Tok::Newline).unwrap();
        assert_eq!((nl.1.line, nl.1.col), (1, 4));
        let eof = t.last().unwrap();
        assert_eq!((eof.1.line, eof.1.col), (2, 2));
    }

    #[test]
    fn shebang_on_line_one_is_skipped_and_preserves_line_numbers() {
        let t = lex("#!/usr/bin/env -S ruchy run\ndef main : Int := 1\n").unwrap();
        assert_eq!(t[0], (Tok::Sym("def"), Pos { line: 2, col: 1 }));
    }

    #[test]
    fn shebang_only_file_lexes_to_eof() {
        let t = lex("#!/usr/bin/env -S ruchy run\n").unwrap();
        assert_eq!(t, vec![(Tok::Eof, Pos { line: 1, col: 1 })]);
    }

    #[test]
    fn indented_or_later_shebang_is_rejected() {
        assert!(lex(" #!/usr/bin/env ruchy\ndef main : Int := 1\n").is_err());
        assert!(lex("\n#!/usr/bin/env ruchy\ndef main : Int := 1\n").is_err());
    }
}
