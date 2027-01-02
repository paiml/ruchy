//! ruchy 5.0 core. So far: the lexer, the syntax tree and the parser of
//! the terse skin, the type checker, and the typed IR with the lowering to
//! it, and the interpreter that runs it. It has no dependencies; its tests use aprender crates.
// `unsafe` is allowed in `jit::exe` alone, which says why.
#![deny(unsafe_code)]

/// `format!`, for all modules below. That of the standard library puts the
/// case of a text without arguments, with an allocation and a copy, into each
/// of the 1,500 places that use it; this one is a call. Clippy knows only the
/// other, so it sees that one.
#[cfg(not(clippy))]
macro_rules! format {
    ($($all:tt)*) => {
        $crate::formatted(::std::format_args!($($all)*))
    };
}

#[cfg(not(clippy))]
#[inline(never)]
fn formatted(all: std::fmt::Arguments) -> String {
    std::fmt::format(all)
}

mod agg;
mod aprender;
pub mod ast;
#[cfg(not(target_family = "wasm"))]
pub mod bake;
#[cfg(not(target_family = "wasm"))]
mod build;
pub mod check;
pub mod cli;
#[cfg(not(target_family = "wasm"))]
mod clock;
mod code;
pub mod contract;
#[cfg(not(target_family = "wasm"))]
pub mod corpus;
pub mod det_math;
pub mod effect;
pub mod english;
mod floats;
mod fs_prims;
mod io;
pub mod ir;
#[cfg(all(
    any(target_arch = "x86_64", target_arch = "aarch64"),
    target_os = "linux"
))]
mod jit;
pub mod json;
#[cfg(not(target_family = "wasm"))]
mod judge;
#[cfg(not(target_family = "wasm"))]
pub mod kernel_ir;
#[cfg(not(target_family = "wasm"))]
pub mod lean;
pub mod lean_ir;
#[cfg(not(target_family = "wasm"))]
mod lean_lib;
pub mod lex;
pub mod lm;
pub mod lower;
pub mod mcp;
#[cfg(not(target_family = "wasm"))]
mod mcp_client;
#[cfg(not(target_family = "wasm"))]
pub mod mcp_http;
pub mod oblige;
mod ordered;
pub mod parse;
mod place;
pub mod policy;
pub mod prelude;
#[cfg(not(target_family = "wasm"))]
pub mod pretrain;
mod proc;
pub mod rattle;
pub mod recipe;
mod regs;
#[cfg(not(target_family = "wasm"))]
mod replace;
mod rewrite;
pub mod rust;
#[cfg(not(target_family = "wasm"))]
mod search;
pub mod sites;
mod stack;
mod str_prims;
mod temp;
mod time_hash_prims;
mod total;
pub mod typed;
pub mod types;
mod value;
pub mod vc;
pub mod verify;
pub mod vm;
pub mod wasm;
mod why;
pub mod yaml;

use lex::Pos;

/// A compile-time error with the position it refers to.
#[derive(Clone, Debug, PartialEq)]
pub struct Error {
    pub pos: Pos,
    pub msg: String,
}

impl Error {
    pub fn at(pos: Pos, msg: impl Into<String>) -> Error {
        Error {
            pos,
            msg: msg.into(),
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}: {}", self.pos.line, self.pos.col, self.msg)
    }
}

impl std::error::Error for Error {}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether this is the published package, which has no examples and has the
    /// repository's manifest under this name.
    pub(crate) fn in_package() -> bool {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        root.join("Cargo.toml.orig").exists() && !root.join("examples").exists()
    }

    #[test]
    fn error_display_has_line_and_column() {
        let e = Error::at(Pos { line: 3, col: 7 }, "bad");
        assert_eq!(e.to_string(), "3:7: bad");
        let _: &dyn std::error::Error = &e;
    }
}
