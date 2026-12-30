//! Indentation-aware lexer and recursive-descent parser for embedded Ruchy scripts.

use crate::value::UnmeasuredReason;

const MAX_NESTING: usize = 128;
const MAX_CHAIN_LEN: usize = 256;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Program {
    pub fns: Vec<FnDecl>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FnDecl {
    pub total: bool,
    pub name: String,
    pub params: Vec<String>,
    pub requires: Vec<Expr>,
    pub ensures: Vec<Expr>,
    pub body: Expr,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Stmt {
    Let {
        mutable: bool,
        name: String,
        value: Expr,
    },
    Assign {
        name: String,
        value: Expr,
    },
    For {
        var: String,
        lo: Expr,
        hi: Expr,
        body: Vec<Stmt>,
    },
    While {
        cond: Expr,
        body: Vec<Stmt>,
    },
    Expr(Expr),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UnOp {
    Neg,
    Not,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Pattern {
    Wild,
    Var(String),
    Bool(bool),
    Int(i64),
    Str(String),
    Variant(String, Vec<Pattern>),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MatchArm {
    pub pat: Pattern,
    pub body: Expr,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Expr {
    Unit,
    Bool(bool),
    Int(i64),
    F64(f64),
    Str(String),
    Var(String),
    Ctor(String, Vec<Expr>),
    List(Vec<Expr>),
    Record(Vec<(String, Expr)>),
    Call(String, Vec<Expr>),
    Field(Box<Expr>, String),
    Index(Box<Expr>, Box<Expr>),
    Unary(UnOp, Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    If {
        cond: Box<Expr>,
        then_branch: Box<Expr>,
        else_branch: Option<Box<Expr>>,
    },
    Match {
        scrutinee: Box<Expr>,
        arms: Vec<MatchArm>,
    },
    Block(Vec<Stmt>),
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Newline,
    Indent,
    Dedent,
    Eof,
    Ident(String),
    Upper(String),
    Int(i64),
    Float(f64),
    Str(String),
    ColonEq,
    Colon,
    Comma,
    Dot,
    DotDot,
    Arrow,
    PipeGt,
    Bar,
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    EqEq,
    BangEq,
    Lt,
    Le,
    Gt,
    Ge,
    AndAnd,
    OrOr,
    Bang,
}

fn emit_indent(
    spaces: usize,
    line_no: usize,
    indents: &mut Vec<usize>,
    tokens: &mut Vec<Tok>,
) -> Result<(), UnmeasuredReason> {
    let current = *indents.last().unwrap_or(&0);
    if spaces > current {
        indents.push(spaces);
        tokens.push(Tok::Indent);
        return Ok(());
    }
    while spaces < *indents.last().unwrap_or(&0) {
        indents.pop();
        tokens.push(Tok::Dedent);
    }
    if spaces != *indents.last().unwrap_or(&0) {
        return Err(UnmeasuredReason::ParseError(format!(
            "line {line_no}: inconsistent indentation"
        )));
    }
    Ok(())
}

fn lex_escape(bytes: &[u8], i: &mut usize, line_no: usize) -> Result<char, UnmeasuredReason> {
    *i += 1;
    let esc = *bytes.get(*i).ok_or_else(|| {
        UnmeasuredReason::ParseError(format!("line {line_no}: unterminated escape"))
    })?;
    *i += 1;
    match esc {
        b'n' => Ok('\n'),
        b't' => Ok('\t'),
        b'r' => Ok('\r'),
        b'\\' => Ok('\\'),
        b'"' => Ok('"'),
        other => Err(UnmeasuredReason::ParseError(format!(
            "line {line_no}: unknown escape \\{}",
            other as char
        ))),
    }
}

fn lex_string(raw_line: &str, i: &mut usize, line_no: usize) -> Result<Tok, UnmeasuredReason> {
    let bytes = raw_line.as_bytes();
    *i += 1;
    let mut s = String::new();
    while *i < bytes.len() {
        if bytes[*i] == b'"' {
            *i += 1;
            return Ok(Tok::Str(s));
        }
        if bytes[*i] == b'\\' {
            s.push(lex_escape(bytes, i, line_no)?);
        } else {
            let ch = raw_line[*i..].chars().next().ok_or_else(|| {
                UnmeasuredReason::ParseError(format!("line {line_no}: invalid utf8"))
            })?;
            s.push(ch);
            *i += ch.len_utf8();
        }
    }
    Err(UnmeasuredReason::ParseError(format!(
        "line {line_no}: unterminated string"
    )))
}

fn lex_number(raw_line: &str, i: &mut usize, line_no: usize) -> Result<Tok, UnmeasuredReason> {
    let bytes = raw_line.as_bytes();
    let start = *i;
    while *i < bytes.len() && bytes[*i].is_ascii_digit() {
        *i += 1;
    }
    let is_float =
        bytes.get(*i) == Some(&b'.') && bytes.get(*i + 1).is_some_and(u8::is_ascii_digit);
    if is_float {
        *i += 1;
        while *i < bytes.len() && bytes[*i].is_ascii_digit() {
            *i += 1;
        }
        let num: f64 = raw_line[start..*i]
            .parse()
            .map_err(|_| UnmeasuredReason::ParseError(format!("line {line_no}: invalid float")))?;
        return Ok(Tok::Float(num));
    }
    let num: i64 = raw_line[start..*i]
        .parse()
        .map_err(|_| UnmeasuredReason::ParseError(format!("line {line_no}: invalid integer")))?;
    Ok(Tok::Int(num))
}

fn lex_ident(raw_line: &str, i: &mut usize) -> Tok {
    let bytes = raw_line.as_bytes();
    let start = *i;
    while *i < bytes.len() && (bytes[*i].is_ascii_alphanumeric() || bytes[*i] == b'_') {
        *i += 1;
    }
    let word = raw_line[start..*i].to_owned();
    if word.as_bytes()[0].is_ascii_uppercase() {
        Tok::Upper(word)
    } else {
        Tok::Ident(word)
    }
}

fn lex_two_char_op(b0: u8, b1: Option<u8>) -> Option<Tok> {
    match (b0, b1) {
        (b':', Some(b'=')) => Some(Tok::ColonEq),
        (b'.', Some(b'.')) => Some(Tok::DotDot),
        (b'=', Some(b'>')) => Some(Tok::Arrow),
        (b'=', Some(b'=')) => Some(Tok::EqEq),
        (b'|', Some(b'>')) => Some(Tok::PipeGt),
        (b'|', Some(b'|')) => Some(Tok::OrOr),
        (b'&', Some(b'&')) => Some(Tok::AndAnd),
        (b'!', Some(b'=')) => Some(Tok::BangEq),
        (b'<', Some(b'=')) => Some(Tok::Le),
        (b'>', Some(b'=')) => Some(Tok::Ge),
        _ => None,
    }
}

fn lex_one_char_op(b: u8, paren_depth: &mut usize) -> Option<Tok> {
    let tok = match b {
        b':' => Tok::Colon,
        b',' => Tok::Comma,
        b'.' => Tok::Dot,
        b'|' => Tok::Bar,
        b'!' => Tok::Bang,
        b'<' => Tok::Lt,
        b'>' => Tok::Gt,
        b'+' => Tok::Plus,
        b'-' => Tok::Minus,
        b'*' => Tok::Star,
        b'/' => Tok::Slash,
        b'%' => Tok::Percent,
        b'(' => {
            *paren_depth += 1;
            Tok::LParen
        }
        b')' => {
            *paren_depth = paren_depth.saturating_sub(1);
            Tok::RParen
        }
        b'[' => {
            *paren_depth += 1;
            Tok::LBracket
        }
        b']' => {
            *paren_depth = paren_depth.saturating_sub(1);
            Tok::RBracket
        }
        b'{' => {
            *paren_depth += 1;
            Tok::LBrace
        }
        b'}' => {
            *paren_depth = paren_depth.saturating_sub(1);
            Tok::RBrace
        }
        _ => return None,
    };
    Some(tok)
}

fn lex_next_token(
    raw_line: &str,
    i: &mut usize,
    line_no: usize,
    paren_depth: &mut usize,
) -> Result<Tok, UnmeasuredReason> {
    let bytes = raw_line.as_bytes();
    let b = bytes[*i];
    if b == b'"' {
        return lex_string(raw_line, i, line_no);
    }
    if b.is_ascii_digit() {
        return lex_number(raw_line, i, line_no);
    }
    if b.is_ascii_alphabetic() || b == b'_' {
        return Ok(lex_ident(raw_line, i));
    }
    if let Some(tok) = lex_two_char_op(b, bytes.get(*i + 1).copied()) {
        *i += 2;
        return Ok(tok);
    }
    if let Some(tok) = lex_one_char_op(b, paren_depth) {
        *i += 1;
        return Ok(tok);
    }
    Err(UnmeasuredReason::ParseError(format!(
        "line {line_no}: unexpected character `{}`",
        b as char
    )))
}

fn lex_line(
    raw_line: &str,
    mut i: usize,
    line_no: usize,
    paren_depth: &mut usize,
    tokens: &mut Vec<Tok>,
) -> Result<(), UnmeasuredReason> {
    let bytes = raw_line.as_bytes();
    while i < bytes.len() {
        let b = bytes[i];
        if b == b' ' || b == b'\r' {
            i += 1;
            continue;
        }
        if b == b'-' && bytes.get(i + 1) == Some(&b'-') {
            break;
        }
        tokens.push(lex_next_token(raw_line, &mut i, line_no, paren_depth)?);
    }
    Ok(())
}

fn lex(src: &str) -> Result<Vec<Tok>, UnmeasuredReason> {
    let mut tokens = Vec::new();
    let mut indents: Vec<usize> = vec![0];
    let mut paren_depth: usize = 0;

    for (line_idx, raw_line) in src.lines().enumerate() {
        let line_no = line_idx + 1;
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with("--") {
            continue;
        }
        let spaces = raw_line.bytes().take_while(|b| *b == b' ').count();
        if raw_line.as_bytes().get(spaces) == Some(&b'\t') {
            return Err(UnmeasuredReason::ParseError(format!(
                "line {line_no}: tabs are not allowed for indentation"
            )));
        }
        if paren_depth == 0 {
            emit_indent(spaces, line_no, &mut indents, &mut tokens)?;
        }
        lex_line(raw_line, spaces, line_no, &mut paren_depth, &mut tokens)?;
        if paren_depth == 0 {
            tokens.push(Tok::Newline);
        }
    }

    while indents.len() > 1 {
        indents.pop();
        tokens.push(Tok::Dedent);
    }
    tokens.push(Tok::Eof);
    Ok(tokens)
}

pub(crate) fn parse_program(src: &str) -> Result<Program, UnmeasuredReason> {
    let tokens = lex(src)?;
    let mut parser = Parser {
        tokens,
        pos: 0,
        depth: 0,
        chain_depth: 0,
    };
    parser.program()
}

struct Parser {
    tokens: Vec<Tok>,
    pos: usize,
    depth: usize,
    chain_depth: usize,
}

impl Parser {
    fn peek(&self) -> &Tok {
        self.tokens.get(self.pos).unwrap_or(&Tok::Eof)
    }

    fn peek_at(&self, offset: usize) -> &Tok {
        self.tokens.get(self.pos + offset).unwrap_or(&Tok::Eof)
    }

    fn bump(&mut self) -> Tok {
        let tok = self.peek().clone();
        if self.pos < self.tokens.len() {
            self.pos += 1;
        }
        tok
    }

    fn skip_newlines(&mut self) {
        while matches!(self.peek(), Tok::Newline) {
            self.bump();
        }
    }

    fn is_kw(&self, kw: &str) -> bool {
        matches!(self.peek(), Tok::Ident(s) if s == kw)
    }

    fn eat_kw(&mut self, kw: &str) -> bool {
        if self.is_kw(kw) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, expected: &Tok) -> Result<(), UnmeasuredReason> {
        if self.peek() == expected {
            self.bump();
            Ok(())
        } else {
            Err(UnmeasuredReason::ParseError(format!(
                "expected {expected:?}, got {:?}",
                self.peek()
            )))
        }
    }

    fn expect_ident(&mut self) -> Result<String, UnmeasuredReason> {
        match self.bump() {
            Tok::Ident(name) => Ok(name),
            other => Err(UnmeasuredReason::ParseError(format!(
                "expected identifier, got {other:?}"
            ))),
        }
    }

    fn enter(&mut self) -> Result<(), UnmeasuredReason> {
        self.depth += 1;
        if self.depth > MAX_NESTING {
            return Err(UnmeasuredReason::ParseError(
                "expression nesting exceeds maximum depth".to_owned(),
            ));
        }
        Ok(())
    }

    fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    fn step_chain(&mut self) -> Result<(), UnmeasuredReason> {
        self.chain_depth += 1;
        if self.chain_depth > MAX_CHAIN_LEN {
            return Err(UnmeasuredReason::ParseError(
                "expression chain exceeds maximum depth".to_owned(),
            ));
        }
        Ok(())
    }

    fn program(&mut self) -> Result<Program, UnmeasuredReason> {
        let mut fns = Vec::new();
        self.skip_newlines();
        while !matches!(self.peek(), Tok::Eof) {
            fns.push(self.fn_decl()?);
            self.skip_newlines();
        }
        Ok(Program { fns })
    }

    fn fn_decl(&mut self) -> Result<FnDecl, UnmeasuredReason> {
        let total = self.eat_kw("total");
        if !self.eat_kw("def") {
            return Err(UnmeasuredReason::ParseError(format!(
                "expected `def`, got {:?}",
                self.peek()
            )));
        }
        let name = self.expect_ident()?;
        let params = self.fn_params()?;
        if matches!(self.peek(), Tok::Colon) {
            self.bump();
            self.skip_type_annotation()?;
        }
        let (requires, ensures) = self.fn_contracts()?;
        self.expect(&Tok::ColonEq)?;
        let body = self.body()?;
        Ok(FnDecl {
            total,
            name,
            params,
            requires,
            ensures,
            body,
        })
    }

    fn fn_contracts(&mut self) -> Result<(Vec<Expr>, Vec<Expr>), UnmeasuredReason> {
        let mut requires = Vec::new();
        let mut ensures = Vec::new();
        loop {
            if self.eat_kw("requires") {
                requires.push(self.expr()?);
            } else if self.eat_kw("ensures") {
                ensures.push(self.expr()?);
            } else {
                break;
            }
        }
        Ok((requires, ensures))
    }

    fn fn_params(&mut self) -> Result<Vec<String>, UnmeasuredReason> {
        let mut params = Vec::new();
        while matches!(self.peek(), Tok::LParen) {
            self.bump();
            while let Tok::Ident(p) = self.peek().clone() {
                self.bump();
                params.push(p);
                if matches!(self.peek(), Tok::Comma) {
                    self.bump();
                } else {
                    break;
                }
            }
            if matches!(self.peek(), Tok::Colon) {
                self.bump();
                self.skip_type_annotation()?;
            }
            self.expect(&Tok::RParen)?;
        }
        Ok(params)
    }

    fn skip_type_annotation(&mut self) -> Result<(), UnmeasuredReason> {
        let mut parens: usize = 0;
        loop {
            match self.peek() {
                Tok::LParen => {
                    parens += 1;
                    self.bump();
                }
                Tok::RParen if parens > 0 => {
                    parens -= 1;
                    self.bump();
                }
                Tok::Eof if parens > 0 => {
                    return Err(UnmeasuredReason::ParseError(
                        "unclosed `(` in type annotation".to_owned(),
                    ));
                }
                Tok::RParen | Tok::ColonEq | Tok::Newline | Tok::Eof if parens == 0 => {
                    return Ok(());
                }
                Tok::Ident(s) if parens == 0 && (s == "requires" || s == "ensures") => {
                    return Ok(());
                }
                _ => {
                    self.bump();
                }
            }
        }
    }

    fn body(&mut self) -> Result<Expr, UnmeasuredReason> {
        self.enter()?;
        let res = if matches!(self.peek(), Tok::Newline) && matches!(self.peek_at(1), Tok::Indent) {
            self.bump();
            self.bump();
            Ok(Expr::Block(self.block_stmts()?))
        } else {
            self.expr()
        };
        self.leave();
        res
    }

    fn block_stmts(&mut self) -> Result<Vec<Stmt>, UnmeasuredReason> {
        let mut stmts = Vec::new();
        self.skip_newlines();
        while !matches!(self.peek(), Tok::Dedent | Tok::Eof) {
            stmts.push(self.stmt()?);
            self.skip_newlines();
        }
        if matches!(self.peek(), Tok::Dedent) {
            self.bump();
        }
        Ok(stmts)
    }

    fn stmt(&mut self) -> Result<Stmt, UnmeasuredReason> {
        self.enter()?;
        let res = self.stmt_inner();
        self.leave();
        res
    }

    fn stmt_inner(&mut self) -> Result<Stmt, UnmeasuredReason> {
        if self.eat_kw("let") {
            return self.stmt_let();
        }
        if self.eat_kw("for") {
            return self.stmt_for();
        }
        if self.eat_kw("while") {
            return self.stmt_while();
        }
        if matches!(self.peek(), Tok::Ident(_)) && matches!(self.peek_at(1), Tok::ColonEq) {
            let name = self.expect_ident()?;
            self.bump();
            return Ok(Stmt::Assign {
                name,
                value: self.body()?,
            });
        }
        Ok(Stmt::Expr(self.expr()?))
    }

    fn stmt_let(&mut self) -> Result<Stmt, UnmeasuredReason> {
        let mutable = self.eat_kw("mut");
        let name = self.expect_ident()?;
        if matches!(self.peek(), Tok::Colon) {
            self.bump();
            self.skip_type_annotation()?;
        }
        self.expect(&Tok::ColonEq)?;
        Ok(Stmt::Let {
            mutable,
            name,
            value: self.body()?,
        })
    }

    fn stmt_for(&mut self) -> Result<Stmt, UnmeasuredReason> {
        let var = self.expect_ident()?;
        if !self.eat_kw("in") {
            return Err(UnmeasuredReason::ParseError(
                "expected `in` in `for` loop".to_owned(),
            ));
        }
        let lo = self.additive()?;
        self.expect(&Tok::DotDot)?;
        let hi = self.additive()?;
        if !self.eat_kw("do") {
            return Err(UnmeasuredReason::ParseError(
                "expected `do` in `for` loop".to_owned(),
            ));
        }
        Ok(Stmt::For {
            var,
            lo,
            hi,
            body: self.loop_body()?,
        })
    }

    fn stmt_while(&mut self) -> Result<Stmt, UnmeasuredReason> {
        let cond = self.expr()?;
        if !self.eat_kw("do") {
            return Err(UnmeasuredReason::ParseError(
                "expected `do` in `while` loop".to_owned(),
            ));
        }
        Ok(Stmt::While {
            cond,
            body: self.loop_body()?,
        })
    }

    fn loop_body(&mut self) -> Result<Vec<Stmt>, UnmeasuredReason> {
        if matches!(self.peek(), Tok::Newline) && matches!(self.peek_at(1), Tok::Indent) {
            self.bump();
            self.bump();
            self.block_stmts()
        } else {
            Ok(vec![self.stmt()?])
        }
    }

    fn expr(&mut self) -> Result<Expr, UnmeasuredReason> {
        self.enter()?;
        let res = if self.is_kw("if") {
            self.if_expr()
        } else if self.is_kw("match") {
            self.match_expr()
        } else {
            self.pipe()
        };
        self.leave();
        res
    }

    fn if_expr(&mut self) -> Result<Expr, UnmeasuredReason> {
        self.bump();
        let cond = self.expr()?;
        if !self.eat_kw("then") {
            return Err(UnmeasuredReason::ParseError(
                "expected `then` after `if` condition".to_owned(),
            ));
        }
        let then_branch = self.body()?;
        let else_branch = if self.eat_kw("else") {
            Some(Box::new(self.body()?))
        } else if matches!(self.peek(), Tok::Newline)
            && matches!(self.peek_at(1), Tok::Ident(s) if s == "else")
        {
            self.bump();
            self.bump();
            Some(Box::new(self.body()?))
        } else {
            None
        };
        Ok(Expr::If {
            cond: Box::new(cond),
            then_branch: Box::new(then_branch),
            else_branch,
        })
    }

    fn match_expr(&mut self) -> Result<Expr, UnmeasuredReason> {
        self.bump();
        let scrutinee = self.pipe()?;
        let mut arms = Vec::new();
        let indented =
            if matches!(self.peek(), Tok::Newline) && matches!(self.peek_at(1), Tok::Indent) {
                self.bump();
                self.bump();
                true
            } else {
                self.skip_newlines();
                false
            };
        while matches!(self.peek(), Tok::Bar) {
            self.bump();
            let pat = self.pattern()?;
            self.expect(&Tok::Arrow)?;
            let body = self.body()?;
            arms.push(MatchArm { pat, body });
            self.skip_newlines();
        }
        if indented && matches!(self.peek(), Tok::Dedent) {
            self.bump();
        }
        if arms.is_empty() {
            return Err(UnmeasuredReason::ParseError(
                "`match` requires at least one arm".to_owned(),
            ));
        }
        Ok(Expr::Match {
            scrutinee: Box::new(scrutinee),
            arms,
        })
    }

    fn pattern(&mut self) -> Result<Pattern, UnmeasuredReason> {
        self.enter()?;
        let res = self.pattern_inner();
        self.leave();
        res
    }

    fn pattern_inner(&mut self) -> Result<Pattern, UnmeasuredReason> {
        match self.bump() {
            Tok::Ident(s) if s == "_" => Ok(Pattern::Wild),
            Tok::Ident(s) if s == "true" => Ok(Pattern::Bool(true)),
            Tok::Ident(s) if s == "false" => Ok(Pattern::Bool(false)),
            Tok::Ident(s) => Ok(Pattern::Var(s)),
            Tok::Int(n) => Ok(Pattern::Int(n)),
            Tok::Str(s) => Ok(Pattern::Str(s)),
            Tok::Upper(tag) => Ok(Pattern::Variant(tag, self.pattern_variant_args()?)),
            other => Err(UnmeasuredReason::ParseError(format!(
                "invalid pattern token {other:?}"
            ))),
        }
    }

    fn pattern_variant_args(&mut self) -> Result<Vec<Pattern>, UnmeasuredReason> {
        let mut args = Vec::new();
        if matches!(self.peek(), Tok::LParen) {
            self.bump();
            if !matches!(self.peek(), Tok::RParen) {
                loop {
                    args.push(self.pattern()?);
                    if !matches!(self.peek(), Tok::Comma) {
                        break;
                    }
                    self.bump();
                }
            }
            self.expect(&Tok::RParen)?;
            return Ok(args);
        }
        while matches!(
            self.peek(),
            Tok::Ident(_) | Tok::Int(_) | Tok::Str(_) | Tok::Upper(_)
        ) {
            args.push(self.pattern()?);
        }
        Ok(args)
    }

    fn pipe(&mut self) -> Result<Expr, UnmeasuredReason> {
        let saved = self.chain_depth;
        let mut expr = self.or_expr()?;
        while matches!(self.peek(), Tok::PipeGt) {
            self.step_chain()?;
            self.bump();
            let target = self.expect_ident()?;
            expr = Expr::Call(target, vec![expr]);
        }
        self.chain_depth = saved;
        Ok(expr)
    }

    fn or_expr(&mut self) -> Result<Expr, UnmeasuredReason> {
        let saved = self.chain_depth;
        let mut left = self.and_expr()?;
        while matches!(self.peek(), Tok::OrOr) {
            self.step_chain()?;
            self.bump();
            let right = self.and_expr()?;
            left = Expr::Binary(BinOp::Or, Box::new(left), Box::new(right));
        }
        self.chain_depth = saved;
        Ok(left)
    }

    fn and_expr(&mut self) -> Result<Expr, UnmeasuredReason> {
        let saved = self.chain_depth;
        let mut left = self.compare()?;
        while matches!(self.peek(), Tok::AndAnd) {
            self.step_chain()?;
            self.bump();
            let right = self.compare()?;
            left = Expr::Binary(BinOp::And, Box::new(left), Box::new(right));
        }
        self.chain_depth = saved;
        Ok(left)
    }

    fn compare(&mut self) -> Result<Expr, UnmeasuredReason> {
        let left = self.additive()?;
        let op = match self.peek() {
            Tok::EqEq => Some(BinOp::Eq),
            Tok::BangEq => Some(BinOp::Ne),
            Tok::Lt => Some(BinOp::Lt),
            Tok::Le => Some(BinOp::Le),
            Tok::Gt => Some(BinOp::Gt),
            Tok::Ge => Some(BinOp::Ge),
            _ => None,
        };
        if let Some(op) = op {
            self.bump();
            let right = self.additive()?;
            Ok(Expr::Binary(op, Box::new(left), Box::new(right)))
        } else {
            Ok(left)
        }
    }

    fn additive(&mut self) -> Result<Expr, UnmeasuredReason> {
        let saved = self.chain_depth;
        let mut left = self.term()?;
        loop {
            let op = match self.peek() {
                Tok::Plus => BinOp::Add,
                Tok::Minus => BinOp::Sub,
                _ => break,
            };
            self.step_chain()?;
            self.bump();
            let right = self.term()?;
            left = Expr::Binary(op, Box::new(left), Box::new(right));
        }
        self.chain_depth = saved;
        Ok(left)
    }

    fn term(&mut self) -> Result<Expr, UnmeasuredReason> {
        let saved = self.chain_depth;
        let mut left = self.unary()?;
        loop {
            let op = match self.peek() {
                Tok::Star => BinOp::Mul,
                Tok::Slash => BinOp::Div,
                Tok::Percent => BinOp::Rem,
                _ => break,
            };
            self.step_chain()?;
            self.bump();
            let right = self.unary()?;
            left = Expr::Binary(op, Box::new(left), Box::new(right));
        }
        self.chain_depth = saved;
        Ok(left)
    }

    fn unary(&mut self) -> Result<Expr, UnmeasuredReason> {
        match self.peek() {
            Tok::Minus => {
                self.enter()?;
                self.bump();
                let res = self.unary().map(|e| Expr::Unary(UnOp::Neg, Box::new(e)));
                self.leave();
                res
            }
            Tok::Bang => {
                self.enter()?;
                self.bump();
                let res = self.unary().map(|e| Expr::Unary(UnOp::Not, Box::new(e)));
                self.leave();
                res
            }
            _ => self.app(),
        }
    }

    fn can_start_atom(&self) -> bool {
        match self.peek() {
            Tok::Int(_)
            | Tok::Float(_)
            | Tok::Str(_)
            | Tok::Upper(_)
            | Tok::LParen
            | Tok::LBracket
            | Tok::LBrace => true,
            Tok::Ident(s) => !matches!(
                s.as_str(),
                "if" | "then"
                    | "else"
                    | "match"
                    | "do"
                    | "in"
                    | "let"
                    | "for"
                    | "while"
                    | "def"
                    | "total"
                    | "requires"
                    | "ensures"
            ),
            _ => false,
        }
    }

    fn app(&mut self) -> Result<Expr, UnmeasuredReason> {
        let head = self.postfix()?;
        match head {
            Expr::Var(name) if self.can_start_atom() => {
                let mut args = Vec::new();
                while self.can_start_atom() {
                    args.push(self.postfix()?);
                }
                Ok(Expr::Call(name, args))
            }
            Expr::Ctor(tag, mut args) if args.is_empty() && self.can_start_atom() => {
                while self.can_start_atom() {
                    args.push(self.postfix()?);
                }
                Ok(Expr::Ctor(tag, args))
            }
            other => Ok(other),
        }
    }

    fn postfix(&mut self) -> Result<Expr, UnmeasuredReason> {
        let saved = self.chain_depth;
        let mut expr = self.atom()?;
        loop {
            match self.peek() {
                Tok::Dot => {
                    self.step_chain()?;
                    self.bump();
                    let field = self.expect_ident()?;
                    expr = Expr::Field(Box::new(expr), field);
                }
                Tok::LBracket => {
                    self.step_chain()?;
                    self.bump();
                    let idx = self.expr()?;
                    self.expect(&Tok::RBracket)?;
                    expr = Expr::Index(Box::new(expr), Box::new(idx));
                }
                _ => break,
            }
        }
        self.chain_depth = saved;
        Ok(expr)
    }

    fn atom(&mut self) -> Result<Expr, UnmeasuredReason> {
        match self.bump() {
            Tok::Int(n) => Ok(Expr::Int(n)),
            Tok::Float(x) => Ok(Expr::F64(x)),
            Tok::Str(s) => Ok(Expr::Str(s)),
            Tok::Ident(s) if s == "true" => Ok(Expr::Bool(true)),
            Tok::Ident(s) if s == "false" => Ok(Expr::Bool(false)),
            Tok::Ident(name) => self.atom_ident(name),
            Tok::Upper(tag) => self.atom_ctor(tag),
            Tok::LParen => self.atom_paren(),
            Tok::LBracket => self.atom_list(),
            Tok::LBrace => self.atom_record(),
            other => Err(UnmeasuredReason::ParseError(format!(
                "unexpected token {other:?}"
            ))),
        }
    }

    fn atom_ident(&mut self, name: String) -> Result<Expr, UnmeasuredReason> {
        if matches!(self.peek(), Tok::LParen) {
            Ok(Expr::Call(name, self.paren_args()?))
        } else {
            Ok(Expr::Var(name))
        }
    }

    fn atom_ctor(&mut self, tag: String) -> Result<Expr, UnmeasuredReason> {
        if matches!(self.peek(), Tok::LParen) {
            Ok(Expr::Ctor(tag, self.paren_args()?))
        } else {
            Ok(Expr::Ctor(tag, Vec::new()))
        }
    }

    fn atom_paren(&mut self) -> Result<Expr, UnmeasuredReason> {
        if matches!(self.peek(), Tok::RParen) {
            self.bump();
            return Ok(Expr::Unit);
        }
        let inner = self.expr()?;
        self.expect(&Tok::RParen)?;
        Ok(inner)
    }

    fn atom_list(&mut self) -> Result<Expr, UnmeasuredReason> {
        let mut items = Vec::new();
        if !matches!(self.peek(), Tok::RBracket) {
            loop {
                items.push(self.expr()?);
                if !matches!(self.peek(), Tok::Comma) {
                    break;
                }
                self.bump();
            }
        }
        self.expect(&Tok::RBracket)?;
        Ok(Expr::List(items))
    }

    fn atom_record(&mut self) -> Result<Expr, UnmeasuredReason> {
        let mut fields = Vec::new();
        if !matches!(self.peek(), Tok::RBrace) {
            loop {
                let key = self.expect_ident()?;
                self.expect(&Tok::Colon)?;
                let val = self.expr()?;
                fields.push((key, val));
                if !matches!(self.peek(), Tok::Comma) {
                    break;
                }
                self.bump();
            }
        }
        self.expect(&Tok::RBrace)?;
        Ok(Expr::Record(fields))
    }

    fn paren_args(&mut self) -> Result<Vec<Expr>, UnmeasuredReason> {
        self.expect(&Tok::LParen)?;
        let mut args = Vec::new();
        if !matches!(self.peek(), Tok::RParen) {
            loop {
                args.push(self.expr()?);
                if !matches!(self.peek(), Tok::Comma) {
                    break;
                }
                self.bump();
            }
        }
        self.expect(&Tok::RParen)?;
        Ok(args)
    }
}
