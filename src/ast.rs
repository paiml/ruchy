//! Core syntax tree, as the terse-skin parser builds it.

use crate::lex::Pos;

#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    pub decls: Vec<Decl>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Decl {
    Type(TypeDecl),
    Fn(FnDecl),
}

#[derive(Clone, Debug, PartialEq)]
pub struct TypeDecl {
    pub name: String,
    pub params: Vec<String>,
    pub body: TypeBody,
    pub pos: Pos,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TypeBody {
    Record(Vec<(String, TyExpr)>),
    Variants(Vec<(String, Vec<TyExpr>)>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct FnDecl {
    pub name: String,
    pub total: bool,
    pub tool: bool,
    pub export: bool,
    pub params: Vec<(String, TyExpr)>,
    pub ret: TyExpr,
    pub requires: Vec<Expr>,
    pub ensures: Vec<Expr>,
    pub body: Expr,
    pub pos: Pos,
}

/// A type as written. Sizes (`n`, `3`, `?`) appear as arguments of a named
/// type, as in `Vec f64 n`; the parser does not check which names take one.
#[derive(Clone, Debug, PartialEq)]
pub enum TyExpr {
    /// `Int`, `Vec f64 n`, `Option a`, a type variable `a`, a size variable `n`.
    Name(String, Vec<TyExpr>),
    /// A size literal.
    Size(u64),
    /// `?`: a length known only at run time.
    Unknown,
    Tuple(Vec<TyExpr>),
    /// `a -> b -> c` is a function of two arguments.
    Fn(Vec<TyExpr>, Box<TyExpr>),
    Secret(Box<TyExpr>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub pos: Pos,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BinOp {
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

impl BinOp {
    pub fn symbol(self) -> &'static str {
        match self {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Rem => "%",
            BinOp::Eq => "==",
            BinOp::Ne => "!=",
            BinOp::Lt => "<",
            BinOp::Le => "<=",
            BinOp::Gt => ">",
            BinOp::Ge => ">=",
            BinOp::And => "&&",
            BinOp::Or => "||",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UnOp {
    Neg,
    Not,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExprKind {
    Int(u64),
    Float(f64),
    Str(String),
    Bool(bool),
    /// A lower-case name: a local, a function or a prelude primitive.
    Var(String),
    /// An upper-case name: a constructor.
    Ctor(String),
    App(Box<Expr>, Vec<Expr>),
    Bin(BinOp, Box<Expr>, Box<Expr>),
    Un(UnOp, Box<Expr>),
    If(Box<Expr>, Box<Expr>, Option<Box<Expr>>),
    Match(Box<Expr>, Vec<Arm>),
    Fun(Vec<String>, Box<Expr>),
    /// `e.name`.
    Field(Box<Expr>, String),
    /// `e.0`: a tuple component.
    Proj(Box<Expr>, u32),
    Index(Box<Expr>, Box<Expr>),
    /// `e?`: propagate the error of a `Result` or the absence of an `Option`.
    Try(Box<Expr>),
    /// `()` is the unit value; one element is just that element.
    Tuple(Vec<Expr>),
    List(Vec<Expr>),
    Record(Vec<(String, Expr)>),
    Block(Vec<Stmt>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Arm {
    pub pat: Pattern,
    pub body: Expr,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Pattern {
    Wild,
    Var(String),
    Int(u64),
    Bool(bool),
    Str(String),
    Ctor(String, Vec<Pattern>),
    Tuple(Vec<Pattern>),
    /// `k + 1`: matches a `Nat` of at least the constant and binds the rest.
    Succ(String, u64),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stmt {
    Let {
        mutable: bool,
        pat: Pattern,
        ty: Option<TyExpr>,
        value: Expr,
        pos: Pos,
    },
    /// `⟨n, v⟩ := xs` opens a vector of unknown length.
    Open {
        size: String,
        name: String,
        value: Expr,
        pos: Pos,
    },
    /// `x := e` or `xs[i] := e`.
    Assign {
        target: Expr,
        value: Expr,
        pos: Pos,
    },
    For {
        var: String,
        lo: Expr,
        hi: Expr,
        body: Expr,
        pos: Pos,
    },
    While {
        cond: Expr,
        body: Expr,
        pos: Pos,
    },
    Expr(Expr),
}
