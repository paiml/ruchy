//! Parser for the terse skin: tokens to the core syntax tree.
//! Recursive descent over the grammar in `grammar/core.ebnf`. Small
//! productions are folded into the function of the production that uses
//! them.

use crate::ast::{
    Arm, BinOp, Decl, Expr, ExprKind, FnDecl, Pattern, Program, Stmt, TyExpr, TypeBody, TypeDecl,
    UnOp,
};
use crate::lex::{lex, Pos, Tok};
use crate::Error;

/// The body of a tool that another server runs: a call of the built-in
/// `tool` (a name no program can write, since it is a keyword) with
/// the address, the name of the function, the names of its parameters
/// and their values. The address is checked here, so a program that
/// names a server it may not connect to does not compile.
pub(crate) fn remote(
    url: &str,
    name: &str,
    params: &[(String, TyExpr)],
    pos: Pos,
) -> Result<Expr, Error> {
    crate::mcp::peer(url).map_err(|why| Error::at(pos, why))?;
    let e = |kind| Expr { kind, pos };
    let text = |s: String| e(ExprKind::Str(s));
    let names: Vec<&str> = params.iter().map(|p| p.0.as_str()).collect();
    let mut values: Vec<Expr> = params
        .iter()
        .map(|p| e(ExprKind::Var(p.0.clone())))
        .collect();
    let given = if values.len() == 1 {
        values.remove(0)
    } else {
        e(ExprKind::Tuple(values))
    };
    let args = vec![
        text(url.to_string()),
        text(name.to_string()),
        text(names.join(" ")),
        given,
    ];
    Ok(e(ExprKind::App(
        Box::new(e(ExprKind::Var("tool".to_string()))),
        args,
    )))
}

pub fn parse(src: &str) -> Result<Program, Error> {
    parse_tokens(lex(src)?)
}

/// The program of a token list that ends in `Eof`, as the lexer or
/// another skin gives it.
pub(crate) fn parse_tokens(toks: Vec<(Tok, Pos)>) -> Result<Program, Error> {
    let mut p = Parser {
        toks,
        at: 0,
        depth: 0,
        high: 0,
    };
    let mut decls = Vec::new();
    while !p.is(&Tok::Eof) {
        decls.push(p.decl()?);
        p.expect_tok(&Tok::Newline, "end of line after a declaration")?;
    }
    Ok(Program { decls })
}

/// Parses one expression, for tests and for expression bodies in other skins.
pub fn parse_expr(src: &str) -> Result<Expr, Error> {
    parse_expr_at(src, Pos { line: 1, col: 1 })
}

/// The tokens of `src` as they sit in a file where `src` starts at `at`
/// and every later line of `src` starts in the same column.
fn lex_at(src: &str, at: Pos) -> Result<Vec<(Tok, Pos)>, Error> {
    let moved = |p: Pos| Pos {
        line: p.line.saturating_add(at.line.saturating_sub(1)),
        col: p.col.saturating_add(at.col.saturating_sub(1)),
    };
    let mut toks = lex(src).map_err(|e| Error::at(moved(e.pos), e.msg))?;
    for tok in &mut toks {
        tok.1 = moved(tok.1);
    }
    Ok(toks)
}

/// Parses the body of a function held in another skin's file at `at`:
/// one expression, or the statements of a block.
pub fn parse_expr_at(src: &str, at: Pos) -> Result<Expr, Error> {
    let mut p = Parser {
        toks: lex_at(src, at)?,
        at: 0,
        depth: 0,
        high: 0,
    };
    let e = p.block_until_eof()?;
    Ok(e)
}

/// Parses one expression and nothing more, as a contract is, held in
/// another skin's file at `at`.
pub fn parse_contract_at(src: &str, at: Pos) -> Result<Expr, Error> {
    let mut p = Parser {
        toks: lex_at(src, at)?,
        at: 0,
        depth: 0,
        high: 0,
    };
    let e = p.expr()?;
    p.only_the_end("the end of the expression")?;
    Ok(e)
}

/// Parses one type, for the types of the built-in functions.
pub fn parse_type(src: &str) -> Result<TyExpr, Error> {
    parse_type_at(src, Pos { line: 1, col: 1 })
}

/// Parses one type held in another skin's file at `at`.
pub fn parse_type_at(src: &str, at: Pos) -> Result<TyExpr, Error> {
    let mut p = Parser {
        toks: lex_at(src, at)?,
        at: 0,
        depth: 0,
        high: 0,
    };
    let t = p.ty()?;
    p.only_the_end("the end of the type")?;
    Ok(t)
}

struct Parser {
    toks: Vec<(Tok, Pos)>,
    at: usize,
    /// How many nested constructs are open; see `MAX_DEPTH`.
    depth: u32,
    /// An upper bound on the height of every tree finished so far inside
    /// the construct being parsed, in the units of `MAX_CHAIN`.
    high: u32,
}

/// Limit on the height of an expression, counted as one per level of
/// nesting and one per link of a chain of infix operators, pipes or postfix
/// steps. A chain leans left one level per link, so its height is its
/// length plus the height of its tallest operand; chains inside chains add
/// up. With `MAX_DEPTH` this bounds the depth of the tree, so later passes
/// may walk it recursively.
pub const MAX_CHAIN: u32 = 1000;

/// Deepest nesting the parser accepts. Past it the input is refused with
/// an error, so that no input can exhaust the stack.
pub const MAX_DEPTH: u32 = 200;

type PResult<T> = Result<T, Error>;

impl Parser {
    /// Nothing but line ends may be left.
    fn only_the_end(&mut self, want: &str) -> PResult<()> {
        while self.is(&Tok::Newline) {
            self.next();
        }
        if !self.is(&Tok::Eof) {
            return self.err(want);
        }
        Ok(())
    }

    /// Runs one nesting production, refusing input nested past `MAX_DEPTH`.
    fn nested<T>(&mut self, f: fn(&mut Self) -> PResult<T>) -> PResult<T> {
        if self.depth >= MAX_DEPTH {
            return Err(Error::at(
                self.pos(),
                format!("nesting deeper than {MAX_DEPTH} levels"),
            ));
        }
        self.depth += 1;
        let outer = std::mem::replace(&mut self.high, 0);
        let r = f(self);
        self.depth -= 1;
        self.high = outer.max(self.high + 1);
        r
    }

    /// Starts a chain: the heights of its operands are collected apart
    /// from what was finished before it. Returns what to hand to
    /// `chain_end`.
    fn chain_start(&mut self) -> u32 {
        std::mem::replace(&mut self.high, 0)
    }

    /// Counts one more link of the chain that has `links` so far.
    fn link(&mut self, links: &mut u32) -> PResult<()> {
        *links += 1;
        if self.high + *links > MAX_CHAIN {
            return Err(Error::at(
                self.pos(),
                format!("operator chains deeper than {MAX_CHAIN} links"),
            ));
        }
        Ok(())
    }

    /// Ends a chain of `links` links: its height is that of its tallest
    /// operand plus one per link.
    fn chain_end(&mut self, outer: u32, links: u32) {
        self.high = outer.max(self.high + links);
    }

    fn ty(&mut self) -> PResult<TyExpr> {
        self.nested(Self::ty_inner)
    }

    fn stmt(&mut self) -> PResult<Stmt> {
        self.nested(Self::stmt_inner)
    }

    fn expr(&mut self) -> PResult<Expr> {
        self.nested(Self::expr_inner)
    }

    fn pattern(&mut self) -> PResult<Pattern> {
        self.nested(Self::pattern_inner)
    }

    fn unary(&mut self) -> PResult<Expr> {
        self.nested(Self::unary_inner)
    }

    /// Comma-separated items up to and including the closing bracket. A
    /// comma must be followed by another item.
    fn comma_list<T>(&mut self, close: &str, item: fn(&mut Self) -> PResult<T>) -> PResult<Vec<T>> {
        let mut items = Vec::new();
        if !self.is_sym(close) {
            loop {
                items.push(item(self)?);
                if !self.eat(",") {
                    break;
                }
            }
        }
        self.expect(close)?;
        Ok(items)
    }

    fn peek(&self) -> &Tok {
        &self.toks[self.at.min(self.toks.len() - 1)].0
    }

    fn peek2(&self) -> &Tok {
        &self.toks[(self.at + 1).min(self.toks.len() - 1)].0
    }

    fn peek3(&self) -> &Tok {
        &self.toks[(self.at + 2).min(self.toks.len() - 1)].0
    }

    fn pos(&self) -> Pos {
        self.toks[self.at.min(self.toks.len() - 1)].1
    }

    fn next(&mut self) -> Tok {
        let t = self.peek().clone();
        if self.at < self.toks.len() - 1 {
            self.at += 1;
        }
        t
    }

    fn is(&self, t: &Tok) -> bool {
        self.peek() == t
    }

    fn is_sym(&self, s: &str) -> bool {
        matches!(self.peek(), Tok::Sym(x) if *x == s)
    }

    fn eat(&mut self, s: &str) -> bool {
        let hit = self.is_sym(s);
        if hit {
            self.next();
        }
        hit
    }

    fn err<T>(&self, want: &str) -> PResult<T> {
        Err(self.expected(want))
    }

    fn expected(&self, want: &str) -> Error {
        let found = match self.peek() {
            Tok::Int(n) => format!("`{n}`"),
            Tok::Float(x) => format!("`{x}`"),
            Tok::Str(_) => "a string".to_string(),
            Tok::Lower(s) | Tok::Upper(s) => format!("`{s}`"),
            Tok::Sym(s) => format!("`{}`", s.trim_start_matches('#')),
            Tok::Newline => "end of line".to_string(),
            Tok::Indent => "an indented block".to_string(),
            Tok::Dedent => "end of block".to_string(),
            Tok::Eof => "end of file".to_string(),
        };
        Error::at(self.pos(), format!("expected {want}, found {found}"))
    }

    fn expect(&mut self, s: &str) -> PResult<()> {
        if self.eat(s) {
            Ok(())
        } else {
            self.err(&format!("`{s}`"))
        }
    }

    fn expect_tok(&mut self, t: &Tok, want: &str) -> PResult<()> {
        if self.is(t) {
            self.next();
            Ok(())
        } else {
            self.err(want)
        }
    }

    fn lower(&mut self, want: &str) -> PResult<String> {
        if let Tok::Lower(s) = self.peek().clone() {
            self.next();
            Ok(s)
        } else {
            self.err(want)
        }
    }

    fn upper(&mut self, want: &str) -> PResult<String> {
        if let Tok::Upper(s) = self.peek().clone() {
            self.next();
            Ok(s)
        } else {
            self.err(want)
        }
    }

    // ---- declarations -------------------------------------------------

    fn decl(&mut self) -> PResult<Decl> {
        if self.is_sym("type") {
            self.type_decl().map(Decl::Type)
        } else {
            self.fn_decl().map(Decl::Fn)
        }
    }

    fn type_decl(&mut self) -> PResult<TypeDecl> {
        let pos = self.pos();
        self.expect("type")?;
        let name = self.upper("a type name starting with a capital letter")?;
        let mut params = Vec::new();
        while let Tok::Lower(p) = self.peek().clone() {
            self.next();
            params.push(p);
        }
        self.expect(":=")?;
        let body = if self.is_sym("{") {
            self.record_type()?
        } else {
            self.variants()?
        };
        Ok(TypeDecl {
            name,
            params,
            body,
            pos,
        })
    }

    fn record_type(&mut self) -> PResult<TypeBody> {
        self.expect("{")?;
        let mut fields = Vec::new();
        loop {
            let name = self.lower("a field name")?;
            self.expect(":")?;
            fields.push((name, self.ty()?));
            if !self.eat(",") {
                break;
            }
        }
        self.expect("}")?;
        Ok(TypeBody::Record(fields))
    }

    fn variants(&mut self) -> PResult<TypeBody> {
        let indented = self.is(&Tok::Newline) && *self.peek2() == Tok::Indent;
        if indented {
            self.next();
            self.next();
        }
        let mut vs = Vec::new();
        loop {
            self.expect("|")?;
            let name = self.upper("a constructor name starting with a capital letter")?;
            let mut args = Vec::new();
            while self.starts_ty_atom() {
                args.push(self.ty_atom()?);
            }
            vs.push((name, args));
            if self.is_sym("|") {
                continue;
            }
            if indented && self.is(&Tok::Newline) && matches!(self.peek2(), Tok::Sym("|")) {
                self.next();
                continue;
            }
            break;
        }
        if indented {
            self.expect_tok(&Tok::Newline, "end of line")?;
            self.expect_tok(&Tok::Dedent, "end of the type's block")?;
        }
        Ok(TypeBody::Variants(vs))
    }

    fn fn_decl(&mut self) -> PResult<FnDecl> {
        let pos = self.pos();
        let (mut total, mut tool) = (false, false);
        while self.is_sym("total") || self.is_sym("tool") {
            total |= self.eat("total");
            tool |= self.eat("tool");
        }
        self.expect("def")?;
        let name = self.lower("a function name")?;
        let mut params = Vec::new();
        while self.eat("(") {
            self.binder(&mut params)?;
        }
        self.expect(":")?;
        let ret = self.ty()?;
        // Contracts may sit on indented lines; the body then shares that block.
        let header_block = self.is(&Tok::Newline) && *self.peek2() == Tok::Indent;
        if header_block {
            self.next();
            self.next();
        }
        let (mut requires, mut ensures) = (Vec::new(), Vec::new());
        while self.is_sym("requires") || self.is_sym("ensures") {
            let list = if self.eat("requires") {
                &mut requires
            } else {
                self.next();
                &mut ensures
            };
            // Optional Rattle-style named contract clause: `requires small: n < 100`
            if matches!(self.peek(), Tok::Lower(_)) && *self.peek2() == Tok::Sym(":") {
                self.next();
                self.next();
            }
            list.push(self.expr()?);
            if header_block && self.is(&Tok::Newline) && !matches!(self.peek2(), Tok::Sym(":=")) {
                self.next();
            }
        }
        if header_block && requires.is_empty() && ensures.is_empty() {
            return self.err("`requires` or `ensures`");
        }
        self.expect(":=")?;
        let body = if header_block {
            self.header_block_body()?
        } else if tool && self.is_sym("tool") {
            self.next();
            let at = self.pos();
            let Tok::Str(url) = self.peek().clone() else {
                return self.err("the address of the tool, a string");
            };
            self.next();
            remote(&url, &name, &params, at)?
        } else {
            self.body()?
        };
        Ok(FnDecl {
            name,
            total,
            tool,
            export: false,
            params,
            ret,
            requires,
            ensures,
            body,
            pos,
        })
    }

    /// The rest of `(a b : T)` after the opening parenthesis.
    fn binder(&mut self, params: &mut Vec<(String, TyExpr)>) -> PResult<()> {
        let mut names = vec![self.lower("a parameter name")?];
        while let Tok::Lower(n) = self.peek().clone() {
            self.next();
            names.push(n);
        }
        self.expect(":")?;
        let ty = self.ty()?;
        self.expect(")")?;
        params.extend(names.into_iter().map(|n| (n, ty.clone())));
        Ok(())
    }

    /// The body of a function whose contracts opened an indented block.
    fn header_block_body(&mut self) -> PResult<Expr> {
        if self.is(&Tok::Newline) && *self.peek2() == Tok::Indent {
            let e = self.body()?;
            self.expect_tok(&Tok::Newline, "end of line")?;
            self.expect_tok(&Tok::Dedent, "end of the function")?;
            return Ok(e);
        }
        if self.is(&Tok::Newline) {
            self.next();
            return self.block_rest();
        }
        let e = self.expr()?;
        self.expect_tok(&Tok::Newline, "end of line")?;
        self.expect_tok(&Tok::Dedent, "end of the function")?;
        Ok(e)
    }

    // ---- types --------------------------------------------------------

    fn ty_inner(&mut self) -> PResult<TyExpr> {
        let mut parts = vec![self.ty_operand()?];
        while self.eat("->") {
            parts.push(self.ty_operand()?);
        }
        let ret = parts.pop().unwrap_or(TyExpr::Unknown);
        if parts.is_empty() {
            return Ok(ret);
        }
        Ok(TyExpr::Fn(parts, Box::new(ret)))
    }

    /// One side of an arrow.
    fn ty_operand(&mut self) -> PResult<TyExpr> {
        if self.eat("secret") {
            return Ok(TyExpr::Secret(Box::new(self.ty_app()?)));
        }
        self.ty_app()
    }

    fn ty_app(&mut self) -> PResult<TyExpr> {
        // Only a bare name takes arguments; `(Vec) f64` does not.
        let named = matches!(self.peek(), Tok::Lower(_) | Tok::Upper(_));
        let head = self.ty_atom()?;
        let TyExpr::Name(name, _) = &head else {
            return Ok(head);
        };
        if !named {
            return Ok(head);
        }
        let mut args = Vec::new();
        while self.starts_ty_atom() {
            args.push(self.ty_atom()?);
        }
        Ok(TyExpr::Name(name.clone(), args))
    }

    fn starts_ty_atom(&self) -> bool {
        matches!(
            self.peek(),
            Tok::Lower(_) | Tok::Upper(_) | Tok::Int(_) | Tok::Sym("(" | "?")
        )
    }

    fn ty_atom(&mut self) -> PResult<TyExpr> {
        let t = match self.peek().clone() {
            Tok::Lower(s) | Tok::Upper(s) => TyExpr::Name(s, Vec::new()),
            Tok::Int(n) => TyExpr::Size(n),
            Tok::Sym("?") => TyExpr::Unknown,
            Tok::Sym("(") => {
                self.next();
                let mut items = self.comma_list(")", Self::ty)?;
                return Ok(if items.len() == 1 {
                    items.remove(0)
                } else {
                    TyExpr::Tuple(items)
                });
            }
            _ => return self.err("a type"),
        };
        self.next();
        Ok(t)
    }

    // ---- blocks and statements ----------------------------------------

    /// An expression on the same line, or an indented block.
    fn body(&mut self) -> PResult<Expr> {
        if self.is(&Tok::Newline) && *self.peek2() == Tok::Indent {
            self.next();
            self.next();
            self.block_rest()
        } else {
            self.expr()
        }
    }

    /// Statements up to and including the closing `Dedent`.
    fn block_rest(&mut self) -> PResult<Expr> {
        let pos = self.pos();
        let mut stmts = Vec::new();
        loop {
            stmts.push(self.stmt()?);
            self.expect_tok(&Tok::Newline, "end of line")?;
            if self.is(&Tok::Dedent) {
                self.next();
                break;
            }
        }
        Ok(block_of(stmts, pos))
    }

    fn block_until_eof(&mut self) -> PResult<Expr> {
        let pos = self.pos();
        let mut stmts = Vec::new();
        while !self.is(&Tok::Eof) {
            stmts.push(self.stmt()?);
            self.expect_tok(&Tok::Newline, "end of line")?;
        }
        if stmts.is_empty() {
            return self.err("an expression");
        }
        Ok(block_of(stmts, pos))
    }

    /// A loop body: an indented block, or one statement on the same line.
    fn stmt_body(&mut self) -> PResult<Expr> {
        if self.is(&Tok::Newline) && *self.peek2() == Tok::Indent {
            return self.body();
        }
        let pos = self.pos();
        let s = self.stmt()?;
        Ok(block_of(vec![s], pos))
    }

    fn stmt_inner(&mut self) -> PResult<Stmt> {
        let pos = self.pos();
        if self.eat("let") {
            return self.let_rest(pos);
        }
        if self.eat("for") {
            let var = self.lower("a loop variable")?;
            self.expect("in")?;
            let lo = self.additive()?;
            self.expect("..")?;
            let hi = self.additive()?;
            self.expect("do")?;
            return Ok(Stmt::For {
                var,
                lo,
                hi,
                body: self.stmt_body()?,
                pos,
            });
        }
        if self.eat("while") {
            let cond = self.expr()?;
            self.expect("do")?;
            return Ok(Stmt::While {
                cond,
                body: self.stmt_body()?,
                pos,
            });
        }
        let named = matches!(self.peek(), Tok::Lower(_));
        let e = self.expr()?;
        if self.is_sym(":=") {
            if !named || !is_place(&e) {
                return self.err("a name, a field or an indexed name before `:=`");
            }
            self.next();
            return Ok(Stmt::Assign {
                target: e,
                value: self.body()?,
                pos,
            });
        }
        Ok(Stmt::Expr(e))
    }

    /// `let` forms, after the keyword.
    fn let_rest(&mut self, pos: Pos) -> PResult<Stmt> {
        if self.eat("⟨") {
            let size = self.lower("a name for the length")?;
            self.expect(",")?;
            let name = self.lower("a name for the vector")?;
            self.expect("⟩")?;
            self.expect(":=")?;
            return Ok(Stmt::Open {
                size,
                name,
                value: self.body()?,
                pos,
            });
        }
        let mutable = self.eat("mut");
        let pat = self.pattern()?;
        let ty = if self.eat(":") {
            Some(self.ty()?)
        } else {
            None
        };
        self.expect(":=")?;
        Ok(Stmt::Let {
            mutable,
            pat,
            ty,
            value: self.body()?,
            pos,
        })
    }

    // ---- expressions ---------------------------------------------------

    fn expr_inner(&mut self) -> PResult<Expr> {
        let pos = self.pos();
        let kind = if self.eat("if") {
            self.if_rest()?
        } else if self.eat("match") {
            let scrutinee = self.pipe()?;
            ExprKind::Match(Box::new(scrutinee), self.arms()?)
        } else if self.eat("fun") {
            self.fun_rest()?
        } else {
            return self.pipe();
        };
        Ok(Expr { kind, pos })
    }

    fn if_rest(&mut self) -> PResult<ExprKind> {
        let cond = self.expr()?;
        self.expect("then")?;
        let then = self.body()?;
        if self.is(&Tok::Newline) && matches!(self.peek2(), Tok::Sym("else")) {
            self.next();
        }
        let other = if self.eat("else") {
            Some(Box::new(self.body()?))
        } else {
            None
        };
        Ok(ExprKind::If(Box::new(cond), Box::new(then), other))
    }

    fn fun_rest(&mut self) -> PResult<ExprKind> {
        let mut params = Vec::new();
        loop {
            let name = match self.peek() {
                Tok::Lower(p) => p.clone(),
                Tok::Sym("_") => "_".to_string(),
                _ => break,
            };
            self.next();
            params.push(name);
        }
        if params.is_empty() {
            return self.err("a parameter name after `fun`");
        }
        self.expect("=>")?;
        Ok(ExprKind::Fun(params, Box::new(self.body()?)))
    }

    fn arms(&mut self) -> PResult<Vec<Arm>> {
        let indented = self.is(&Tok::Newline)
            && *self.peek2() == Tok::Indent
            && matches!(self.peek3(), Tok::Sym("|"));
        if indented {
            self.next();
            self.next();
        }
        let mut arms = Vec::new();
        loop {
            if self.is(&Tok::Newline) && matches!(self.peek2(), Tok::Sym("|")) {
                self.next();
            }
            if !self.eat("|") {
                break;
            }
            let pat = self.pattern()?;
            self.expect("=>")?;
            arms.push(Arm {
                pat,
                body: self.body()?,
            });
        }
        if arms.is_empty() {
            return self.err("`|` starting a match arm");
        }
        if indented {
            self.expect_tok(&Tok::Newline, "end of line")?;
            self.expect_tok(&Tok::Dedent, "end of the match arms")?;
        }
        Ok(arms)
    }

    fn pattern_inner(&mut self) -> PResult<Pattern> {
        if let Tok::Upper(name) = self.peek().clone() {
            self.next();
            let mut args = Vec::new();
            while matches!(
                self.peek(),
                Tok::Lower(_)
                    | Tok::Upper(_)
                    | Tok::Int(_)
                    | Tok::Str(_)
                    | Tok::Sym("_" | "(" | "true" | "false")
            ) {
                args.push(self.pattern_atom()?);
            }
            return Ok(Pattern::Ctor(name, args));
        }
        let p = self.pattern_atom()?;
        if let Pattern::Var(name) = &p {
            if self.is_sym("+") {
                self.next();
                return match self.peek().clone() {
                    Tok::Int(k) if k > 0 => {
                        self.next();
                        Ok(Pattern::Succ(name.clone(), k))
                    }
                    _ => self.err("a positive integer after `+` in a pattern"),
                };
            }
        }
        Ok(p)
    }

    fn pattern_atom(&mut self) -> PResult<Pattern> {
        let p = match self.peek().clone() {
            Tok::Sym("_") => Pattern::Wild,
            Tok::Lower(s) => Pattern::Var(s),
            Tok::Upper(s) => Pattern::Ctor(s, Vec::new()),
            Tok::Int(n) => Pattern::Int(n),
            Tok::Str(s) => Pattern::Str(s),
            Tok::Sym("true") => Pattern::Bool(true),
            Tok::Sym("false") => Pattern::Bool(false),
            Tok::Sym("(") => {
                self.next();
                let mut items = self.comma_list(")", Self::pattern)?;
                return Ok(if items.len() == 1 {
                    items.remove(0)
                } else {
                    Pattern::Tuple(items)
                });
            }
            _ => return self.err("a pattern"),
        };
        self.next();
        Ok(p)
    }

    fn pipe(&mut self) -> PResult<Expr> {
        let (outer, mut links) = (self.chain_start(), 0);
        let mut left = self.binary(0)?;
        while self.is_sym("|>") {
            let pos = self.pos();
            self.link(&mut links)?;
            self.next();
            let right = self.binary(0)?;
            // `x |> f a` is `f a x`.
            left = match right.kind {
                ExprKind::App(f, mut args) => {
                    args.push(left);
                    Expr {
                        kind: ExprKind::App(f, args),
                        pos,
                    }
                }
                _ => Expr {
                    kind: ExprKind::App(Box::new(right), vec![left]),
                    pos,
                },
            };
        }
        self.chain_end(outer, links);
        Ok(left)
    }

    fn additive(&mut self) -> PResult<Expr> {
        self.binary(3)
    }

    /// Binary operators by precedence level: 0 `||`, 1 `&&`, 2 comparison,
    /// 3 `+ -`, 4 `* / %`.
    fn binary(&mut self, level: u8) -> PResult<Expr> {
        if level > 4 {
            return self.unary();
        }
        let (outer, mut links) = (self.chain_start(), 0);
        let mut left = self.binary(level + 1)?;
        loop {
            let op = match (level, self.peek()) {
                (0, Tok::Sym("||")) => BinOp::Or,
                (1, Tok::Sym("&&")) => BinOp::And,
                (2, Tok::Sym("==")) => BinOp::Eq,
                (2, Tok::Sym("!=")) => BinOp::Ne,
                (2, Tok::Sym("<")) => BinOp::Lt,
                (2, Tok::Sym("<=")) => BinOp::Le,
                (2, Tok::Sym(">")) => BinOp::Gt,
                (2, Tok::Sym(">=")) => BinOp::Ge,
                (3, Tok::Sym("+")) => BinOp::Add,
                (3, Tok::Sym("-")) => BinOp::Sub,
                (4, Tok::Sym("*")) => BinOp::Mul,
                (4, Tok::Sym("/")) => BinOp::Div,
                (4, Tok::Sym("%")) => BinOp::Rem,
                _ => break,
            };
            let pos = self.pos();
            self.link(&mut links)?;
            self.next();
            let right = self.binary(level + 1)?;
            left = Expr {
                kind: ExprKind::Bin(op, Box::new(left), Box::new(right)),
                pos,
            };
            if level == 2 {
                if matches!(self.peek(), Tok::Sym("==" | "!=" | "<" | "<=" | ">" | ">=")) {
                    return self.err("one comparison; use `&&` to chain comparisons");
                }
                break;
            }
        }
        self.chain_end(outer, links);
        Ok(left)
    }

    fn unary_inner(&mut self) -> PResult<Expr> {
        let pos = self.pos();
        if self.eat("-") {
            let e = self.unary()?;
            return Ok(Expr {
                kind: ExprKind::Un(UnOp::Neg, Box::new(e)),
                pos,
            });
        }
        if self.eat("!") {
            let e = self.unary()?;
            return Ok(Expr {
                kind: ExprKind::Un(UnOp::Not, Box::new(e)),
                pos,
            });
        }
        self.app()
    }

    /// The two built-ins a keyword starts: `secret.matches`, and
    /// `declassify authorization`, a way out of `secret` that names
    /// where to (one place).
    fn keyword_name(&mut self, pos: Pos) -> PResult<Expr> {
        let name = if self.eat("secret") {
            self.expect(".")?;
            if !matches!(self.peek(), Tok::Lower(s) if s == "matches") {
                return self.err("`matches`");
            }
            "secret.matches"
        } else {
            self.next();
            if !matches!(self.peek(), Tok::Lower(s) if s == "authorization") {
                return self.err("`authorization`, the one place `declassify` sends to");
            }
            "declassify.authorization"
        };
        self.next();
        let kind = ExprKind::Var(name.into());
        Ok(Expr { kind, pos })
    }

    fn starts_atom(&self) -> bool {
        matches!(
            self.peek(),
            Tok::Int(_)
                | Tok::Float(_)
                | Tok::Str(_)
                | Tok::Lower(_)
                | Tok::Upper(_)
                | Tok::Sym("(" | "[" | "{" | "true" | "false" | "secret" | "declassify")
        )
    }

    fn app(&mut self) -> PResult<Expr> {
        let pos = self.pos();
        let head = self.postfix()?;
        let mut args = Vec::new();
        while self.starts_atom() {
            args.push(self.postfix()?);
        }
        Ok(if args.is_empty() {
            head
        } else {
            Expr {
                kind: ExprKind::App(Box::new(head), args),
                pos,
            }
        })
    }

    fn postfix(&mut self) -> PResult<Expr> {
        let (outer, mut links) = (self.chain_start(), 0);
        let mut e = self.atom()?;
        loop {
            let pos = self.pos();
            if matches!(self.peek(), Tok::Sym("." | "#[" | "?")) {
                self.link(&mut links)?;
            }
            if self.eat(".") {
                let kind = match self.peek().clone() {
                    Tok::Lower(name) => ExprKind::Field(Box::new(e), name),
                    Tok::Int(i) if i <= u64::from(u32::MAX) => {
                        ExprKind::Proj(Box::new(e), i as u32)
                    }
                    _ => return self.err("a field name or a tuple position after `.`"),
                };
                self.next();
                e = Expr { kind, pos };
            } else if self.eat("#[") {
                let i = self.expr()?;
                self.expect("]")?;
                e = Expr {
                    kind: ExprKind::Index(Box::new(e), Box::new(i)),
                    pos,
                };
            } else if self.eat("?") {
                e = Expr {
                    kind: ExprKind::Try(Box::new(e)),
                    pos,
                };
            } else {
                self.chain_end(outer, links);
                return Ok(e);
            }
        }
    }

    fn atom(&mut self) -> PResult<Expr> {
        let pos = self.pos();
        let kind = match self.peek().clone() {
            Tok::Int(n) => ExprKind::Int(n),
            Tok::Float(x) => ExprKind::Float(x),
            Tok::Str(s) => ExprKind::Str(s),
            Tok::Lower(s) => ExprKind::Var(s),
            Tok::Upper(s) => ExprKind::Ctor(s),
            Tok::Sym("secret" | "declassify") => return self.keyword_name(pos),
            Tok::Sym("true") => ExprKind::Bool(true),
            Tok::Sym("false") => ExprKind::Bool(false),
            Tok::Sym("(") => {
                self.next();
                let mut items = self.comma_list(")", Self::expr)?;
                if items.len() == 1 {
                    return Ok(items.remove(0));
                }
                return Ok(Expr {
                    kind: ExprKind::Tuple(items),
                    pos,
                });
            }
            Tok::Sym("[") => {
                self.next();
                let kind = ExprKind::List(self.comma_list("]", Self::expr)?);
                return Ok(Expr { kind, pos });
            }
            Tok::Sym("{") => {
                self.next();
                let kind = ExprKind::Record(self.record_fields()?);
                return Ok(Expr { kind, pos });
            }
            _ => return self.err("an expression"),
        };
        self.next();
        Ok(Expr { kind, pos })
    }

    fn record_fields(&mut self) -> PResult<Vec<(String, Expr)>> {
        let mut fields = Vec::new();
        loop {
            let name = self.lower("a field name")?;
            self.expect(":=")?;
            fields.push((name, self.expr()?));
            if !self.eat(",") {
                break;
            }
        }
        self.expect("}")?;
        Ok(fields)
    }
}

/// What may stand left of `:=`: a name, then fields and indexes.
fn is_place(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Var(_) => true,
        ExprKind::Field(inner, _) | ExprKind::Index(inner, _) => is_place(inner),
        _ => false,
    }
}

fn block_of(mut stmts: Vec<Stmt>, pos: Pos) -> Expr {
    if stmts.len() == 1 {
        if let Stmt::Expr(_) = &stmts[0] {
            if let Some(Stmt::Expr(e)) = stmts.pop() {
                return e;
            }
        }
    }
    Expr {
        kind: ExprKind::Block(stmts),
        pos,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Prints an expression in a fully parenthesised form for assertions.
    fn show(e: &Expr) -> String {
        match &e.kind {
            ExprKind::Int(n) => n.to_string(),
            ExprKind::Float(x) => format!("{x:?}"),
            ExprKind::Str(s) => format!("{s:?}"),
            ExprKind::Bool(b) => b.to_string(),
            ExprKind::Var(s) | ExprKind::Ctor(s) => s.clone(),
            ExprKind::App(f, args) => {
                let a: Vec<String> = args.iter().map(show).collect();
                format!("({} {})", show(f), a.join(" "))
            }
            ExprKind::Bin(op, l, r) => format!("({} {} {})", show(l), op.symbol(), show(r)),
            ExprKind::Un(UnOp::Neg, x) => format!("(- {})", show(x)),
            ExprKind::Un(UnOp::Not, x) => format!("(! {})", show(x)),
            ExprKind::If(c, t, None) => format!("(if {} {})", show(c), show(t)),
            ExprKind::If(c, t, Some(o)) => format!("(if {} {} {})", show(c), show(t), show(o)),
            ExprKind::Match(s, arms) => {
                let a: Vec<String> = arms
                    .iter()
                    .map(|a| format!("{:?}=>{}", a.pat, show(&a.body)))
                    .collect();
                format!("(match {} {})", show(s), a.join(" "))
            }
            ExprKind::Fun(ps, b) => format!("(fun {} => {})", ps.join(" "), show(b)),
            ExprKind::Field(x, n) => format!("{}.{n}", show(x)),
            ExprKind::Proj(x, i) => format!("{}.{i}", show(x)),
            ExprKind::Index(x, i) => format!("{}[{}]", show(x), show(i)),
            ExprKind::Try(x) => format!("{}?", show(x)),
            ExprKind::Tuple(xs) => {
                format!("({})", xs.iter().map(show).collect::<Vec<_>>().join(", "))
            }
            ExprKind::List(xs) => {
                format!("[{}]", xs.iter().map(show).collect::<Vec<_>>().join(", "))
            }
            ExprKind::Record(fs) => {
                let a: Vec<String> = fs
                    .iter()
                    .map(|(n, v)| format!("{n} := {}", show(v)))
                    .collect();
                format!("{{{}}}", a.join(", "))
            }
            ExprKind::Block(stmts) => {
                let a: Vec<String> = stmts.iter().map(show_stmt).collect();
                format!("{{ {} }}", a.join("; "))
            }
        }
    }

    fn show_stmt(s: &Stmt) -> String {
        match s {
            Stmt::Let {
                mutable,
                pat,
                value,
                ..
            } => {
                format!(
                    "let{} {pat:?} := {}",
                    if *mutable { " mut" } else { "" },
                    show(value)
                )
            }
            Stmt::Open {
                size, name, value, ..
            } => format!("open {size} {name} := {}", show(value)),
            Stmt::Assign { target, value, .. } => format!("{} := {}", show(target), show(value)),
            Stmt::For {
                var, lo, hi, body, ..
            } => {
                format!("for {var} in {}..{} do {}", show(lo), show(hi), show(body))
            }
            Stmt::While { cond, body, .. } => format!("while {} do {}", show(cond), show(body)),
            Stmt::Expr(e) => show(e),
        }
    }

    fn ex(src: &str) -> String {
        show(&parse_expr(src).unwrap())
    }

    fn func(src: &str) -> FnDecl {
        match parse(src).unwrap().decls.remove(0) {
            Decl::Fn(f) => f,
            Decl::Type(_) => panic!("expected a function"),
        }
    }

    #[test]
    fn precedence_and_associativity() {
        assert_eq!(ex("1 + 2 * 3"), "(1 + (2 * 3))");
        assert_eq!(ex("1 - 2 - 3"), "((1 - 2) - 3)");
        assert_eq!(ex("a < b && c || d"), "(((a < b) && c) || d)");
        assert_eq!(ex("-a * b"), "((- a) * b)");
        assert_eq!(ex("!a && b"), "((! a) && b)");
        assert_eq!(ex("(1 + 2) * 3"), "((1 + 2) * 3)");
        assert_eq!(ex("a % b / c"), "((a % b) / c)");
        assert!(parse_expr("a < b < c").is_err());
    }

    #[test]
    fn application_binds_tighter_than_operators() {
        assert_eq!(ex("f x y + g z"), "((f x y) + (g z))");
        assert_eq!(ex("sum (a * b)"), "(sum (a * b))");
        assert_eq!(ex("f x.len xs[0]"), "(f x.len xs[0])");
        assert_eq!(ex("f [1, 2]"), "(f [1, 2])");
        assert_eq!(ex("Some 1"), "(Some 1)");
        assert_eq!(ex("f - 1"), "(f - 1)");
    }

    #[test]
    fn postfix_forms() {
        assert_eq!(ex("p.x.y"), "p.x.y");
        assert_eq!(ex("t.0"), "t.0");
        assert_eq!(ex("xs[i + 1]"), "xs[(i + 1)]");
        assert_eq!(ex("read p?"), "(read p?)");
        assert_eq!(ex("(read p)?"), "(read p)?");
        assert!(parse_expr("p.").is_err());
    }

    #[test]
    fn pipes_put_the_left_side_last() {
        assert_eq!(ex("x |> f"), "(f x)");
        assert_eq!(ex("x |> f a |> g"), "(g (f a x))");
        assert_eq!(ex("model \"m\" |> predict t"), "(predict t (model \"m\"))");
    }

    #[test]
    fn literals_tuples_lists_records() {
        assert_eq!(ex("()"), "()");
        assert_eq!(ex("(1, 2.5, \"s\", true)"), "(1, 2.5, \"s\", true)");
        assert_eq!(ex("[]"), "[]");
        assert_eq!(ex("[1, 2]"), "[1, 2]");
        assert_eq!(ex("{x := 1, y := f 2}"), "{x := 1, y := (f 2)}");
        assert!(parse_expr("{}").is_err());
        assert!(parse_expr("(1, ").is_err());
    }

    #[test]
    fn if_forms() {
        assert_eq!(ex("if a then 1 else 2"), "(if a 1 2)");
        assert_eq!(ex("if a then\n  1\nelse\n  2"), "(if a 1 2)");
        assert_eq!(
            ex("if a then 1 else if b then 2 else 3"),
            "(if a 1 (if b 2 3))"
        );
        assert_eq!(ex("if a then\n  x := 1\ny"), "{ (if a { x := 1 }); y }");
        assert!(parse_expr("if a 1").is_err());
    }

    #[test]
    fn match_forms() {
        let want = "(match n Int(0)=>1 Succ(\"k\", 1)=>(k * 2))";
        assert_eq!(ex("match n\n| 0 => 1\n| k + 1 => k * 2"), want);
        assert_eq!(ex("match n | 0 => 1 | k + 1 => k * 2"), want);
        assert_eq!(ex("match n\n  | 0 => 1\n  | k + 1 => k * 2"), want);
        assert!(parse_expr("match n").is_err());
        assert!(parse_expr("match n | k + 0 => 1").is_err());
    }

    #[test]
    fn patterns() {
        let e = parse_expr("match v | Some (Pair a _) => a | None => 0 | (x, \"s\", true) => x")
            .unwrap();
        let ExprKind::Match(_, arms) = e.kind else {
            panic!()
        };
        assert_eq!(
            arms[0].pat,
            Pattern::Ctor(
                "Some".into(),
                vec![Pattern::Ctor(
                    "Pair".into(),
                    vec![Pattern::Var("a".into()), Pattern::Wild]
                )]
            )
        );
        assert_eq!(arms[1].pat, Pattern::Ctor("None".into(), vec![]));
        assert_eq!(
            arms[2].pat,
            Pattern::Tuple(vec![
                Pattern::Var("x".into()),
                Pattern::Str("s".into()),
                Pattern::Bool(true)
            ])
        );
        assert!(parse_expr("match v | + => 1").is_err());
    }

    #[test]
    fn arm_bodies_may_be_blocks() {
        assert_eq!(
            ex("match n\n| 0 =>\n  let a := 1\n  a\n| _ => 2"),
            "(match n Int(0)=>{ let Var(\"a\") := 1; a } Wild=>2)"
        );
    }

    #[test]
    fn lambdas() {
        assert_eq!(ex("fun x y => x + y"), "(fun x y => (x + y))");
        assert_eq!(ex("map (fun x => x * 2) xs"), "(map (fun x => (x * 2)) xs)");
        assert_eq!(ex("fun _ => 1"), "(fun _ => 1)");
        assert_eq!(ex("fun _ _0 => _0"), "(fun _ _0 => _0)");
        assert!(parse_expr("fun => 1").is_err());
    }

    #[test]
    fn statements() {
        assert_eq!(
            ex("let mut s := 0\nfor i in 0..n do\n  s := s + i\ns"),
            "{ let mut Var(\"s\") := 0; for i in 0..n do { s := (s + i) }; s }"
        );
        assert_eq!(
            ex("while a < b do a := a + 1\na"),
            "{ while (a < b) do { a := (a + 1) }; a }"
        );
        assert_eq!(ex("xs[i] := 1\nxs"), "{ xs[i] := 1; xs }");
        assert_eq!(
            ex("let (a, b) := p\na"),
            "{ let Tuple([Var(\"a\"), Var(\"b\")]) := p; a }"
        );
        assert_eq!(ex("let ⟨n, v⟩ := xs\nv"), "{ open n v := xs; v }");
        assert_eq!(
            ex("let x :=\n  let y := 1\n  y\nx"),
            "{ let Var(\"x\") := { let Var(\"y\") := 1; y }; x }"
        );
        assert!(parse_expr("f x := 1").is_err());
        assert!(parse_expr("for i in 0 do 1").is_err());
        assert!(parse_expr("let := 1").is_err());
    }

    #[test]
    fn typed_let() {
        let e = parse_expr("let x : Nat := 1\nx").unwrap();
        let ExprKind::Block(stmts) = e.kind else {
            panic!()
        };
        let Stmt::Let { ty, .. } = &stmts[0] else {
            panic!()
        };
        assert_eq!(*ty, Some(TyExpr::Name("Nat".into(), vec![])));
    }

    #[test]
    fn function_declarations() {
        let f = func("def dot (a b : Vec f64 n) : f64 :=\n  sum (a * b)");
        assert_eq!(f.name, "dot");
        assert_eq!(f.params.len(), 2);
        let vec_ty = TyExpr::Name(
            "Vec".into(),
            vec![
                TyExpr::Name("f64".into(), vec![]),
                TyExpr::Name("n".into(), vec![]),
            ],
        );
        assert_eq!(f.params[1], ("b".to_string(), vec_ty));
        assert_eq!(show(&f.body), "(sum (a * b))");
        assert!(!f.total && !f.tool);

        let f = func("total def fact (n : Nat) : Nat :=\n  match n\n  | 0 => 1\n  | k + 1 => (k + 1) * fact k");
        assert!(f.total);
        assert_eq!(
            show(&f.body),
            "(match n Int(0)=>1 Succ(\"k\", 1)=>((k + 1) * (fact k)))"
        );

        let f = func("def main : Int := 42");
        assert!(f.params.is_empty());
        assert_eq!(show(&f.body), "42");
    }

    #[test]
    fn contracts_inline_and_on_their_own_lines() {
        let f = func("def f (x : Int) : Int requires x > 0 ensures result > x := x + 1");
        assert_eq!((f.requires.len(), f.ensures.len()), (1, 1));
        let f = func(
            "tool def classify (text : Str) : Result Label Err\n  requires text.len > 0 :=\n  model \"m\" |> predict text",
        );
        assert!(f.tool);
        assert_eq!(show(&f.requires[0]), "(text.len > 0)");
        assert_eq!(show(&f.body), "(predict text (model \"m\"))");
        let f = func(
            "def g (x : Int) : Int\n  requires x > 0\n  ensures result > 0 :=\n  let y := x\n  y",
        );
        assert_eq!((f.requires.len(), f.ensures.len()), (1, 1));
        assert_eq!(show(&f.body), "{ let Var(\"y\") := x; y }");
        let f = func("def h (x : Int) : Int\n  requires x > 0 := x");
        assert_eq!(show(&f.body), "x");
    }

    #[test]
    fn types() {
        let f = func("def f (g : Int -> Int -> Bool) (s : secret Str) (v : Vec f64 ?) (t : (Int, Str)) (m : Vec (Vec f64 3) n) : () := ()");
        assert_eq!(
            f.params[0].1,
            TyExpr::Fn(
                vec![
                    TyExpr::Name("Int".into(), vec![]),
                    TyExpr::Name("Int".into(), vec![])
                ],
                Box::new(TyExpr::Name("Bool".into(), vec![]))
            )
        );
        assert_eq!(
            f.params[1].1,
            TyExpr::Secret(Box::new(TyExpr::Name("Str".into(), vec![])))
        );
        assert_eq!(
            f.params[2].1,
            TyExpr::Name(
                "Vec".into(),
                vec![TyExpr::Name("f64".into(), vec![]), TyExpr::Unknown]
            )
        );
        assert_eq!(
            f.params[3].1.clone(),
            TyExpr::Tuple(vec![
                TyExpr::Name("Int".into(), vec![]),
                TyExpr::Name("Str".into(), vec![])
            ])
        );
        let TyExpr::Name(_, args) = &f.params[4].1 else {
            panic!()
        };
        assert_eq!(
            args[0],
            TyExpr::Name(
                "Vec".into(),
                vec![TyExpr::Name("f64".into(), vec![]), TyExpr::Size(3)]
            )
        );
        assert_eq!(f.ret, TyExpr::Tuple(vec![]));
        assert!(parse("def f (x : ) : Int := 1").is_err());
        assert!(parse("def f (x : Int) : := 1").is_err());
    }

    #[test]
    fn type_declarations() {
        let p = parse("type Label := | Pos | Neg\ntype Point := {x : f64, y : f64}\ntype Tree a :=\n  | Leaf\n  | Node (Tree a) a (Tree a)").unwrap();
        assert_eq!(p.decls.len(), 3);
        let Decl::Type(t) = &p.decls[0] else { panic!() };
        assert_eq!(
            t.body,
            TypeBody::Variants(vec![("Pos".into(), vec![]), ("Neg".into(), vec![])])
        );
        let Decl::Type(t) = &p.decls[1] else { panic!() };
        let TypeBody::Record(fields) = &t.body else {
            panic!()
        };
        assert_eq!(fields.len(), 2);
        let Decl::Type(t) = &p.decls[2] else { panic!() };
        assert_eq!(t.params, vec!["a".to_string()]);
        let TypeBody::Variants(vs) = &t.body else {
            panic!()
        };
        assert_eq!(vs[1].1.len(), 3);
        assert!(parse("type t := | A").is_err());
        assert!(parse("type T := A").is_err());
        assert!(parse("type T := {X : Int}").is_err());
    }

    #[test]
    fn several_declarations_and_errors() {
        let p = parse("def a : Int := 1\n\n-- note\ndef b : Int :=\n  a\n").unwrap();
        assert_eq!(p.decls.len(), 2);
        assert!(parse("def a : Int := 1 def b : Int := 2").is_err());
        assert!(parse("def : Int := 1").is_err());
        assert!(parse("def A : Int := 1").is_err());
        assert!(parse("def a (X : Int) : Int := 1").is_err());
        assert!(parse("def a : Int = 1").is_err());
        let e = parse("def a : Int :=\n  let x := \n").unwrap_err();
        assert_eq!((e.pos.line, e.pos.col), (2, 11));
        let e = parse("def a : Int := 1 +\ndef b : Int := 2\n").unwrap_err();
        assert_eq!((e.pos.line, e.pos.col), (1, 19));
        let e = parse("def a : Int := xs[1").unwrap_err();
        assert_eq!((e.pos.line, e.pos.col), (1, 18));
    }

    #[test]
    fn review_cases() {
        // `secret` on the left of an arrow.
        let p = parse("def f (g : secret Int -> Bool) : Int := 1").unwrap();
        let Decl::Fn(f) = &p.decls[0] else {
            panic!("not a function")
        };
        assert_eq!(
            f.params[0].1,
            TyExpr::Fn(
                vec![TyExpr::Secret(Box::new(TyExpr::Name("Int".into(), vec![])))],
                Box::new(TyExpr::Name("Bool".into(), vec![]))
            )
        );
        // Constructors and variables are different nodes.
        let e = parse_expr("Some x").unwrap();
        let ExprKind::App(head, args) = e.kind else {
            panic!("not an application")
        };
        assert_eq!(head.kind, ExprKind::Ctor("Some".into()));
        assert_eq!(args[0].kind, ExprKind::Var("x".into()));
        // Nested tuple positions.
        assert_eq!(ex("t.0.1"), "t.0.1");
        // Places left of `:=`.
        assert!(parse_expr("p.x := 1").is_ok());
        assert!(parse_expr("p.xs[0].y := 1").is_ok());
        assert!(parse_expr("f x := 1").is_err());
        assert!(parse_expr("t.0 := 1").is_err());
        assert!(parse_expr("(p).x := 1").is_err());
        // The index bracket after `?` and after a record.
        assert_eq!(ex("read p?[0]"), "(read p?[0])");
        let e = parse_expr("{x := 1}[0]").unwrap();
        assert!(matches!(e.kind, ExprKind::Index(..)));
        // A keyword is not a name: the bracket after it opens a list.
        assert_eq!(ex("if c then[1] else[2]"), "(if c [1] [2])");
        // Only a bare type name takes arguments.
        assert!(parse("def f (x : (Vec) f64) : Int := 1").is_err());
        // A comma must be followed by another item, everywhere.
        for src in ["(1,)", "[1,]", "match v | (x,) => 1"] {
            assert!(parse_expr(src).is_err(), "{src}");
        }
        assert!(parse("def f (x : (Int,)) : Int := 1").is_err());
        assert_eq!(ex("(1)"), "1");
        // A body indented deeper than its contracts.
        let p =
            parse("def g (x : Int) : Int\n  requires x > 0 :=\n    let y := x\n    y\n").unwrap();
        let Decl::Fn(g) = &p.decls[0] else {
            panic!("not a function")
        };
        assert_eq!(g.requires.len(), 1);
        assert!(matches!(&g.body.kind, ExprKind::Block(b) if b.len() == 2));
        // An indented header must hold a contract.
        assert!(parse("def g : Int\n  := 1\n").is_err());
    }

    #[test]
    fn errors_at_end_of_input_do_not_move_backwards() {
        for src in [
            "def a :",
            "def a : Int := match x | ",
            "def a : Int := x.",
            "def a : Int := match x | k +",
        ] {
            let e = parse(src).unwrap_err();
            assert!(e.msg.contains("found end of"), "{src}: {}", e.msg);
        }
    }

    #[test]
    fn deep_nesting_is_refused_not_a_crash() {
        let ok = format!("{}1{}", "(".repeat(50), ")".repeat(50));
        assert_eq!(ex(&ok), "1");
        let n = 100_000;
        let close = ")".repeat(n);
        let deep = [
            format!("{}1{close}", "(".repeat(n)),
            format!("{}1", "- ".repeat(n)),
            format!("{}true", "! ".repeat(n)),
            format!("{}1{close}", "f (".repeat(n)),
            format!("match v | {}x{close} => 1", "(".repeat(n)),
        ];
        for src in &deep {
            let e = parse_expr(src).unwrap_err();
            assert!(e.msg.contains("nesting deeper"), "{}", e.msg);
        }
        let ty = format!("def f (x : {}Int{close}) : Int := 1", "(".repeat(n));
        assert!(parse(&ty).unwrap_err().msg.contains("nesting deeper"));
        // Flat chains lean left one level per link, so they are bounded too.
        assert!(parse_expr(&format!("1{}", " + 1".repeat(900))).is_ok());
        assert!(parse_expr(&format!("x{}", ".a".repeat(900))).is_ok());
        let chains = [
            format!("1{}", " + 1".repeat(n)),
            format!("1{}", " * 1".repeat(n)),
            format!("a{}", " && a".repeat(n)),
            format!("x{}", " |> f".repeat(n)),
            format!("x{}", ".a".repeat(n)),
            format!("x{}", "[0]".repeat(n)),
            format!("x{}", "?".repeat(n)),
        ];
        for src in &chains {
            let e = parse_expr(src).unwrap_err();
            assert!(e.msg.contains("chains deeper"), "{}", e.msg);
        }
        // A chain inside a chain adds to its height.
        let mut inside = String::from("1");
        for _ in 0..2 {
            inside = format!("({inside}{})", " + 1".repeat(400));
        }
        assert!(parse_expr(&inside).is_ok());
        for tail in [" + 1", " |> f", ".a"] {
            let src = format!("({inside}){}", tail.repeat(400));
            let e = parse_expr(&src).unwrap_err();
            assert!(e.msg.contains("chains deeper"), "{}", e.msg);
            let src = format!("1 + ({inside}){}", tail.repeat(400));
            assert!(parse_expr(&src).is_err());
        }
        // Chains side by side do not add up.
        let many = format!("[{}]", vec!["1 + 1 + 1"; 2000].join(", "));
        assert!(parse_expr(&many).is_ok());
        let loops = "while c do ".repeat(100_000);
        assert!(parse_expr(&loops)
            .unwrap_err()
            .msg
            .contains("nesting deeper"));
    }

    #[test]
    fn declassify_names_the_one_place_it_sends_to() {
        let f = func("def f (k : secret Str) : () := declassify authorization k");
        let ExprKind::App(head, args) = &f.body.kind else {
            panic!("not an application: {:?}", f.body.kind);
        };
        assert_eq!(head.kind, ExprKind::Var("declassify.authorization".into()));
        assert_eq!(args.len(), 1);
        // As an argument it needs no brackets, and neither does
        // `secret.matches`.
        assert!(parse_expr("f declassify authorization").is_ok());
        assert!(parse_expr("f secret.matches").is_ok());
        for other in [
            "declassify print k",
            "declassify output k",
            "declassify k",
            "declassify \"authorization\" k",
            "declassify Authorization k",
            "declassify",
            "declassify.authorization k",
        ] {
            let why = parse_expr(other).unwrap_err().msg;
            assert!(
                why.contains("the one place `declassify` sends to"),
                "{other}: {why}"
            );
        }
    }

    #[test]
    fn secret_matches_is_one_name() {
        let f = func("def f (k : secret Str) : Bool := secret.matches k \"a\"");
        let ExprKind::App(head, args) = &f.body.kind else {
            panic!("{:?}", f.body.kind);
        };
        assert_eq!(head.kind, ExprKind::Var("secret.matches".into()));
        assert_eq!(args.len(), 2);
        for (src, want) in [
            ("def f : Bool := secret", "expected `.`, found end of line"),
            ("def f : Bool := secret k", "expected `.`, found `k`"),
            (
                "def f : Bool := secret.match k",
                "expected `matches`, found `match`",
            ),
            (
                "def f : Bool := secret.len",
                "expected `matches`, found `len`",
            ),
            (
                "def f : Bool := secret.",
                "expected `matches`, found end of line",
            ),
        ] {
            let e = parse(src).unwrap_err();
            assert!(e.to_string().ends_with(want), "{e}");
        }
    }

    #[test]
    fn error_messages_name_what_was_found() {
        for (src, needle) in [
            ("def a : Int := )", "`)`"),
            ("def a : Int := 1 2.5 +", "end of line"),
            ("def a : Int := \"s\" +", "end of line"),
            ("def a : Int :=\n  1\n    2", "indented block"),
            ("def a : Int := if", "end of line"),
            ("def a : Int := f Some +", "end of line"),
            ("def a : Int := xs[1", "unclosed bracket"),
            ("def a : Int := (1 2.5 x \"s\" 3 ]", "`]`"),
            ("def a : Int := (1.5 ]", "`]`"),
        ] {
            let e = parse(src).unwrap_err();
            assert!(e.msg.contains(needle), "{src}: {}", e.msg);
        }
        assert!(parse("def a : Int := 1\n  + 2\n3")
            .unwrap_err()
            .msg
            .contains("`3`"));
        assert!(parse("def a : Int := \"x\" \"y\" 1.5\n\"s\"")
            .unwrap_err()
            .msg
            .contains("a string"));
        assert!(parse("def a : Int := 1\n1.5")
            .unwrap_err()
            .msg
            .contains("`1.5`"));
        assert!(parse("type T := | A\n  | B\nX").is_err());
    }
}
