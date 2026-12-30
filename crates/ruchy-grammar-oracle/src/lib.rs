//! Zero-dependency independent second reader of the Ruchy terse grammar
//! (`grammar/core.ebnf`) and differential comparison oracle.
//!
//! This crate intentionally has zero dependencies and forbids `unsafe` code.
//! Its lexer and recursive-descent parser are implemented directly from
//! `grammar/core.ebnf` without sharing code with `ruchy::lex` or `ruchy::parse`.

#![forbid(unsafe_code)]

pub mod ast;
pub mod ebnf;
pub mod error;
pub mod lexer;
pub mod oracle;
pub mod parser;

pub use ast::{canonical_dump, Program};
pub use ebnf::{parse_ebnf, EbnfExpr, EbnfGrammar, Production, MAX_EBNF_DEPTH};
pub use error::{ErrorKind, OracleError, Pos};
pub use lexer::{lex, Keyword, Symbol, Token, TokenKind};
pub use oracle::{
    compare_corpus, compare_program, compare_with_ruchy_binary, run_oracle, run_ruchy_check_binary,
    verify_ruchy_binary_canary, CaseOutcome, Divergence, DivergenceKind, OracleReport,
    ParserOutcome,
};
pub use parser::{parse_program, MAX_CHAIN, MAX_NESTING};
