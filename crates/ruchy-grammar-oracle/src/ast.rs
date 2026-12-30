//! Independent concrete syntax tree (CST) / AST for the Ruchy terse grammar
//! and its deterministic canonical S-expression dump.

use std::fmt::Write as _;

/// Top-level parsed program (`program ::= { decl NEWLINE }`).
#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    pub decls: Vec<Decl>,
}

/// Top-level declaration (`decl ::= typedecl | fndecl`).
#[derive(Clone, Debug, PartialEq)]
pub enum Decl {
    Type(TypeDecl),
    Fn(FnDecl),
}

/// Type declaration (`typedecl ::= "type" UPPER { LOWER } ":=" ( record | variants )`).
#[derive(Clone, Debug, PartialEq)]
pub struct TypeDecl {
    pub name: String,
    pub params: Vec<String>,
    pub body: TypeBody,
}

/// Body of a type declaration.
#[derive(Clone, Debug, PartialEq)]
pub enum TypeBody {
    Record(Vec<(String, TypeExpr)>),
    Variants(Vec<Variant>),
}

/// Variant constructor (`variant ::= "|" UPPER { tyatom }`).
#[derive(Clone, Debug, PartialEq)]
pub struct Variant {
    pub name: String,
    pub fields: Vec<TypeExpr>,
}

/// Function declaration.
#[derive(Clone, Debug, PartialEq)]
pub struct FnDecl {
    pub total: bool,
    pub tool: bool,
    pub name: String,
    pub binders: Vec<Binder>,
    pub ret_ty: TypeExpr,
    pub contracts: Vec<Contract>,
    pub body: FnBody,
}

/// Parameter binder (`binder ::= "(" LOWER { LOWER } ":" type ")"`).
#[derive(Clone, Debug, PartialEq)]
pub struct Binder {
    pub names: Vec<String>,
    pub ty: TypeExpr,
}

/// Contract clause (`contract ::= ( "requires" | "ensures" ) expr`).
#[derive(Clone, Debug, PartialEq)]
pub struct Contract {
    pub kind: ContractKind,
    pub expr: Expr,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContractKind {
    Requires,
    Ensures,
}

/// Function body: either a normal body or a remote tool URI.
#[derive(Clone, Debug, PartialEq)]
pub enum FnBody {
    Body(Body),
    RemoteTool(String),
}

/// Type expression (`type ::= [ "secret" ] tyapp { "->" [ "secret" ] tyapp }`).
#[derive(Clone, Debug, PartialEq)]
pub enum TypeExpr {
    Secret(Box<TypeExpr>),
    Fn(Box<TypeExpr>, Box<TypeExpr>),
    App(String, Vec<TypeExpr>),
    Name(String),
    Int(u64),
    Wildcard,
    Tuple(Vec<TypeExpr>),
}

/// Function or branch body (`body ::= expr | NEWLINE INDENT block DEDENT`).
#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    Expr(Box<Expr>),
    Block(Vec<Stmt>),
}

/// Statement inside a block or loop body.
#[derive(Clone, Debug, PartialEq)]
pub enum Stmt {
    Let {
        mutable: bool,
        pattern: Pattern,
        ty: Option<TypeExpr>,
        value: Body,
    },
    Open {
        left: String,
        right: String,
        value: Body,
    },
    For {
        var: String,
        start: Expr,
        end: Expr,
        body: LoopBody,
    },
    While {
        cond: Expr,
        body: LoopBody,
    },
    Assign {
        root: String,
        path: Vec<PlaceStep>,
        value: Body,
    },
    Expr(Expr),
}

/// Body of a `for` or `while` loop (`loopbody ::= stmt | NEWLINE INDENT block DEDENT`).
#[derive(Clone, Debug, PartialEq)]
pub enum LoopBody {
    Stmt(Box<Stmt>),
    Block(Vec<Stmt>),
}

/// Access step in an assignment target (`"." LOWER | IXOPEN expr "]"`).
#[derive(Clone, Debug, PartialEq)]
pub enum PlaceStep {
    Field(String),
    Index(Expr),
}

/// Match arm (`arm ::= "|" pattern "=>" body`).
#[derive(Clone, Debug, PartialEq)]
pub struct Arm {
    pub pattern: Pattern,
    pub body: Body,
}

/// Binary operator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Pipe,
    Or,
    And,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
}

impl BinOp {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pipe => "|>",
            Self::Or => "||",
            Self::And => "&&",
            Self::Eq => "==",
            Self::Ne => "!=",
            Self::Lt => "<",
            Self::Le => "<=",
            Self::Gt => ">",
            Self::Ge => ">=",
            Self::Add => "+",
            Self::Sub => "-",
            Self::Mul => "*",
            Self::Div => "/",
            Self::Rem => "%",
        }
    }
}

/// Unary operator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnOp {
    Neg,
    Not,
}

impl UnOp {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Neg => "-",
            Self::Not => "!",
        }
    }
}

/// Expression node.
#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    If {
        cond: Box<Expr>,
        then_branch: Body,
        else_branch: Option<Body>,
    },
    Match {
        scrutinee: Box<Expr>,
        arms: Vec<Arm>,
    },
    Fun {
        params: Vec<String>,
        body: Body,
    },
    Bin {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    Un {
        op: UnOp,
        operand: Box<Expr>,
    },
    App {
        func: Box<Expr>,
        args: Vec<Expr>,
    },
    Field {
        target: Box<Expr>,
        field: String,
    },
    TupleIndex {
        target: Box<Expr>,
        index: u64,
    },
    Index {
        target: Box<Expr>,
        index: Box<Expr>,
    },
    Try(Box<Expr>),
    Int(u64),
    Float(f64),
    Str(String),
    Bool(bool),
    Lower(String),
    Upper(String),
    Tuple(Vec<Expr>),
    List(Vec<Expr>),
    RecordLit(Vec<(String, Expr)>),
    SecretMatches,
    DeclassifyAuth,
}

/// Pattern node.
#[derive(Clone, Debug, PartialEq)]
pub enum Pattern {
    Ctor(String, Vec<Pattern>),
    Succ(String, u64),
    Wildcard,
    Lower(String),
    Upper(String),
    Int(u64),
    Str(String),
    Bool(bool),
    Tuple(Vec<Pattern>),
}

/// Produces a deterministic canonical S-expression dump of a parsed program.
#[must_use]
pub fn canonical_dump(program: &Program) -> String {
    let mut out = String::new();
    out.push_str("(program");
    for decl in &program.decls {
        out.push('\n');
        out.push_str("  ");
        dump_decl(decl, &mut out);
    }
    out.push(')');
    out
}

fn dump_decl(decl: &Decl, out: &mut String) {
    match decl {
        Decl::Type(td) => dump_type_decl(td, out),
        Decl::Fn(fd) => dump_fn_decl(fd, out),
    }
}

fn dump_type_decl(td: &TypeDecl, out: &mut String) {
    let _ = write!(out, "(type {}", td.name);
    for p in &td.params {
        let _ = write!(out, " {p}");
    }
    out.push(' ');
    match &td.body {
        TypeBody::Record(fields) => {
            out.push_str("(record");
            for (name, ty) in fields {
                let _ = write!(out, " ({name} ");
                dump_ty(ty, out);
                out.push(')');
            }
            out.push(')');
        }
        TypeBody::Variants(vars) => {
            out.push_str("(variants");
            for v in vars {
                let _ = write!(out, " ({}", v.name);
                for ty in &v.fields {
                    out.push(' ');
                    dump_ty(ty, out);
                }
                out.push(')');
            }
            out.push(')');
        }
    }
    out.push(')');
}

fn dump_fn_decl(fd: &FnDecl, out: &mut String) {
    out.push_str("(def");
    if fd.total {
        out.push_str(" :total");
    }
    if fd.tool {
        out.push_str(" :tool");
    }
    let _ = write!(out, " {} (", fd.name);
    for (i, b) in fd.binders.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        dump_binder(b, out);
    }
    out.push_str(") ");
    dump_ty(&fd.ret_ty, out);
    for c in &fd.contracts {
        dump_contract(c, out);
    }
    out.push(' ');
    match &fd.body {
        FnBody::Body(b) => dump_body(b, out),
        FnBody::RemoteTool(url) => {
            let _ = write!(out, "(remote-tool {url:?})");
        }
    }
    out.push(')');
}

fn dump_binder(b: &Binder, out: &mut String) {
    out.push('(');
    for name in &b.names {
        let _ = write!(out, "{name} ");
    }
    dump_ty(&b.ty, out);
    out.push(')');
}

fn dump_contract(c: &Contract, out: &mut String) {
    match c.kind {
        ContractKind::Requires => out.push_str(" (requires "),
        ContractKind::Ensures => out.push_str(" (ensures "),
    }
    dump_expr(&c.expr, out);
    out.push(')');
}

fn dump_ty(ty: &TypeExpr, out: &mut String) {
    match ty {
        TypeExpr::Secret(inner) => {
            out.push_str("(secret ");
            dump_ty(inner, out);
            out.push(')');
        }
        TypeExpr::Fn(a, b) => {
            out.push_str("(-> ");
            dump_ty(a, out);
            out.push(' ');
            dump_ty(b, out);
            out.push(')');
        }
        TypeExpr::App(head, args) => {
            let _ = write!(out, "({head}");
            for a in args {
                out.push(' ');
                dump_ty(a, out);
            }
            out.push(')');
        }
        TypeExpr::Name(n) => out.push_str(n),
        TypeExpr::Int(n) => {
            let _ = write!(out, "{n}");
        }
        TypeExpr::Wildcard => out.push('?'),
        TypeExpr::Tuple(elems) => {
            out.push_str("(tuple");
            for e in elems {
                out.push(' ');
                dump_ty(e, out);
            }
            out.push(')');
        }
    }
}

fn dump_body(body: &Body, out: &mut String) {
    match body {
        Body::Expr(e) => dump_expr(e, out),
        Body::Block(stmts) => {
            out.push_str("(block");
            for s in stmts {
                out.push(' ');
                dump_stmt(s, out);
            }
            out.push(')');
        }
    }
}

fn dump_loop_body(body: &LoopBody, out: &mut String) {
    match body {
        LoopBody::Stmt(s) => dump_stmt(s, out),
        LoopBody::Block(stmts) => {
            out.push_str("(block");
            for s in stmts {
                out.push(' ');
                dump_stmt(s, out);
            }
            out.push(')');
        }
    }
}

fn dump_stmt(stmt: &Stmt, out: &mut String) {
    match stmt {
        Stmt::Let {
            mutable,
            pattern,
            ty,
            value,
        } => {
            if *mutable {
                out.push_str("(let-mut ");
            } else {
                out.push_str("(let ");
            }
            dump_pat(pattern, out);
            if let Some(t) = ty {
                out.push_str(" : ");
                dump_ty(t, out);
            }
            out.push(' ');
            dump_body(value, out);
            out.push(')');
        }
        Stmt::Open { left, right, value } => {
            let _ = write!(out, "(open {left} {right} ");
            dump_body(value, out);
            out.push(')');
        }
        Stmt::For {
            var,
            start,
            end,
            body,
        } => {
            let _ = write!(out, "(for {var} ");
            dump_expr(start, out);
            out.push(' ');
            dump_expr(end, out);
            out.push(' ');
            dump_loop_body(body, out);
            out.push(')');
        }
        Stmt::While { cond, body } => {
            out.push_str("(while ");
            dump_expr(cond, out);
            out.push(' ');
            dump_loop_body(body, out);
            out.push(')');
        }
        Stmt::Assign { root, path, value } => {
            let _ = write!(out, "(assign {root}");
            for step in path {
                match step {
                    PlaceStep::Field(f) => {
                        let _ = write!(out, " (. {f})");
                    }
                    PlaceStep::Index(ix) => {
                        out.push_str(" (ix ");
                        dump_expr(ix, out);
                        out.push(')');
                    }
                }
            }
            out.push(' ');
            dump_body(value, out);
            out.push(')');
        }
        Stmt::Expr(e) => dump_expr(e, out),
    }
}

fn dump_expr(expr: &Expr, out: &mut String) {
    match expr {
        Expr::If { .. } | Expr::Match { .. } | Expr::Fun { .. } => dump_control_expr(expr, out),
        Expr::Bin { op, lhs, rhs } => {
            let _ = write!(out, "({} ", op.as_str());
            dump_expr(lhs, out);
            out.push(' ');
            dump_expr(rhs, out);
            out.push(')');
        }
        Expr::Un { op, operand } => {
            let _ = write!(out, "({} ", op.as_str());
            dump_expr(operand, out);
            out.push(')');
        }
        Expr::App { .. }
        | Expr::Field { .. }
        | Expr::TupleIndex { .. }
        | Expr::Index { .. }
        | Expr::Try(_) => dump_postfix_expr(expr, out),
        Expr::Tuple(_) | Expr::List(_) | Expr::RecordLit(_) => dump_collection_expr(expr, out),
        Expr::Int(n) => {
            let _ = write!(out, "{n}");
        }
        Expr::Float(x) => {
            let _ = write!(out, "{x:?}");
        }
        Expr::Str(s) => {
            let _ = write!(out, "{s:?}");
        }
        Expr::Bool(b) => {
            let _ = write!(out, "{b}");
        }
        Expr::Lower(n) | Expr::Upper(n) => out.push_str(n),
        Expr::SecretMatches => out.push_str("secret.matches"),
        Expr::DeclassifyAuth => out.push_str("declassify.authorization"),
    }
}

fn dump_control_expr(expr: &Expr, out: &mut String) {
    match expr {
        Expr::If {
            cond,
            then_branch,
            else_branch,
        } => {
            out.push_str("(if ");
            dump_expr(cond, out);
            out.push(' ');
            dump_body(then_branch, out);
            if let Some(el) = else_branch {
                out.push(' ');
                dump_body(el, out);
            }
            out.push(')');
        }
        Expr::Match { scrutinee, arms } => {
            out.push_str("(match ");
            dump_expr(scrutinee, out);
            for arm in arms {
                out.push_str(" (arm ");
                dump_pat(&arm.pattern, out);
                out.push(' ');
                dump_body(&arm.body, out);
                out.push(')');
            }
            out.push(')');
        }
        Expr::Fun { params, body } => {
            out.push_str("(fun (");
            for (i, p) in params.iter().enumerate() {
                if i > 0 {
                    out.push(' ');
                }
                out.push_str(p);
            }
            out.push_str(") ");
            dump_body(body, out);
            out.push(')');
        }
        _ => unreachable!(),
    }
}

fn dump_postfix_expr(expr: &Expr, out: &mut String) {
    match expr {
        Expr::App { func, args } => {
            out.push_str("(app ");
            dump_expr(func, out);
            for a in args {
                out.push(' ');
                dump_expr(a, out);
            }
            out.push(')');
        }
        Expr::Field { target, field } => {
            out.push_str("(. ");
            dump_expr(target, out);
            let _ = write!(out, " {field})");
        }
        Expr::TupleIndex { target, index } => {
            out.push_str("(. ");
            dump_expr(target, out);
            let _ = write!(out, " {index})");
        }
        Expr::Index { target, index } => {
            out.push_str("(index ");
            dump_expr(target, out);
            out.push(' ');
            dump_expr(index, out);
            out.push(')');
        }
        Expr::Try(inner) => {
            out.push_str("(? ");
            dump_expr(inner, out);
            out.push(')');
        }
        _ => unreachable!(),
    }
}

fn dump_collection_expr(expr: &Expr, out: &mut String) {
    match expr {
        Expr::Tuple(elems) => {
            out.push_str("(tuple");
            for e in elems {
                out.push(' ');
                dump_expr(e, out);
            }
            out.push(')');
        }
        Expr::List(elems) => {
            out.push_str("(list");
            for e in elems {
                out.push(' ');
                dump_expr(e, out);
            }
            out.push(')');
        }
        Expr::RecordLit(fields) => {
            out.push_str("(rec");
            for (k, v) in fields {
                let _ = write!(out, " ({k} ");
                dump_expr(v, out);
                out.push(')');
            }
            out.push(')');
        }
        _ => unreachable!(),
    }
}

fn dump_pat(pat: &Pattern, out: &mut String) {
    match pat {
        Pattern::Ctor(name, args) => {
            let _ = write!(out, "({name}");
            for a in args {
                out.push(' ');
                dump_pat(a, out);
            }
            out.push(')');
        }
        Pattern::Succ(var, k) => {
            let _ = write!(out, "(+ {var} {k})");
        }
        Pattern::Wildcard => out.push('_'),
        Pattern::Lower(n) | Pattern::Upper(n) => out.push_str(n),
        Pattern::Int(n) => {
            let _ = write!(out, "{n}");
        }
        Pattern::Str(s) => {
            let _ = write!(out, "{s:?}");
        }
        Pattern::Bool(b) => {
            let _ = write!(out, "{b}");
        }
        Pattern::Tuple(elems) => {
            out.push_str("(tuple");
            for e in elems {
                out.push(' ');
                dump_pat(e, out);
            }
            out.push(')');
        }
    }
}
