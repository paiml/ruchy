//! The checked program: the syntax tree with every name resolved and a
//! type on every expression. No type or size is left unknown.

use crate::ast::{BinOp, UnOp};
use crate::lex::Pos;
use crate::types::{Ty, TypeDef};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub struct Checked {
    /// Every declared type, the built-in `Option` and `Result` included.
    pub types: BTreeMap<String, TypeDef>,
    /// Functions in the order declared.
    pub fns: Vec<TFn>,
    /// The `total` functions not proven to end. Each runs as a function
    /// not marked `total`.
    pub fallbacks: Vec<Fallback>,
}

/// A proof that was looked for and not found.
#[derive(Clone, Debug, PartialEq)]
pub struct Fallback {
    /// The function it is about.
    pub func: String,
    pub pos: Pos,
    pub msg: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TFn {
    pub name: String,
    pub total: bool,
    pub tool: bool,
    pub export: bool,
    pub params: Vec<(String, Ty)>,
    pub ret: Ty,
    pub requires: Vec<TExpr>,
    /// These may use the name `result` for the value returned.
    pub ensures: Vec<TExpr>,
    pub body: TExpr,
    /// What it can do besides compute; found, not written.
    pub effects: crate::effect::Effects,
    pub pos: Pos,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TExpr {
    pub kind: TKind,
    pub ty: Ty,
    pub pos: Pos,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TKind {
    Int(u64),
    Float(f64),
    Str(String),
    Bool(bool),
    Local(String),
    /// A declared function. One without parameters is evaluated where it
    /// is named, and its type here is its result type.
    Global(String),
    /// A built-in function.
    Prim(String),
    /// A variant of the named type, by its index, with its fields.
    Ctor {
        ty: String,
        index: u32,
        args: Vec<TExpr>,
    },
    App(Box<TExpr>, Vec<TExpr>),
    Bin(BinOp, Box<TExpr>, Box<TExpr>),
    Un(UnOp, Box<TExpr>),
    If(Box<TExpr>, Box<TExpr>, Option<Box<TExpr>>),
    Match(Box<TExpr>, Vec<TArm>),
    Fun(Vec<(String, Ty)>, Box<TExpr>),
    /// A field of a record, by its index in the declaration.
    Field(Box<TExpr>, u32),
    /// The length of a vector, or the number of bytes of a string. A size
    /// name used as a value becomes the length of a vector of that size.
    Len(Box<TExpr>),
    Proj(Box<TExpr>, u32),
    Index(Box<TExpr>, Box<TExpr>),
    Try(Box<TExpr>),
    Tuple(Vec<TExpr>),
    List(Vec<TExpr>),
    /// Fields in the order written, each with its index in the declaration.
    Record(Vec<(u32, TExpr)>),
    Block(Vec<TStmt>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct TArm {
    pub pat: TPat,
    pub body: TExpr,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TPat {
    Wild,
    Var(String, Ty),
    /// An integer of the given type, `Int` or `Nat`.
    Int(u64, Ty),
    Bool(bool),
    Str(String),
    Ctor {
        ty: String,
        index: u32,
        args: Vec<TPat>,
    },
    Tuple(Vec<TPat>),
    Succ(String, u64),
}

#[derive(Clone, Debug, PartialEq)]
pub enum TStmt {
    Let {
        mutable: bool,
        pat: TPat,
        value: TExpr,
        pos: Pos,
    },
    /// Binds `name` to the vector with its length named `size`.
    Open {
        size: String,
        name: String,
        value: TExpr,
        pos: Pos,
    },
    Assign {
        target: TExpr,
        value: TExpr,
        pos: Pos,
    },
    For {
        var: String,
        var_ty: Ty,
        lo: TExpr,
        hi: TExpr,
        body: TExpr,
        pos: Pos,
    },
    While {
        cond: TExpr,
        body: TExpr,
        pos: Pos,
    },
    Expr(TExpr),
}
