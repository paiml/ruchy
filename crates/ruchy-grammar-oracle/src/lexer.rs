//! Independent indentation-aware lexer for the Ruchy terse grammar
//! (`grammar/core.ebnf`).

use crate::error::{OracleError, Pos};

/// Reserved keywords from `grammar/core.ebnf`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keyword {
    Def,
    Total,
    Tool,
    Type,
    Let,
    Mut,
    If,
    Then,
    Else,
    Match,
    Fun,
    For,
    In,
    While,
    Do,
    Requires,
    Ensures,
    True,
    False,
    Secret,
    Declassify,
}

impl Keyword {
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "def" => Some(Self::Def),
            "total" => Some(Self::Total),
            "tool" => Some(Self::Tool),
            "type" => Some(Self::Type),
            "let" => Some(Self::Let),
            "mut" => Some(Self::Mut),
            "if" => Some(Self::If),
            "then" => Some(Self::Then),
            "else" => Some(Self::Else),
            "match" => Some(Self::Match),
            "fun" => Some(Self::Fun),
            "for" => Some(Self::For),
            "in" => Some(Self::In),
            "while" => Some(Self::While),
            "do" => Some(Self::Do),
            "requires" => Some(Self::Requires),
            "ensures" => Some(Self::Ensures),
            "true" => Some(Self::True),
            "false" => Some(Self::False),
            "secret" => Some(Self::Secret),
            "declassify" => Some(Self::Declassify),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Def => "def",
            Self::Total => "total",
            Self::Tool => "tool",
            Self::Type => "type",
            Self::Let => "let",
            Self::Mut => "mut",
            Self::If => "if",
            Self::Then => "then",
            Self::Else => "else",
            Self::Match => "match",
            Self::Fun => "fun",
            Self::For => "for",
            Self::In => "in",
            Self::While => "while",
            Self::Do => "do",
            Self::Requires => "requires",
            Self::Ensures => "ensures",
            Self::True => "true",
            Self::False => "false",
            Self::Secret => "secret",
            Self::Declassify => "declassify",
        }
    }
}

/// Punctuation and operator symbols from `grammar/core.ebnf`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Symbol {
    ColonEq,
    FatArrow,
    Arrow,
    PipeGt,
    OrOr,
    AndAnd,
    EqEq,
    BangEq,
    Le,
    Ge,
    DotDot,
    Colon,
    Pipe,
    Lt,
    Gt,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Bang,
    Dot,
    Comma,
    LParen,
    RParen,
    LBrack,
    RBrack,
    LBrace,
    RBrace,
    Question,
    Underscore,
    LAngle,
    RAngle,
}

impl Symbol {
    #[must_use]
    pub const fn continues_line(self) -> bool {
        matches!(
            self,
            Self::PipeGt
                | Self::OrOr
                | Self::AndAnd
                | Self::EqEq
                | Self::BangEq
                | Self::Le
                | Self::Ge
                | Self::Lt
                | Self::Gt
                | Self::Plus
                | Self::Star
                | Self::Slash
                | Self::Percent
                | Self::Dot
                | Self::FatArrow
                | Self::Arrow
        )
    }
}

/// Token payload.
#[derive(Clone, Debug, PartialEq)]
pub enum TokenKind {
    Int(u64),
    Float(f64),
    Str(String),
    Lower(String),
    Upper(String),
    Kw(Keyword),
    Sym(Symbol),
    /// `[` directly adjacent to the end of a postfix expression (`xs[i]`).
    IxOpen,
    Newline,
    Indent,
    Dedent,
    Eof,
}

impl TokenKind {
    #[must_use]
    pub const fn ends_postfix(&self) -> bool {
        matches!(
            self,
            Self::Lower(_)
                | Self::Upper(_)
                | Self::Int(_)
                | Self::Float(_)
                | Self::Str(_)
                | Self::Sym(Symbol::RParen | Symbol::RBrack | Symbol::RBrace | Symbol::Question)
        )
    }
}

/// A token with its 1-based source position.
#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub pos: Pos,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Bracket {
    Paren,
    Brack,
    Brace,
}

/// Lexes Ruchy terse source text into a stream of layout-aware tokens ending with `TokenKind::Eof`.
pub fn lex(src: &str) -> Result<Vec<Token>, OracleError> {
    let mut out: Vec<Token> = Vec::new();
    let mut indents: Vec<u32> = vec![0];
    let mut brackets: Vec<(Bracket, Pos)> = Vec::new();
    let mut last_pos = Pos { line: 1, col: 1 };

    for (idx, raw_line) in src.lines().enumerate() {
        let line_no = (idx + 1) as u32;
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let Some(indent_bytes) = scan_indent(line, line_no)? else {
            continue;
        };
        let line_tokens = lex_line_tokens(line, indent_bytes, line_no)?;
        if line_tokens.is_empty() {
            continue;
        }
        let line_start_pos = Pos {
            line: line_no,
            col: (indent_bytes as u32) + 1,
        };
        if brackets.is_empty() {
            emit_layout(
                &mut out,
                &mut indents,
                indent_bytes as u32,
                line_start_pos,
                last_pos,
                starts_continuation(&line_tokens[0]),
            )?;
        }
        for tok in line_tokens {
            track_bracket(&mut brackets, &tok)?;
            last_pos = tok.pos;
            out.push(tok);
        }
    }

    if let Some((_, open_pos)) = brackets.first() {
        return Err(OracleError::lex(*open_pos, "unclosed bracket"));
    }
    close_all_blocks(&mut out, &mut indents, last_pos);
    out.push(Token {
        kind: TokenKind::Eof,
        pos: last_pos,
    });
    Ok(out)
}

fn scan_indent(line: &str, line_no: u32) -> Result<Option<usize>, OracleError> {
    let bytes = line.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() && bytes[i] == b' ' {
        i += 1;
    }
    if i < bytes.len() && bytes[i] == b'\t' {
        return Err(OracleError::lex(
            Pos {
                line: line_no,
                col: (i + 1) as u32,
            },
            "tab character in indentation is not allowed",
        ));
    }
    let rest = &line[i..];
    if rest.is_empty() || rest.starts_with("--") {
        return Ok(None);
    }
    Ok(Some(i))
}

fn starts_continuation(tok: &Token) -> bool {
    matches!(tok.kind, TokenKind::Sym(s) if s.continues_line())
}

fn emit_layout(
    out: &mut Vec<Token>,
    indents: &mut Vec<u32>,
    indent: u32,
    line_start: Pos,
    last_pos: Pos,
    continues: bool,
) -> Result<(), OracleError> {
    if out.is_empty() {
        if indent > 0 {
            return Err(OracleError::lex(
                line_start,
                "unexpected leading indentation at top level",
            ));
        }
        return Ok(());
    }
    // Continuation lines suppress layout transitions, matching Ruchy's layout rules.
    if continues {
        return Ok(());
    }
    let current = *indents.last().unwrap_or(&0);
    out.push(Token {
        kind: TokenKind::Newline,
        pos: last_pos,
    });
    if indent > current {
        indents.push(indent);
        out.push(Token {
            kind: TokenKind::Indent,
            pos: line_start,
        });
    } else if indent < current {
        dedent_to(out, indents, indent, line_start)?;
    }
    Ok(())
}

fn dedent_to(
    out: &mut Vec<Token>,
    indents: &mut Vec<u32>,
    indent: u32,
    line_start: Pos,
) -> Result<(), OracleError> {
    while indents.len() > 1 && *indents.last().unwrap_or(&0) > indent {
        indents.pop();
        out.push(Token {
            kind: TokenKind::Dedent,
            pos: line_start,
        });
        out.push(Token {
            kind: TokenKind::Newline,
            pos: line_start,
        });
    }
    if *indents.last().unwrap_or(&0) != indent {
        return Err(OracleError::lex(
            line_start,
            "indentation does not match any outer block",
        ));
    }
    Ok(())
}

fn track_bracket(brackets: &mut Vec<(Bracket, Pos)>, tok: &Token) -> Result<(), OracleError> {
    match tok.kind {
        TokenKind::Sym(Symbol::LParen) => brackets.push((Bracket::Paren, tok.pos)),
        TokenKind::Sym(Symbol::LBrack) | TokenKind::IxOpen => {
            brackets.push((Bracket::Brack, tok.pos));
        }
        TokenKind::Sym(Symbol::LBrace) => brackets.push((Bracket::Brace, tok.pos)),
        TokenKind::Sym(Symbol::RParen) => pop_bracket(brackets, Bracket::Paren, tok.pos)?,
        TokenKind::Sym(Symbol::RBrack) => pop_bracket(brackets, Bracket::Brack, tok.pos)?,
        TokenKind::Sym(Symbol::RBrace) => pop_bracket(brackets, Bracket::Brace, tok.pos)?,
        _ => {}
    }
    Ok(())
}

fn close_all_blocks(out: &mut Vec<Token>, indents: &mut Vec<u32>, last_pos: Pos) {
    if out.is_empty() {
        return;
    }
    out.push(Token {
        kind: TokenKind::Newline,
        pos: last_pos,
    });
    while indents.len() > 1 {
        indents.pop();
        out.push(Token {
            kind: TokenKind::Dedent,
            pos: last_pos,
        });
        out.push(Token {
            kind: TokenKind::Newline,
            pos: last_pos,
        });
    }
}

fn pop_bracket(
    stack: &mut Vec<(Bracket, Pos)>,
    expected: Bracket,
    pos: Pos,
) -> Result<(), OracleError> {
    match stack.pop() {
        Some((got, _)) if got == expected => Ok(()),
        _ => Err(OracleError::lex(pos, "mismatched closing bracket")),
    }
}

fn lex_line_tokens(line: &str, start: usize, line_no: u32) -> Result<Vec<Token>, OracleError> {
    let mut out: Vec<Token> = Vec::new();
    let mut i = start;
    let mut prev_end: Option<usize> = None;

    while i < line.len() {
        let rest = &line[i..];
        let ch = rest.chars().next().unwrap();
        if ch == ' ' {
            i += 1;
            continue;
        }
        if rest.starts_with("--") {
            break;
        }
        let pos = Pos {
            line: line_no,
            col: (i + 1) as u32,
        };
        if ch == '\t' {
            return Err(OracleError::lex(pos, "tab character is not allowed"));
        }
        let adjacent = prev_end == Some(i);
        let prev_ends_postfix = out.last().is_some_and(|t| t.kind.ends_postfix());
        let after_dot = matches!(
            out.last().map(|t| &t.kind),
            Some(TokenKind::Sym(Symbol::Dot))
        );
        let (kind, next_i) =
            lex_one_token(line, i, ch, pos, adjacent && prev_ends_postfix, after_dot)?;
        prev_end = Some(next_i);
        i = next_i;
        out.push(Token { kind, pos });
    }
    Ok(out)
}

fn lex_one_token(
    line: &str,
    i: usize,
    ch: char,
    pos: Pos,
    can_ixopen: bool,
    after_dot: bool,
) -> Result<(TokenKind, usize), OracleError> {
    if ch == '"' {
        let (s, next_i) = lex_string(line, i, pos)?;
        return Ok((TokenKind::Str(s), next_i));
    }
    if ch.is_ascii_digit() {
        return lex_number(line, i, pos, after_dot);
    }
    if ch.is_alphabetic() || ch == '_' {
        return Ok(lex_word(line, i, ch));
    }
    if ch == '[' {
        let kind = if can_ixopen {
            TokenKind::IxOpen
        } else {
            TokenKind::Sym(Symbol::LBrack)
        };
        return Ok((kind, i + 1));
    }
    if let Some((sym, len)) = match_symbol(&line[i..]) {
        return Ok((TokenKind::Sym(sym), i + len));
    }
    Err(OracleError::lex(
        pos,
        format!("unexpected character `{ch}`"),
    ))
}

fn lex_word(line: &str, start: usize, first: char) -> (TokenKind, usize) {
    let mut end = start + first.len_utf8();
    for c in line[end..].chars() {
        if c.is_alphanumeric() || c == '_' {
            end += c.len_utf8();
        } else {
            break;
        }
    }
    let word = &line[start..end];
    let kind = if word == "_" {
        TokenKind::Sym(Symbol::Underscore)
    } else if let Some(kw) = Keyword::parse(word) {
        TokenKind::Kw(kw)
    } else if first.is_uppercase() {
        TokenKind::Upper(word.to_string())
    } else {
        TokenKind::Lower(word.to_string())
    };
    (kind, end)
}

fn match_symbol(rest: &str) -> Option<(Symbol, usize)> {
    const TWO_CHAR: &[(&str, Symbol)] = &[
        (":=", Symbol::ColonEq),
        ("=>", Symbol::FatArrow),
        ("->", Symbol::Arrow),
        ("|>", Symbol::PipeGt),
        ("||", Symbol::OrOr),
        ("&&", Symbol::AndAnd),
        ("==", Symbol::EqEq),
        ("!=", Symbol::BangEq),
        ("<=", Symbol::Le),
        (">=", Symbol::Ge),
        ("..", Symbol::DotDot),
    ];
    for &(pat, sym) in TWO_CHAR {
        if rest.starts_with(pat) {
            return Some((sym, pat.len()));
        }
    }
    if rest.starts_with('⟨') {
        return Some((Symbol::LAngle, '⟨'.len_utf8()));
    }
    if rest.starts_with('⟩') {
        return Some((Symbol::RAngle, '⟩'.len_utf8()));
    }
    let sym = match rest.as_bytes().first()? {
        b':' => Symbol::Colon,
        b'|' => Symbol::Pipe,
        b'<' => Symbol::Lt,
        b'>' => Symbol::Gt,
        b'+' => Symbol::Plus,
        b'-' => Symbol::Minus,
        b'*' => Symbol::Star,
        b'/' => Symbol::Slash,
        b'%' => Symbol::Percent,
        b'!' => Symbol::Bang,
        b'.' => Symbol::Dot,
        b',' => Symbol::Comma,
        b'(' => Symbol::LParen,
        b')' => Symbol::RParen,
        b']' => Symbol::RBrack,
        b'{' => Symbol::LBrace,
        b'}' => Symbol::RBrace,
        b'?' => Symbol::Question,
        _ => return None,
    };
    Some((sym, 1))
}

fn scan_digits(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    i
}

fn scan_exponent(bytes: &[u8], i: usize) -> Option<usize> {
    if i >= bytes.len() || (bytes[i] != b'e' && bytes[i] != b'E') {
        return None;
    }
    let mut exp_i = i + 1;
    if exp_i < bytes.len() && (bytes[exp_i] == b'+' || bytes[exp_i] == b'-') {
        exp_i += 1;
    }
    if exp_i < bytes.len() && bytes[exp_i].is_ascii_digit() {
        Some(scan_digits(bytes, exp_i))
    } else {
        None
    }
}

fn lex_number(
    line: &str,
    start: usize,
    pos: Pos,
    after_dot: bool,
) -> Result<(TokenKind, usize), OracleError> {
    let bytes = line.as_bytes();
    let mut i = scan_digits(bytes, start);
    let mut is_float = false;

    // Immediately after `.`, lex integer-only so chained tuple projections (`p.0.1`)
    // produce `Dot, Int(0), Dot, Int(1)` instead of `Dot, Float(0.1)`.
    if !after_dot {
        if i + 1 < bytes.len() && bytes[i] == b'.' && bytes[i + 1].is_ascii_digit() {
            is_float = true;
            i = scan_digits(bytes, i + 1);
        }
        if let Some(exp_end) = scan_exponent(bytes, i) {
            is_float = true;
            i = exp_end;
        }
    }

    let text = &line[start..i];
    if is_float {
        let val: f64 = text
            .parse()
            .map_err(|_| OracleError::lex(pos, format!("invalid float literal `{text}`")))?;
        if !val.is_finite() {
            return Err(OracleError::lex(
                pos,
                format!("non-finite float literal `{text}`"),
            ));
        }
        Ok((TokenKind::Float(val), i))
    } else {
        let val: u64 = text
            .parse()
            .map_err(|_| OracleError::lex(pos, format!("integer literal overflow `{text}`")))?;
        Ok((TokenKind::Int(val), i))
    }
}

fn lex_string(line: &str, start: usize, pos: Pos) -> Result<(String, usize), OracleError> {
    let mut out = String::new();
    let mut chars = line[start + 1..].char_indices();
    while let Some((off, ch)) = chars.next() {
        if ch == '"' {
            return Ok((out, start + 1 + off + 1));
        }
        if ch == '\\' {
            let Some((_, esc)) = chars.next() else {
                return Err(OracleError::lex(pos, "unterminated escape in string"));
            };
            match esc {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                '\\' => out.push('\\'),
                '"' => out.push('"'),
                '0' => out.push('\0'),
                other => {
                    return Err(OracleError::lex(
                        pos,
                        format!("unknown string escape `\\{other}`"),
                    ));
                }
            }
        } else {
            out.push(ch);
        }
    }
    Err(OracleError::lex(pos, "unclosed string literal"))
}
