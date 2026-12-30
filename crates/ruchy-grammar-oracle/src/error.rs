//! Error and source position types for the independent grammar reader.

use std::fmt;

/// 1-based source location.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Pos {
    pub line: u32,
    pub col: u32,
}

impl fmt::Display for Pos {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.line, self.col)
    }
}

/// Classification of reader or oracle errors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    Lex,
    Syntax,
    LimitExceeded,
    GrammarSpec,
    Io,
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Lex => write!(f, "lex"),
            Self::Syntax => write!(f, "syntax"),
            Self::LimitExceeded => write!(f, "limit"),
            Self::GrammarSpec => write!(f, "grammar"),
            Self::Io => write!(f, "io"),
        }
    }
}

/// Structured error returned by the independent grammar reader and oracle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OracleError {
    pub kind: ErrorKind,
    pub pos: Pos,
    pub message: String,
}

impl OracleError {
    #[must_use]
    pub fn new(kind: ErrorKind, pos: Pos, message: impl Into<String>) -> Self {
        Self {
            kind,
            pos,
            message: message.into(),
        }
    }

    #[must_use]
    pub fn lex(pos: Pos, message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Lex, pos, message)
    }

    #[must_use]
    pub fn syntax(pos: Pos, message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Syntax, pos, message)
    }

    #[must_use]
    pub fn limit(pos: Pos, message: impl Into<String>) -> Self {
        Self::new(ErrorKind::LimitExceeded, pos, message)
    }

    #[must_use]
    pub fn grammar(pos: Pos, message: impl Into<String>) -> Self {
        Self::new(ErrorKind::GrammarSpec, pos, message)
    }

    #[must_use]
    pub fn io(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Io, Pos::default(), message)
    }
}

impl fmt::Display for OracleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} [{}]: {}", self.pos, self.kind, self.message)
    }
}

impl std::error::Error for OracleError {}
