//! Independent recursive-descent parser written directly from `grammar/core.ebnf`.

use crate::ast::{
    Arm, BinOp, Binder, Body, Contract, ContractKind, Decl, Expr, FnBody, FnDecl, LoopBody,
    Pattern, PlaceStep, Program, Stmt, TypeBody, TypeDecl, TypeExpr, UnOp, Variant,
};
use crate::error::{ErrorKind, OracleError, Pos};
use crate::lexer::{lex, Keyword, Symbol, Token, TokenKind};

/// Maximum nesting depth permitted by `grammar/core.ebnf`.
pub const MAX_NESTING: usize = 200;

/// Maximum infix, pipe, or postfix chain depth permitted by `grammar/core.ebnf`.
pub const MAX_CHAIN: usize = 1000;

/// Parses a complete Ruchy terse program directly according to `grammar/core.ebnf`.
pub fn parse_program(src: &str) -> Result<Program, OracleError> {
    let tokens = lex(src)?;
    let mut parser = Parser {
        tokens,
        at: 0,
        depth: 0,
    };
    parser.parse_program()
}

struct Parser {
    tokens: Vec<Token>,
    at: usize,
    depth: usize,
}

impl Parser {
    fn peek(&self) -> &Token {
        self.tokens
            .get(self.at)
            .unwrap_or_else(|| self.tokens.last().expect("lexer always emits Eof"))
    }

    fn peek_n(&self, offset: usize) -> &Token {
        self.tokens
            .get(self.at + offset)
            .unwrap_or_else(|| self.tokens.last().expect("lexer always emits Eof"))
    }

    fn pos(&self) -> Pos {
        self.peek().pos
    }

    fn bump(&mut self) -> Token {
        let tok = self.peek().clone();
        if self.at + 1 < self.tokens.len() {
            self.at += 1;
        }
        tok
    }

    fn is_kw(&self, kw: Keyword) -> bool {
        matches!(self.peek().kind, TokenKind::Kw(k) if k == kw)
    }

    fn is_sym(&self, sym: Symbol) -> bool {
        matches!(self.peek().kind, TokenKind::Sym(s) if s == sym)
    }

    fn eat_kw(&mut self, kw: Keyword) -> bool {
        if self.is_kw(kw) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn eat_sym(&mut self, sym: Symbol) -> bool {
        if self.is_sym(sym) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn expect_kw(&mut self, kw: Keyword) -> Result<(), OracleError> {
        if self.eat_kw(kw) {
            Ok(())
        } else {
            Err(OracleError::syntax(
                self.pos(),
                format!("expected keyword `{}`", kw.as_str()),
            ))
        }
    }

    fn expect_sym(&mut self, sym: Symbol, label: &str) -> Result<(), OracleError> {
        if self.eat_sym(sym) {
            Ok(())
        } else {
            Err(OracleError::syntax(self.pos(), format!("expected {label}")))
        }
    }

    fn expect_newline(&mut self, context: &str) -> Result<(), OracleError> {
        if matches!(self.peek().kind, TokenKind::Newline) {
            self.bump();
            Ok(())
        } else {
            Err(OracleError::syntax(
                self.pos(),
                format!("expected newline {context}"),
            ))
        }
    }

    fn expect_indent(&mut self, context: &str) -> Result<(), OracleError> {
        if matches!(self.peek().kind, TokenKind::Indent) {
            self.bump();
            Ok(())
        } else {
            Err(OracleError::syntax(
                self.pos(),
                format!("expected indented block {context}"),
            ))
        }
    }

    fn expect_dedent(&mut self, context: &str) -> Result<(), OracleError> {
        if matches!(self.peek().kind, TokenKind::Dedent) {
            self.bump();
            Ok(())
        } else {
            Err(OracleError::syntax(
                self.pos(),
                format!("expected dedent {context}"),
            ))
        }
    }

    fn expect_lower(&mut self, context: &str) -> Result<String, OracleError> {
        match &self.peek().kind {
            TokenKind::Lower(_) => match self.bump().kind {
                TokenKind::Lower(s) => Ok(s),
                _ => unreachable!(),
            },
            _ => Err(OracleError::syntax(
                self.pos(),
                format!("expected lowercase identifier {context}"),
            )),
        }
    }

    fn expect_upper(&mut self, context: &str) -> Result<String, OracleError> {
        match &self.peek().kind {
            TokenKind::Upper(_) => match self.bump().kind {
                TokenKind::Upper(s) => Ok(s),
                _ => unreachable!(),
            },
            _ => Err(OracleError::syntax(
                self.pos(),
                format!("expected uppercase identifier {context}"),
            )),
        }
    }

    fn enter_nest(&mut self) -> Result<(), OracleError> {
        self.depth += 1;
        if self.depth > MAX_NESTING {
            return Err(OracleError::limit(
                self.pos(),
                format!("nesting exceeds {MAX_NESTING} levels"),
            ));
        }
        Ok(())
    }

    fn exit_nest(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    fn check_chain(&self, chain: usize) -> Result<(), OracleError> {
        if chain > MAX_CHAIN {
            return Err(OracleError::limit(
                self.pos(),
                format!("chain depth exceeds {MAX_CHAIN} links"),
            ));
        }
        Ok(())
    }

    // program ::= { decl NEWLINE }
    fn parse_program(&mut self) -> Result<Program, OracleError> {
        let mut decls = Vec::new();
        while !matches!(self.peek().kind, TokenKind::Eof) {
            decls.push(self.parse_decl()?);
            self.expect_newline("after declaration")?;
        }
        Ok(Program { decls })
    }

    // decl ::= typedecl | fndecl
    fn parse_decl(&mut self) -> Result<Decl, OracleError> {
        if self.is_kw(Keyword::Type) {
            Ok(Decl::Type(self.parse_typedecl()?))
        } else {
            Ok(Decl::Fn(self.parse_fndecl()?))
        }
    }

    // typedecl ::= "type" UPPER { LOWER } ":=" ( record | variants )
    fn parse_typedecl(&mut self) -> Result<TypeDecl, OracleError> {
        self.expect_kw(Keyword::Type)?;
        let name = self.expect_upper("for type name")?;
        let mut params = Vec::new();
        while matches!(self.peek().kind, TokenKind::Lower(_)) {
            params.push(self.expect_lower("for type parameter")?);
        }
        self.expect_sym(Symbol::ColonEq, "`:=`")?;
        let body = if self.is_sym(Symbol::LBrace) {
            TypeBody::Record(self.parse_record()?)
        } else {
            TypeBody::Variants(self.parse_variants()?)
        };
        Ok(TypeDecl { name, params, body })
    }

    // record ::= "{" field { "," field } "}"
    // field  ::= LOWER ":" type
    fn parse_record(&mut self) -> Result<Vec<(String, TypeExpr)>, OracleError> {
        self.expect_sym(Symbol::LBrace, "`{`")?;
        let mut fields = Vec::new();
        let first_name = self.expect_lower("for record field")?;
        self.expect_sym(Symbol::Colon, "`:`")?;
        let (first_ty, _) = self.parse_type()?;
        fields.push((first_name, first_ty));
        while self.eat_sym(Symbol::Comma) {
            let fname = self.expect_lower("for record field after `,`")?;
            self.expect_sym(Symbol::Colon, "`:`")?;
            let (fty, _) = self.parse_type()?;
            fields.push((fname, fty));
        }
        self.expect_sym(Symbol::RBrace, "`}`")?;
        Ok(fields)
    }

    // variants ::= variant { variant } | NEWLINE INDENT variant { [ NEWLINE ] variant } NEWLINE DEDENT
    fn parse_variants(&mut self) -> Result<Vec<Variant>, OracleError> {
        let mut out = Vec::new();
        if matches!(self.peek().kind, TokenKind::Newline) {
            self.bump();
            self.expect_indent("for variants")?;
            out.push(self.parse_variant()?);
            loop {
                if self.is_sym(Symbol::Pipe) {
                    out.push(self.parse_variant()?);
                } else if matches!(self.peek().kind, TokenKind::Newline)
                    && matches!(self.peek_n(1).kind, TokenKind::Sym(Symbol::Pipe))
                {
                    self.bump();
                    out.push(self.parse_variant()?);
                } else {
                    break;
                }
            }
            self.expect_newline("before dedent in variants")?;
            self.expect_dedent("at end of variants")?;
        } else {
            out.push(self.parse_variant()?);
            while self.is_sym(Symbol::Pipe) {
                out.push(self.parse_variant()?);
            }
        }
        Ok(out)
    }

    // variant ::= "|" UPPER { tyatom }
    fn parse_variant(&mut self) -> Result<Variant, OracleError> {
        self.expect_sym(Symbol::Pipe, "`|`")?;
        let name = self.expect_upper("for variant name")?;
        let mut fields = Vec::new();
        while self.can_start_tyatom() {
            let (fty, _) = self.parse_tyatom()?;
            fields.push(fty);
        }
        Ok(Variant { name, fields })
    }

    // fndecl ::= { "total" | "tool" } "def" LOWER { binder } ":" type
    //            ( { contract } ":=" ( body | "tool" STRING ) | header )
    fn parse_fndecl(&mut self) -> Result<FnDecl, OracleError> {
        let mut total = false;
        let mut tool = false;
        loop {
            if self.eat_kw(Keyword::Total) {
                total = true;
            } else if self.eat_kw(Keyword::Tool) {
                tool = true;
            } else {
                break;
            }
        }
        self.expect_kw(Keyword::Def)?;
        let name = self.expect_lower("for function name")?;
        let mut binders = Vec::new();
        while self.is_sym(Symbol::LParen) {
            binders.push(self.parse_binder()?);
        }
        self.expect_sym(Symbol::Colon, "`:`")?;
        let (ret_ty, _) = self.parse_type()?;

        if matches!(self.peek().kind, TokenKind::Newline)
            && matches!(self.peek_n(1).kind, TokenKind::Indent)
        {
            let (contracts, body) = self.parse_header()?;
            return Ok(FnDecl {
                total,
                tool,
                name,
                binders,
                ret_ty,
                contracts,
                body: FnBody::Body(body),
            });
        }

        let mut contracts = Vec::new();
        while self.is_kw(Keyword::Requires) || self.is_kw(Keyword::Ensures) {
            contracts.push(self.parse_contract()?);
        }
        self.expect_sym(Symbol::ColonEq, "`:=`")?;
        let body = if self.eat_kw(Keyword::Tool) {
            match self.peek().kind.clone() {
                TokenKind::Str(url) => {
                    self.bump();
                    FnBody::RemoteTool(url)
                }
                _ => {
                    return Err(OracleError::syntax(
                        self.pos(),
                        "expected string address after `tool`",
                    ));
                }
            }
        } else {
            FnBody::Body(self.parse_body()?.0)
        };

        Ok(FnDecl {
            total,
            tool,
            name,
            binders,
            ret_ty,
            contracts,
            body,
        })
    }

    // header ::= NEWLINE INDENT contract { [ NEWLINE ] contract } ":="
    //            ( expr NEWLINE | NEWLINE block | body NEWLINE ) DEDENT
    fn parse_header(&mut self) -> Result<(Vec<Contract>, Body), OracleError> {
        self.expect_newline("before indented header")?;
        self.expect_indent("for function header")?;
        let mut contracts = vec![self.parse_contract()?];
        loop {
            if self.is_kw(Keyword::Requires) || self.is_kw(Keyword::Ensures) {
                contracts.push(self.parse_contract()?);
            } else if matches!(self.peek().kind, TokenKind::Newline)
                && matches!(
                    self.peek_n(1).kind,
                    TokenKind::Kw(Keyword::Requires | Keyword::Ensures)
                )
            {
                self.bump();
                contracts.push(self.parse_contract()?);
            } else {
                break;
            }
        }
        self.expect_sym(Symbol::ColonEq, "`:=`")?;

        let body = if matches!(self.peek().kind, TokenKind::Newline) {
            if matches!(self.peek_n(1).kind, TokenKind::Indent) {
                // body NEWLINE DEDENT
                let (b, _) = self.parse_body()?;
                self.expect_newline("after indented header body")?;
                b
            } else {
                // NEWLINE block DEDENT
                self.bump();
                Body::Block(self.parse_block()?.0)
            }
        } else {
            // expr NEWLINE DEDENT
            let (e, _) = self.parse_expr()?;
            self.expect_newline("after header expression")?;
            Body::Expr(Box::new(e))
        };

        self.expect_dedent("at end of function header")?;
        Ok((contracts, body))
    }

    // binder ::= "(" LOWER { LOWER } ":" type ")"
    fn parse_binder(&mut self) -> Result<Binder, OracleError> {
        self.expect_sym(Symbol::LParen, "`(`")?;
        let mut names = vec![self.expect_lower("for parameter name")?];
        while matches!(self.peek().kind, TokenKind::Lower(_)) {
            names.push(self.expect_lower("for parameter name")?);
        }
        self.expect_sym(Symbol::Colon, "`:`")?;
        let (ty, _) = self.parse_type()?;
        self.expect_sym(Symbol::RParen, "`)`")?;
        Ok(Binder { names, ty })
    }

    // contract ::= ( "requires" | "ensures" ) expr
    fn parse_contract(&mut self) -> Result<Contract, OracleError> {
        let kind = if self.eat_kw(Keyword::Requires) {
            ContractKind::Requires
        } else if self.eat_kw(Keyword::Ensures) {
            ContractKind::Ensures
        } else {
            return Err(OracleError::syntax(
                self.pos(),
                "expected `requires` or `ensures`",
            ));
        };
        let (expr, _) = self.parse_expr()?;
        Ok(Contract { kind, expr })
    }

    // type ::= [ "secret" ] tyapp { "->" [ "secret" ] tyapp }
    fn parse_type(&mut self) -> Result<(TypeExpr, usize), OracleError> {
        self.enter_nest()?;
        let res = (|| {
            let mut parts = vec![self.parse_maybe_secret_tyapp()?];
            let mut arrows = 0usize;
            while self.eat_sym(Symbol::Arrow) {
                arrows += 1;
                self.check_chain(arrows)?;
                parts.push(self.parse_maybe_secret_tyapp()?);
            }
            let mut iter = parts.into_iter().rev();
            let (mut acc, mut acc_h) = iter.next().expect("non-empty");
            for (lhs, lhs_h) in iter {
                acc_h = acc_h.max(lhs_h).saturating_add(1);
                self.check_chain(acc_h)?;
                acc = TypeExpr::Fn(Box::new(lhs), Box::new(acc));
            }
            Ok((acc, acc_h))
        })();
        self.exit_nest();
        res
    }

    fn parse_maybe_secret_tyapp(&mut self) -> Result<(TypeExpr, usize), OracleError> {
        if self.eat_kw(Keyword::Secret) {
            let (inner, h) = self.parse_tyapp()?;
            let next_h = h.saturating_add(1);
            self.check_chain(next_h)?;
            Ok((TypeExpr::Secret(Box::new(inner)), next_h))
        } else {
            self.parse_tyapp()
        }
    }

    // tyapp ::= ( LOWER | UPPER ) { tyatom } | tyatom
    fn parse_tyapp(&mut self) -> Result<(TypeExpr, usize), OracleError> {
        match self.peek().kind.clone() {
            TokenKind::Lower(name) | TokenKind::Upper(name) => {
                self.bump();
                let mut args = Vec::new();
                let mut max_h = 0usize;
                while self.can_start_tyatom() {
                    let (arg, h) = self.parse_tyatom()?;
                    max_h = max_h.max(h);
                    args.push(arg);
                }
                if args.is_empty() {
                    Ok((TypeExpr::Name(name), 0))
                } else {
                    let next_h = max_h.saturating_add(1);
                    self.check_chain(next_h)?;
                    Ok((TypeExpr::App(name, args), next_h))
                }
            }
            _ => self.parse_tyatom(),
        }
    }

    fn can_start_tyatom(&self) -> bool {
        matches!(
            self.peek().kind,
            TokenKind::Lower(_)
                | TokenKind::Upper(_)
                | TokenKind::Int(_)
                | TokenKind::Sym(Symbol::Question | Symbol::LParen)
        )
    }

    // tyatom ::= LOWER | UPPER | INT | "?" | "(" [ type { "," type } ] ")"
    fn parse_tyatom(&mut self) -> Result<(TypeExpr, usize), OracleError> {
        match self.peek().kind.clone() {
            TokenKind::Lower(s) | TokenKind::Upper(s) => {
                self.bump();
                Ok((TypeExpr::Name(s), 0))
            }
            TokenKind::Int(n) => {
                self.bump();
                Ok((TypeExpr::Int(n), 0))
            }
            TokenKind::Sym(Symbol::Question) => {
                self.bump();
                Ok((TypeExpr::Wildcard, 0))
            }
            TokenKind::Sym(Symbol::LParen) => {
                self.bump();
                if self.eat_sym(Symbol::RParen) {
                    Ok((TypeExpr::Tuple(Vec::new()), 0))
                } else {
                    let (first, first_h) = self.parse_type()?;
                    if self.eat_sym(Symbol::Comma) {
                        let (second, second_h) = self.parse_type()?;
                        let mut max_h = first_h.max(second_h);
                        let mut elems = vec![first, second];
                        while self.eat_sym(Symbol::Comma) {
                            let (next, h) = self.parse_type()?;
                            max_h = max_h.max(h);
                            elems.push(next);
                        }
                        self.expect_sym(Symbol::RParen, "`)`")?;
                        let next_h = max_h.saturating_add(1);
                        self.check_chain(next_h)?;
                        Ok((TypeExpr::Tuple(elems), next_h))
                    } else {
                        self.expect_sym(Symbol::RParen, "`)`")?;
                        Ok((first, first_h))
                    }
                }
            }
            _ => Err(OracleError::syntax(self.pos(), "expected type atom")),
        }
    }

    // body ::= expr | NEWLINE INDENT block DEDENT
    fn parse_body(&mut self) -> Result<(Body, usize), OracleError> {
        if matches!(self.peek().kind, TokenKind::Newline) {
            self.bump();
            self.expect_indent("for block body")?;
            self.enter_nest()?;
            let res = (|| {
                let (stmts, max_h) = self.parse_block()?;
                self.expect_dedent("at end of block body")?;
                let height = max_h.saturating_add(1);
                self.check_chain(height)?;
                Ok((Body::Block(stmts), height))
            })();
            self.exit_nest();
            res
        } else {
            let (e, h) = self.parse_expr()?;
            Ok((Body::Expr(Box::new(e)), h))
        }
    }

    // block ::= stmt NEWLINE { stmt NEWLINE }
    fn parse_block(&mut self) -> Result<(Vec<Stmt>, usize), OracleError> {
        let mut stmts = Vec::new();
        let mut max_h = 0usize;
        loop {
            let (stmt, h) = self.parse_stmt()?;
            max_h = max_h.max(h);
            stmts.push(stmt);
            self.expect_newline("after statement")?;
            if matches!(self.peek().kind, TokenKind::Dedent | TokenKind::Eof) {
                break;
            }
        }
        Ok((stmts, max_h))
    }

    // stmt ::= let | open | for | while | assign | expr
    fn parse_stmt(&mut self) -> Result<(Stmt, usize), OracleError> {
        if self.is_kw(Keyword::Let) {
            if matches!(self.peek_n(1).kind, TokenKind::Sym(Symbol::LAngle)) {
                self.parse_open()
            } else {
                self.parse_let()
            }
        } else if self.is_kw(Keyword::For) {
            self.parse_for()
        } else if self.is_kw(Keyword::While) {
            self.parse_while()
        } else if matches!(self.peek().kind, TokenKind::Lower(_)) {
            if let Some(assign) = self.try_parse_assign()? {
                Ok(assign)
            } else {
                let (e, h) = self.parse_expr()?;
                Ok((Stmt::Expr(e), h))
            }
        } else {
            let (e, h) = self.parse_expr()?;
            Ok((Stmt::Expr(e), h))
        }
    }

    // let ::= "let" [ "mut" ] pattern [ ":" type ] ":=" body
    fn parse_let(&mut self) -> Result<(Stmt, usize), OracleError> {
        self.expect_kw(Keyword::Let)?;
        let mutable = self.eat_kw(Keyword::Mut);
        let pattern = self.parse_pattern()?;
        let ty = if self.eat_sym(Symbol::Colon) {
            Some(self.parse_type()?.0)
        } else {
            None
        };
        self.expect_sym(Symbol::ColonEq, "`:=`")?;
        let (value, h) = self.parse_body()?;
        let height = h.saturating_add(1);
        self.check_chain(height)?;
        Ok((
            Stmt::Let {
                mutable,
                pattern,
                ty,
                value,
            },
            height,
        ))
    }

    // open ::= "let" "⟨" LOWER "," LOWER "⟩" ":=" body
    fn parse_open(&mut self) -> Result<(Stmt, usize), OracleError> {
        self.expect_kw(Keyword::Let)?;
        self.expect_sym(Symbol::LAngle, "`⟨`")?;
        let left = self.expect_lower("for first open binding")?;
        self.expect_sym(Symbol::Comma, "`,`")?;
        let right = self.expect_lower("for second open binding")?;
        self.expect_sym(Symbol::RAngle, "`⟩`")?;
        self.expect_sym(Symbol::ColonEq, "`:=`")?;
        let (value, h) = self.parse_body()?;
        let height = h.saturating_add(1);
        self.check_chain(height)?;
        Ok((Stmt::Open { left, right, value }, height))
    }

    // for ::= "for" LOWER "in" additive ".." additive "do" loopbody
    fn parse_for(&mut self) -> Result<(Stmt, usize), OracleError> {
        self.enter_nest()?;
        let res = (|| {
            self.expect_kw(Keyword::For)?;
            let var = self.expect_lower("for loop variable")?;
            self.expect_kw(Keyword::In)?;
            let (start, sh) = self.parse_additive()?;
            self.expect_sym(Symbol::DotDot, "`..`")?;
            let (end, eh) = self.parse_additive()?;
            self.expect_kw(Keyword::Do)?;
            let (body, bh) = self.parse_loopbody()?;
            let height = sh.max(eh).max(bh).saturating_add(1);
            self.check_chain(height)?;
            Ok((
                Stmt::For {
                    var,
                    start,
                    end,
                    body,
                },
                height,
            ))
        })();
        self.exit_nest();
        res
    }

    // while ::= "while" expr "do" loopbody
    fn parse_while(&mut self) -> Result<(Stmt, usize), OracleError> {
        self.enter_nest()?;
        let res = (|| {
            self.expect_kw(Keyword::While)?;
            let (cond, ch) = self.parse_expr()?;
            self.expect_kw(Keyword::Do)?;
            let (body, bh) = self.parse_loopbody()?;
            let height = ch.max(bh).saturating_add(1);
            self.check_chain(height)?;
            Ok((Stmt::While { cond, body }, height))
        })();
        self.exit_nest();
        res
    }

    // loopbody ::= stmt | NEWLINE INDENT block DEDENT
    fn parse_loopbody(&mut self) -> Result<(LoopBody, usize), OracleError> {
        if matches!(self.peek().kind, TokenKind::Newline) {
            self.bump();
            self.expect_indent("for loop body")?;
            let (stmts, h) = self.parse_block()?;
            self.expect_dedent("at end of loop body")?;
            Ok((LoopBody::Block(stmts), h))
        } else {
            let (stmt, h) = self.parse_stmt()?;
            Ok((LoopBody::Stmt(Box::new(stmt)), h))
        }
    }

    // assign ::= LOWER { "." LOWER | IXOPEN expr "]" } ":=" body
    fn try_parse_assign(&mut self) -> Result<Option<(Stmt, usize)>, OracleError> {
        let saved_at = self.at;
        let saved_depth = self.depth;

        let TokenKind::Lower(root) = self.peek().kind.clone() else {
            return Ok(None);
        };
        self.bump();

        let Some((path, path_h)) = self.try_parse_place_steps()? else {
            self.at = saved_at;
            self.depth = saved_depth;
            return Ok(None);
        };

        if self.eat_sym(Symbol::ColonEq) {
            let (value, h) = self.parse_body()?;
            let height = h.max(path_h).saturating_add(1);
            self.check_chain(height)?;
            Ok(Some((Stmt::Assign { root, path, value }, height)))
        } else {
            self.at = saved_at;
            self.depth = saved_depth;
            Ok(None)
        }
    }

    fn try_parse_place_steps(&mut self) -> Result<Option<(Vec<PlaceStep>, usize)>, OracleError> {
        let mut path = Vec::new();
        let mut max_h = 0usize;
        while let Some(step) = self.try_parse_one_place_step()? {
            match step {
                Some((s, h)) => {
                    max_h = max_h.max(h);
                    path.push(s);
                    self.check_chain(path.len())?;
                }
                None => return Ok(None),
            }
        }
        Ok(Some((path, max_h)))
    }

    /// Returns `Ok(None)` when no further place step starts here,
    /// `Ok(Some(None))` when a malformed place step triggers backtrack,
    /// `Ok(Some(Some((step, height))))` on a valid step, or `Err(LimitExceeded)`.
    fn try_parse_one_place_step(
        &mut self,
    ) -> Result<Option<Option<(PlaceStep, usize)>>, OracleError> {
        if self.eat_sym(Symbol::Dot) {
            let TokenKind::Lower(field) = self.peek().kind.clone() else {
                return Ok(Some(None));
            };
            self.bump();
            return Ok(Some(Some((PlaceStep::Field(field), 0))));
        }
        if matches!(self.peek().kind, TokenKind::IxOpen) {
            self.bump();
            let (ix, ix_h) = match self.parse_expr() {
                Ok(pair) => pair,
                Err(e) if e.kind == ErrorKind::LimitExceeded => return Err(e),
                Err(_) => return Ok(Some(None)),
            };
            if !self.eat_sym(Symbol::RBrack) {
                return Ok(Some(None));
            }
            return Ok(Some(Some((PlaceStep::Index(ix), ix_h))));
        }
        Ok(None)
    }

    // expr ::= if | match | fun | pipe
    fn parse_expr(&mut self) -> Result<(Expr, usize), OracleError> {
        self.enter_nest()?;
        let res = if self.is_kw(Keyword::If) {
            self.parse_if()
        } else if self.is_kw(Keyword::Match) {
            self.parse_match()
        } else if self.is_kw(Keyword::Fun) {
            self.parse_fun()
        } else {
            self.parse_pipe()
        };
        self.exit_nest();
        res
    }

    // if ::= "if" expr "then" body [ [ NEWLINE ] "else" body ]
    fn parse_if(&mut self) -> Result<(Expr, usize), OracleError> {
        self.expect_kw(Keyword::If)?;
        let (cond, ch) = self.parse_expr()?;
        self.expect_kw(Keyword::Then)?;
        let (then_branch, th) = self.parse_body()?;
        let (else_branch, eh) = if self.eat_kw(Keyword::Else) {
            let (b, h) = self.parse_body()?;
            (Some(b), h)
        } else if matches!(self.peek().kind, TokenKind::Newline)
            && matches!(self.peek_n(1).kind, TokenKind::Kw(Keyword::Else))
        {
            self.bump();
            self.bump();
            let (b, h) = self.parse_body()?;
            (Some(b), h)
        } else {
            (None, 0)
        };
        let height = ch.max(th).max(eh).saturating_add(1);
        self.check_chain(height)?;
        Ok((
            Expr::If {
                cond: Box::new(cond),
                then_branch,
                else_branch,
            },
            height,
        ))
    }

    // match ::= "match" pipe arms
    fn parse_match(&mut self) -> Result<(Expr, usize), OracleError> {
        self.expect_kw(Keyword::Match)?;
        let (scrutinee, sh) = self.parse_pipe()?;
        let (arms, ah) = self.parse_arms()?;
        let height = sh.max(ah).saturating_add(1);
        self.check_chain(height)?;
        Ok((
            Expr::Match {
                scrutinee: Box::new(scrutinee),
                arms,
            },
            height,
        ))
    }

    // arms ::= [ NEWLINE ] arm { [ NEWLINE ] arm }
    //        | NEWLINE INDENT arm { [ NEWLINE ] arm } NEWLINE DEDENT
    fn parse_arms(&mut self) -> Result<(Vec<Arm>, usize), OracleError> {
        if matches!(self.peek().kind, TokenKind::Newline)
            && matches!(self.peek_n(1).kind, TokenKind::Indent)
        {
            self.bump();
            self.bump();
            let (arms, h) = self.parse_arm_seq()?;
            self.expect_newline("before dedent in match arms")?;
            self.expect_dedent("at end of match arms")?;
            Ok((arms, h))
        } else {
            if matches!(self.peek().kind, TokenKind::Newline)
                && matches!(self.peek_n(1).kind, TokenKind::Sym(Symbol::Pipe))
            {
                self.bump();
            }
            self.parse_arm_seq()
        }
    }

    fn parse_arm_seq(&mut self) -> Result<(Vec<Arm>, usize), OracleError> {
        let (first, mut max_h) = self.parse_arm()?;
        let mut arms = vec![first];
        while self.eat_arm_separator() {
            let (arm, h) = self.parse_arm()?;
            max_h = max_h.max(h);
            arms.push(arm);
        }
        Ok((arms, max_h))
    }

    fn eat_arm_separator(&mut self) -> bool {
        if self.is_sym(Symbol::Pipe) {
            true
        } else if matches!(self.peek().kind, TokenKind::Newline)
            && matches!(self.peek_n(1).kind, TokenKind::Sym(Symbol::Pipe))
        {
            self.bump();
            true
        } else {
            false
        }
    }

    // arm ::= "|" pattern "=>" body
    fn parse_arm(&mut self) -> Result<(Arm, usize), OracleError> {
        self.expect_sym(Symbol::Pipe, "`|`")?;
        let pattern = self.parse_pattern()?;
        self.expect_sym(Symbol::FatArrow, "`=>`")?;
        let (body, h) = self.parse_body()?;
        Ok((Arm { pattern, body }, h))
    }

    // fun   ::= "fun" param { param } "=>" body
    // param ::= LOWER | "_"
    fn parse_fun(&mut self) -> Result<(Expr, usize), OracleError> {
        self.expect_kw(Keyword::Fun)?;
        let mut params = vec![self.parse_param()?];
        while matches!(
            self.peek().kind,
            TokenKind::Lower(_) | TokenKind::Sym(Symbol::Underscore)
        ) {
            params.push(self.parse_param()?);
        }
        self.expect_sym(Symbol::FatArrow, "`=>`")?;
        let (body, h) = self.parse_body()?;
        let height = h.saturating_add(1);
        self.check_chain(height)?;
        Ok((Expr::Fun { params, body }, height))
    }

    fn parse_param(&mut self) -> Result<String, OracleError> {
        match self.peek().kind.clone() {
            TokenKind::Lower(s) => {
                self.bump();
                Ok(s)
            }
            TokenKind::Sym(Symbol::Underscore) => {
                self.bump();
                Ok("_".to_string())
            }
            _ => Err(OracleError::syntax(
                self.pos(),
                "expected parameter name or `_`",
            )),
        }
    }

    // pipe ::= or { "|>" or }
    fn parse_pipe(&mut self) -> Result<(Expr, usize), OracleError> {
        let (mut lhs, mut height) = self.parse_or()?;
        while self.eat_sym(Symbol::PipeGt) {
            let (rhs, rh) = self.parse_or()?;
            height = height.max(rh).saturating_add(1);
            self.check_chain(height)?;
            lhs = Expr::Bin {
                op: BinOp::Pipe,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok((lhs, height))
    }

    // or ::= and { "||" and }
    fn parse_or(&mut self) -> Result<(Expr, usize), OracleError> {
        let (mut lhs, mut height) = self.parse_and()?;
        while self.eat_sym(Symbol::OrOr) {
            let (rhs, rh) = self.parse_and()?;
            height = height.max(rh).saturating_add(1);
            self.check_chain(height)?;
            lhs = Expr::Bin {
                op: BinOp::Or,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok((lhs, height))
    }

    // and ::= compare { "&&" compare }
    fn parse_and(&mut self) -> Result<(Expr, usize), OracleError> {
        let (mut lhs, mut height) = self.parse_compare()?;
        while self.eat_sym(Symbol::AndAnd) {
            let (rhs, rh) = self.parse_compare()?;
            height = height.max(rh).saturating_add(1);
            self.check_chain(height)?;
            lhs = Expr::Bin {
                op: BinOp::And,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok((lhs, height))
    }

    // compare ::= additive [ ( "==" | "!=" | "<" | "<=" | ">" | ">=" ) additive ]
    fn parse_compare(&mut self) -> Result<(Expr, usize), OracleError> {
        let (lhs, lh) = self.parse_additive()?;
        let op = match self.peek().kind {
            TokenKind::Sym(Symbol::EqEq) => Some(BinOp::Eq),
            TokenKind::Sym(Symbol::BangEq) => Some(BinOp::Ne),
            TokenKind::Sym(Symbol::Lt) => Some(BinOp::Lt),
            TokenKind::Sym(Symbol::Le) => Some(BinOp::Le),
            TokenKind::Sym(Symbol::Gt) => Some(BinOp::Gt),
            TokenKind::Sym(Symbol::Ge) => Some(BinOp::Ge),
            _ => None,
        };
        if let Some(op) = op {
            self.bump();
            let (rhs, rh) = self.parse_additive()?;
            let height = lh.max(rh).saturating_add(1);
            self.check_chain(height)?;
            Ok((
                Expr::Bin {
                    op,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
                height,
            ))
        } else {
            Ok((lhs, lh))
        }
    }

    // additive ::= term { ( "+" | "-" ) term }
    fn parse_additive(&mut self) -> Result<(Expr, usize), OracleError> {
        let (mut lhs, mut height) = self.parse_term()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::Sym(Symbol::Plus) => BinOp::Add,
                TokenKind::Sym(Symbol::Minus) => BinOp::Sub,
                _ => break,
            };
            self.bump();
            let (rhs, rh) = self.parse_term()?;
            height = height.max(rh).saturating_add(1);
            self.check_chain(height)?;
            lhs = Expr::Bin {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok((lhs, height))
    }

    // term ::= unary { ( "*" | "/" | "%" ) unary }
    fn parse_term(&mut self) -> Result<(Expr, usize), OracleError> {
        let (mut lhs, mut height) = self.parse_unary()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::Sym(Symbol::Star) => BinOp::Mul,
                TokenKind::Sym(Symbol::Slash) => BinOp::Div,
                TokenKind::Sym(Symbol::Percent) => BinOp::Rem,
                _ => break,
            };
            self.bump();
            let (rhs, rh) = self.parse_unary()?;
            height = height.max(rh).saturating_add(1);
            self.check_chain(height)?;
            lhs = Expr::Bin {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }
        Ok((lhs, height))
    }

    // unary ::= ( "-" | "!" ) unary | app
    fn parse_unary(&mut self) -> Result<(Expr, usize), OracleError> {
        let op = match self.peek().kind {
            TokenKind::Sym(Symbol::Minus) => Some(UnOp::Neg),
            TokenKind::Sym(Symbol::Bang) => Some(UnOp::Not),
            _ => None,
        };
        if let Some(op) = op {
            self.bump();
            self.enter_nest()?;
            let res = self.parse_unary();
            self.exit_nest();
            let (operand, h) = res?;
            let height = h.saturating_add(1);
            self.check_chain(height)?;
            Ok((
                Expr::Un {
                    op,
                    operand: Box::new(operand),
                },
                height,
            ))
        } else {
            self.parse_app()
        }
    }

    // app ::= postfix { postfix }
    fn parse_app(&mut self) -> Result<(Expr, usize), OracleError> {
        let (func, func_h) = self.parse_postfix()?;
        let mut args = Vec::new();
        let mut max_h = func_h;
        while self.can_start_atom() {
            let (arg, arg_h) = self.parse_postfix()?;
            max_h = max_h.max(arg_h);
            args.push(arg);
            self.check_chain(args.len())?;
        }
        if args.is_empty() {
            Ok((func, func_h))
        } else {
            let height = max_h.saturating_add(1);
            self.check_chain(height)?;
            Ok((
                Expr::App {
                    func: Box::new(func),
                    args,
                },
                height,
            ))
        }
    }

    // postfix ::= atom { "." LOWER | "." INT | IXOPEN expr "]" | "?" }
    fn parse_postfix(&mut self) -> Result<(Expr, usize), OracleError> {
        let (mut expr, mut height) = self.parse_atom()?;
        loop {
            if self.eat_sym(Symbol::Dot) {
                match self.peek().kind.clone() {
                    TokenKind::Lower(field) => {
                        self.bump();
                        height = height.saturating_add(1);
                        self.check_chain(height)?;
                        expr = Expr::Field {
                            target: Box::new(expr),
                            field,
                        };
                    }
                    TokenKind::Int(index) => {
                        self.bump();
                        height = height.saturating_add(1);
                        self.check_chain(height)?;
                        expr = Expr::TupleIndex {
                            target: Box::new(expr),
                            index,
                        };
                    }
                    _ => {
                        return Err(OracleError::syntax(
                            self.pos(),
                            "expected field name or tuple index after `.`",
                        ));
                    }
                }
            } else if matches!(self.peek().kind, TokenKind::IxOpen) {
                self.bump();
                let (index, ix_h) = self.parse_expr()?;
                self.expect_sym(Symbol::RBrack, "`]`")?;
                height = height.max(ix_h).saturating_add(1);
                self.check_chain(height)?;
                expr = Expr::Index {
                    target: Box::new(expr),
                    index: Box::new(index),
                };
            } else if self.eat_sym(Symbol::Question) {
                height = height.saturating_add(1);
                self.check_chain(height)?;
                expr = Expr::Try(Box::new(expr));
            } else {
                break;
            }
        }
        Ok((expr, height))
    }

    fn can_start_atom(&self) -> bool {
        matches!(
            self.peek().kind,
            TokenKind::Int(_)
                | TokenKind::Float(_)
                | TokenKind::Str(_)
                | TokenKind::Lower(_)
                | TokenKind::Upper(_)
                | TokenKind::Kw(
                    Keyword::True | Keyword::False | Keyword::Secret | Keyword::Declassify
                )
                | TokenKind::Sym(Symbol::LParen | Symbol::LBrack | Symbol::LBrace)
        )
    }

    // atom ::= INT | FLOAT | STRING | "true" | "false" | LOWER | UPPER
    //        | tuple | list | recordlit | "secret" "." LOWER | "declassify" LOWER
    //
    // Per `grammar/core.ebnf` header:
    //   "The LOWER after \"secret\" \".\" is `matches`, and the LOWER after
    //    \"declassify\" is `authorization`; the parser takes no other."
    fn parse_atom(&mut self) -> Result<(Expr, usize), OracleError> {
        match self.peek().kind.clone() {
            TokenKind::Int(n) => {
                self.bump();
                Ok((Expr::Int(n), 0))
            }
            TokenKind::Float(x) => {
                self.bump();
                Ok((Expr::Float(x), 0))
            }
            TokenKind::Str(s) => {
                self.bump();
                Ok((Expr::Str(s), 0))
            }
            TokenKind::Kw(Keyword::True) => {
                self.bump();
                Ok((Expr::Bool(true), 0))
            }
            TokenKind::Kw(Keyword::False) => {
                self.bump();
                Ok((Expr::Bool(false), 0))
            }
            TokenKind::Lower(s) => {
                self.bump();
                Ok((Expr::Lower(s), 0))
            }
            TokenKind::Upper(s) => {
                self.bump();
                Ok((Expr::Upper(s), 0))
            }
            TokenKind::Sym(Symbol::LParen) => self.parse_tuple(),
            TokenKind::Sym(Symbol::LBrack) => self.parse_list(),
            TokenKind::Sym(Symbol::LBrace) => self.parse_recordlit(),
            TokenKind::Kw(Keyword::Secret) => {
                self.bump();
                self.expect_sym(Symbol::Dot, "`.` after `secret`")?;
                let pos = self.pos();
                let name = self.expect_lower("after `secret.`")?;
                if name != "matches" {
                    return Err(OracleError::syntax(
                        pos,
                        format!("expected `matches` after `secret.`, got `{name}`"),
                    ));
                }
                Ok((Expr::SecretMatches, 0))
            }
            TokenKind::Kw(Keyword::Declassify) => {
                self.bump();
                let pos = self.pos();
                let name = self.expect_lower("after `declassify`")?;
                if name != "authorization" {
                    return Err(OracleError::syntax(
                        pos,
                        format!("expected `authorization` after `declassify`, got `{name}`"),
                    ));
                }
                Ok((Expr::DeclassifyAuth, 0))
            }
            _ => Err(OracleError::syntax(self.pos(), "expected expression atom")),
        }
    }

    // tuple ::= "(" [ expr { "," expr } ] ")"
    fn parse_tuple(&mut self) -> Result<(Expr, usize), OracleError> {
        self.expect_sym(Symbol::LParen, "`(`")?;
        if self.eat_sym(Symbol::RParen) {
            return Ok((Expr::Tuple(Vec::new()), 0));
        }
        let (first, first_h) = self.parse_expr()?;
        if self.eat_sym(Symbol::Comma) {
            let (second, second_h) = self.parse_expr()?;
            let mut max_h = first_h.max(second_h);
            let mut elems = vec![first, second];
            while self.eat_sym(Symbol::Comma) {
                let (next, h) = self.parse_expr()?;
                max_h = max_h.max(h);
                elems.push(next);
            }
            self.expect_sym(Symbol::RParen, "`)`")?;
            let height = max_h.saturating_add(1);
            self.check_chain(height)?;
            Ok((Expr::Tuple(elems), height))
        } else {
            self.expect_sym(Symbol::RParen, "`)`")?;
            Ok((first, first_h))
        }
    }

    // list ::= "[" [ expr { "," expr } ] "]"
    fn parse_list(&mut self) -> Result<(Expr, usize), OracleError> {
        self.expect_sym(Symbol::LBrack, "`[`")?;
        if self.eat_sym(Symbol::RBrack) {
            return Ok((Expr::List(Vec::new()), 0));
        }
        let (first, mut max_h) = self.parse_expr()?;
        let mut elems = vec![first];
        while self.eat_sym(Symbol::Comma) {
            let (next, h) = self.parse_expr()?;
            max_h = max_h.max(h);
            elems.push(next);
        }
        self.expect_sym(Symbol::RBrack, "`]`")?;
        let height = max_h.saturating_add(1);
        self.check_chain(height)?;
        Ok((Expr::List(elems), height))
    }

    // recordlit ::= "{" LOWER ":=" expr { "," LOWER ":=" expr } "}"
    fn parse_recordlit(&mut self) -> Result<(Expr, usize), OracleError> {
        self.expect_sym(Symbol::LBrace, "`{`")?;
        let mut fields = Vec::new();
        let name = self.expect_lower("for record field")?;
        self.expect_sym(Symbol::ColonEq, "`:=`")?;
        let (val, mut max_h) = self.parse_expr()?;
        fields.push((name, val));
        while self.eat_sym(Symbol::Comma) {
            let fname = self.expect_lower("for record field after `,`")?;
            self.expect_sym(Symbol::ColonEq, "`:=`")?;
            let (fval, h) = self.parse_expr()?;
            max_h = max_h.max(h);
            fields.push((fname, fval));
        }
        self.expect_sym(Symbol::RBrace, "`}`")?;
        let height = max_h.saturating_add(1);
        self.check_chain(height)?;
        Ok((Expr::RecordLit(fields), height))
    }

    // pattern ::= UPPER { patatom } | LOWER "+" POSINT | patatom
    fn parse_pattern(&mut self) -> Result<Pattern, OracleError> {
        self.enter_nest()?;
        let res = match self.peek().kind.clone() {
            TokenKind::Upper(ctor) => {
                self.bump();
                let mut args = Vec::new();
                while self.can_start_patatom() {
                    args.push(self.parse_patatom()?);
                }
                if args.is_empty() {
                    Ok(Pattern::Upper(ctor))
                } else {
                    Ok(Pattern::Ctor(ctor, args))
                }
            }
            TokenKind::Lower(var)
                if matches!(self.peek_n(1).kind, TokenKind::Sym(Symbol::Plus)) =>
            {
                self.bump();
                self.bump();
                let pos = self.pos();
                match self.peek().kind {
                    TokenKind::Int(n) if n >= 1 => {
                        self.bump();
                        Ok(Pattern::Succ(var, n))
                    }
                    TokenKind::Int(0) => Err(OracleError::syntax(
                        pos,
                        "POSINT in `n + k` pattern must be at least 1",
                    )),
                    _ => Err(OracleError::syntax(
                        pos,
                        "expected positive integer after `+` in pattern",
                    )),
                }
            }
            _ => self.parse_patatom(),
        };
        self.exit_nest();
        res
    }

    fn can_start_patatom(&self) -> bool {
        matches!(
            self.peek().kind,
            TokenKind::Sym(Symbol::Underscore | Symbol::LParen)
                | TokenKind::Lower(_)
                | TokenKind::Upper(_)
                | TokenKind::Int(_)
                | TokenKind::Str(_)
                | TokenKind::Kw(Keyword::True | Keyword::False)
        )
    }

    // patatom ::= "_" | LOWER | UPPER | INT | STRING | "true" | "false"
    //           | "(" [ pattern { "," pattern } ] ")"
    fn parse_patatom(&mut self) -> Result<Pattern, OracleError> {
        match self.peek().kind.clone() {
            TokenKind::Sym(Symbol::Underscore) => {
                self.bump();
                Ok(Pattern::Wildcard)
            }
            TokenKind::Lower(s) => {
                self.bump();
                Ok(Pattern::Lower(s))
            }
            TokenKind::Upper(s) => {
                self.bump();
                Ok(Pattern::Upper(s))
            }
            TokenKind::Int(n) => {
                self.bump();
                Ok(Pattern::Int(n))
            }
            TokenKind::Str(s) => {
                self.bump();
                Ok(Pattern::Str(s))
            }
            TokenKind::Kw(Keyword::True) => {
                self.bump();
                Ok(Pattern::Bool(true))
            }
            TokenKind::Kw(Keyword::False) => {
                self.bump();
                Ok(Pattern::Bool(false))
            }
            TokenKind::Sym(Symbol::LParen) => {
                self.bump();
                if self.eat_sym(Symbol::RParen) {
                    Ok(Pattern::Tuple(Vec::new()))
                } else {
                    let first = self.parse_pattern()?;
                    if self.eat_sym(Symbol::Comma) {
                        let mut elems = vec![first, self.parse_pattern()?];
                        while self.eat_sym(Symbol::Comma) {
                            elems.push(self.parse_pattern()?);
                        }
                        self.expect_sym(Symbol::RParen, "`)`")?;
                        Ok(Pattern::Tuple(elems))
                    } else {
                        self.expect_sym(Symbol::RParen, "`)`")?;
                        Ok(first)
                    }
                }
            }
            _ => Err(OracleError::syntax(self.pos(), "expected pattern atom")),
        }
    }
}
