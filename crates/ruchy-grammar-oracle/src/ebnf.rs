//! Independent reader and validator for `grammar/core.ebnf`.
//!
//! Parses EBNF productions (`name ::= rhs`), strips `(* ... *)` comments,
//! validates production uniqueness, reachability from the start symbol, and
//! extracts all quoted keywords and symbol terminals.

use crate::error::{OracleError, Pos};
use std::collections::{BTreeSet, VecDeque};

/// Maximum nesting depth permitted in an EBNF right-hand side (`(...)`, `[...]`, `{...}`).
pub const MAX_EBNF_DEPTH: usize = 64;

/// A parsed EBNF grammar specification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EbnfGrammar {
    pub productions: Vec<Production>,
}

/// One EBNF production (`name ::= rhs`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Production {
    pub name: String,
    pub line: u32,
    pub rhs: EbnfExpr,
}

/// Right-hand side expression in EBNF.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EbnfExpr {
    Seq(Vec<EbnfExpr>),
    Alt(Vec<EbnfExpr>),
    Opt(Box<EbnfExpr>),
    Rep(Box<EbnfExpr>),
    Group(Box<EbnfExpr>),
    Terminal(String),
    NonTerminal(String),
}

impl EbnfGrammar {
    /// Returns the names of all productions in declaration order.
    #[must_use]
    pub fn production_names(&self) -> Vec<&str> {
        self.productions.iter().map(|p| p.name.as_str()).collect()
    }

    /// Returns all quoted lowercase ASCII keywords referenced in the grammar.
    #[must_use]
    pub fn keywords(&self) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        for p in &self.productions {
            collect_terminals(&p.rhs, &mut |t| {
                if !t.is_empty() && t.chars().all(|c| c.is_ascii_lowercase()) {
                    out.insert(t.to_string());
                }
            });
        }
        out
    }

    /// Returns all quoted non-keyword symbol terminals referenced in the grammar.
    #[must_use]
    pub fn symbols(&self) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        for p in &self.productions {
            collect_terminals(&p.rhs, &mut |t| {
                if !t.is_empty() && !t.chars().all(|c| c.is_ascii_lowercase()) {
                    out.insert(t.to_string());
                }
            });
        }
        out
    }

    /// Validates structural well-formedness of the grammar:
    /// - At least one production and at most 60 productions.
    /// - Unique lowercase ASCII production names.
    /// - Every lowercase non-terminal reference resolves to a defined production.
    /// - Every production is reachable from the first production.
    pub fn validate(&self) -> Result<(), OracleError> {
        if self.productions.is_empty() {
            return Err(OracleError::grammar(
                Pos { line: 1, col: 1 },
                "grammar has no productions",
            ));
        }
        if self.productions.len() > 60 {
            return Err(OracleError::grammar(
                Pos { line: 1, col: 1 },
                format!(
                    "grammar exceeds 60-production budget: {}",
                    self.productions.len()
                ),
            ));
        }
        let defined = self.validate_names()?;
        self.validate_references(&defined)?;
        self.validate_reachability(&defined)
    }

    fn validate_names(&self) -> Result<BTreeSet<&str>, OracleError> {
        let mut defined = BTreeSet::new();
        for p in &self.productions {
            if p.name.is_empty() || !p.name.chars().all(|c| c.is_ascii_lowercase()) {
                return Err(OracleError::grammar(
                    Pos {
                        line: p.line,
                        col: 1,
                    },
                    format!("invalid production name `{}`", p.name),
                ));
            }
            if !defined.insert(p.name.as_str()) {
                return Err(OracleError::grammar(
                    Pos {
                        line: p.line,
                        col: 1,
                    },
                    format!("duplicate production `{}`", p.name),
                ));
            }
        }
        Ok(defined)
    }

    fn validate_references(&self, defined: &BTreeSet<&str>) -> Result<(), OracleError> {
        for p in &self.productions {
            let mut refs = Vec::new();
            collect_nonterminals(&p.rhs, &mut refs);
            for r in refs {
                if r.chars().all(|c| c.is_ascii_lowercase()) && !defined.contains(r) {
                    return Err(OracleError::grammar(
                        Pos {
                            line: p.line,
                            col: 1,
                        },
                        format!("undefined non-terminal `{r}` in `{}`", p.name),
                    ));
                }
            }
        }
        Ok(())
    }

    fn validate_reachability(&self, defined: &BTreeSet<&str>) -> Result<(), OracleError> {
        let mut reached = BTreeSet::new();
        let mut queue = VecDeque::new();
        let start = self.productions[0].name.as_str();
        reached.insert(start);
        queue.push_back(start);

        while let Some(curr) = queue.pop_front() {
            if let Some(prod) = self.productions.iter().find(|p| p.name == curr) {
                enqueue_refs(prod, defined, &mut reached, &mut queue);
            }
        }

        for p in &self.productions {
            if !reached.contains(p.name.as_str()) {
                return Err(OracleError::grammar(
                    Pos {
                        line: p.line,
                        col: 1,
                    },
                    format!("unreachable production `{}`", p.name),
                ));
            }
        }
        Ok(())
    }
}

fn enqueue_refs<'a>(
    prod: &'a Production,
    defined: &BTreeSet<&str>,
    reached: &mut BTreeSet<&'a str>,
    queue: &mut VecDeque<&'a str>,
) {
    let mut refs = Vec::new();
    collect_nonterminals(&prod.rhs, &mut refs);
    for r in refs {
        if defined.contains(r) && reached.insert(r) {
            queue.push_back(r);
        }
    }
}

fn collect_terminals(expr: &EbnfExpr, visit: &mut impl FnMut(&str)) {
    match expr {
        EbnfExpr::Seq(xs) | EbnfExpr::Alt(xs) => {
            for x in xs {
                collect_terminals(x, visit);
            }
        }
        EbnfExpr::Opt(x) | EbnfExpr::Rep(x) | EbnfExpr::Group(x) => collect_terminals(x, visit),
        EbnfExpr::Terminal(t) => visit(t),
        EbnfExpr::NonTerminal(_) => {}
    }
}

fn collect_nonterminals<'a>(expr: &'a EbnfExpr, out: &mut Vec<&'a str>) {
    match expr {
        EbnfExpr::Seq(xs) | EbnfExpr::Alt(xs) => {
            for x in xs {
                collect_nonterminals(x, out);
            }
        }
        EbnfExpr::Opt(x) | EbnfExpr::Rep(x) | EbnfExpr::Group(x) => collect_nonterminals(x, out),
        EbnfExpr::NonTerminal(n) => out.push(n.as_str()),
        EbnfExpr::Terminal(_) => {}
    }
}

/// Parses an EBNF grammar specification such as `grammar/core.ebnf`.
pub fn parse_ebnf(src: &str) -> Result<EbnfGrammar, OracleError> {
    let stripped = strip_ebnf_comments(src)?;
    let mut productions = Vec::new();
    for (idx, raw_line) in stripped.lines().enumerate() {
        let line_no = (idx + 1) as u32;
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((lhs, rhs)) = line.split_once("::=") else {
            return Err(OracleError::grammar(
                Pos {
                    line: line_no,
                    col: 1,
                },
                format!("expected `::=` in production line: {line}"),
            ));
        };
        let name = lhs.trim();
        if name.is_empty() {
            return Err(OracleError::grammar(
                Pos {
                    line: line_no,
                    col: 1,
                },
                "empty production name before `::=`",
            ));
        }
        let toks = lex_ebnf_rhs(rhs, line_no)?;
        let mut p = EbnfRhsParser {
            toks: &toks,
            at: 0,
            line: line_no,
            depth: 0,
        };
        let expr = p.parse_alt()?;
        if p.at < p.toks.len() {
            return Err(OracleError::grammar(
                Pos {
                    line: line_no,
                    col: 1,
                },
                format!("unexpected trailing EBNF token `{:?}`", p.toks[p.at]),
            ));
        }
        productions.push(Production {
            name: name.to_string(),
            line: line_no,
            rhs: expr,
        });
    }
    Ok(EbnfGrammar { productions })
}

struct CommentStripper {
    out: String,
    depth: u32,
    in_quote: bool,
    line: u32,
    open_line: u32,
}

impl CommentStripper {
    fn step(&mut self, c: char, chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
        if self.depth == 0 && self.try_handle_quote(c, chars) {
            return;
        }
        if !self.in_quote && self.try_handle_comment(c, chars) {
            return;
        }
        self.push_plain(c);
    }

    fn try_handle_quote(
        &mut self,
        c: char,
        chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
    ) -> bool {
        if self.in_quote && c == '\\' {
            self.out.push(c);
            if matches!(chars.peek(), Some(&next) if next != '\n') {
                if let Some(escaped) = chars.next() {
                    self.out.push(escaped);
                }
            }
            return true;
        }
        if c == '"' {
            self.in_quote = !self.in_quote;
            self.out.push(c);
            return true;
        }
        false
    }

    fn try_handle_comment(
        &mut self,
        c: char,
        chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
    ) -> bool {
        if is_comment_open(c, chars.peek()) {
            chars.next();
            self.open_line = if self.depth == 0 {
                self.line
            } else {
                self.open_line
            };
            self.depth += 1;
            return true;
        }
        if is_comment_close(c, chars.peek(), self.depth) {
            chars.next();
            self.depth -= 1;
            if self.depth == 0 {
                self.out.push(' ');
            }
            return true;
        }
        false
    }

    fn push_plain(&mut self, c: char) {
        if c == '\n' {
            self.line += 1;
            self.in_quote = false;
            self.out.push('\n');
        } else if self.depth == 0 {
            self.out.push(c);
        }
    }
}

fn strip_ebnf_comments(src: &str) -> Result<String, OracleError> {
    let mut st = CommentStripper {
        out: String::with_capacity(src.len()),
        depth: 0,
        in_quote: false,
        line: 1,
        open_line: 1,
    };
    let mut chars = src.chars().peekable();
    while let Some(c) = chars.next() {
        st.step(c, &mut chars);
    }
    if st.depth > 0 {
        return Err(OracleError::grammar(
            Pos {
                line: st.open_line,
                col: 1,
            },
            "unclosed `(*` comment in EBNF grammar",
        ));
    }
    Ok(st.out)
}

fn is_comment_open(c: char, next: Option<&char>) -> bool {
    c == '(' && next == Some(&'*')
}

fn is_comment_close(c: char, next: Option<&char>, depth: u32) -> bool {
    c == '*' && next == Some(&')') && depth > 0
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum EbnfTok {
    Pipe,
    LParen,
    RParen,
    LBrack,
    RBrack,
    LBrace,
    RBrace,
    Terminal(String),
    Ident(String),
}

fn lex_ebnf_rhs(rhs: &str, line: u32) -> Result<Vec<EbnfTok>, OracleError> {
    let mut toks = Vec::new();
    let mut chars = rhs.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
            continue;
        }
        if let Some(punct) = ebnf_punct(c) {
            chars.next();
            toks.push(punct);
        } else if c == '"' {
            toks.push(lex_ebnf_terminal(&mut chars, line)?);
        } else if c.is_ascii_alphabetic() || c == '_' {
            toks.push(lex_ebnf_ident(&mut chars));
        } else {
            return Err(OracleError::grammar(
                Pos { line, col: 1 },
                format!("unexpected character `{c}` in EBNF RHS"),
            ));
        }
    }
    Ok(toks)
}

fn ebnf_punct(c: char) -> Option<EbnfTok> {
    match c {
        '|' => Some(EbnfTok::Pipe),
        '(' => Some(EbnfTok::LParen),
        ')' => Some(EbnfTok::RParen),
        '[' => Some(EbnfTok::LBrack),
        ']' => Some(EbnfTok::RBrack),
        '{' => Some(EbnfTok::LBrace),
        '}' => Some(EbnfTok::RBrace),
        _ => None,
    }
}

fn lex_ebnf_terminal(
    chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
    line: u32,
) -> Result<EbnfTok, OracleError> {
    chars.next();
    let mut lit = String::new();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('\n') => {
                    return Err(OracleError::grammar(
                        Pos { line, col: 1 },
                        "unterminated EBNF terminal",
                    ));
                }
                Some(escaped) => {
                    lit.push(escaped);
                    continue;
                }
                None => {
                    return Err(OracleError::grammar(
                        Pos { line, col: 1 },
                        "unterminated escape in EBNF terminal",
                    ));
                }
            }
        }
        if ch == '"' {
            return Ok(EbnfTok::Terminal(lit));
        }
        lit.push(ch);
    }
    Err(OracleError::grammar(
        Pos { line, col: 1 },
        "unclosed terminal quote in EBNF",
    ))
}

fn lex_ebnf_ident(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> EbnfTok {
    let mut ident = String::new();
    while let Some(&ch) = chars.peek() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            ident.push(ch);
            chars.next();
        } else {
            break;
        }
    }
    EbnfTok::Ident(ident)
}

struct EbnfRhsParser<'a> {
    toks: &'a [EbnfTok],
    at: usize,
    line: u32,
    depth: usize,
}

impl EbnfRhsParser<'_> {
    fn peek(&self) -> Option<&EbnfTok> {
        self.toks.get(self.at)
    }

    fn parse_grouped(
        &mut self,
        close: EbnfTok,
        close_label: &str,
    ) -> Result<EbnfExpr, OracleError> {
        self.depth += 1;
        if self.depth > MAX_EBNF_DEPTH {
            return Err(OracleError::limit(
                Pos {
                    line: self.line,
                    col: 1,
                },
                format!("EBNF nesting exceeds {MAX_EBNF_DEPTH} levels"),
            ));
        }
        let res = self.parse_alt();
        self.depth -= 1;
        let inner = res?;
        if self.peek() != Some(&close) {
            return Err(OracleError::grammar(
                Pos {
                    line: self.line,
                    col: 1,
                },
                format!("expected `{close_label}` in EBNF"),
            ));
        }
        self.at += 1;
        Ok(inner)
    }

    fn parse_alt(&mut self) -> Result<EbnfExpr, OracleError> {
        let mut alts = vec![self.parse_seq()?];
        while self.peek() == Some(&EbnfTok::Pipe) {
            self.at += 1;
            alts.push(self.parse_seq()?);
        }
        if alts.len() == 1 {
            Ok(alts.remove(0))
        } else {
            Ok(EbnfExpr::Alt(alts))
        }
    }

    fn parse_seq(&mut self) -> Result<EbnfExpr, OracleError> {
        let mut items = Vec::new();
        while let Some(tok) = self.peek() {
            match tok {
                EbnfTok::Pipe | EbnfTok::RParen | EbnfTok::RBrack | EbnfTok::RBrace => break,
                _ => items.push(self.parse_atom()?),
            }
        }
        if items.is_empty() {
            return Err(OracleError::grammar(
                Pos {
                    line: self.line,
                    col: 1,
                },
                "empty EBNF alternative",
            ));
        }
        if items.len() == 1 {
            Ok(items.remove(0))
        } else {
            Ok(EbnfExpr::Seq(items))
        }
    }

    fn parse_atom(&mut self) -> Result<EbnfExpr, OracleError> {
        let tok = self.toks.get(self.at).cloned().ok_or_else(|| {
            OracleError::grammar(
                Pos {
                    line: self.line,
                    col: 1,
                },
                "unexpected end of EBNF expression",
            )
        })?;
        self.at += 1;
        match tok {
            EbnfTok::Terminal(t) => Ok(EbnfExpr::Terminal(t)),
            EbnfTok::Ident(n) => Ok(EbnfExpr::NonTerminal(n)),
            EbnfTok::LParen => Ok(EbnfExpr::Group(Box::new(
                self.parse_grouped(EbnfTok::RParen, ")")?,
            ))),
            EbnfTok::LBrack => Ok(EbnfExpr::Opt(Box::new(
                self.parse_grouped(EbnfTok::RBrack, "]")?,
            ))),
            EbnfTok::LBrace => Ok(EbnfExpr::Rep(Box::new(
                self.parse_grouped(EbnfTok::RBrace, "}")?,
            ))),
            other => Err(OracleError::grammar(
                Pos {
                    line: self.line,
                    col: 1,
                },
                format!("unexpected EBNF token `{other:?}`"),
            )),
        }
    }
}
