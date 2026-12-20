//! The built-in types and functions, as the checker sees them. This is
//! the starting set; the full prelude over aprender comes with the
//! interpreter.
//!
//! A built-in whose type has a bare type variable must treat values of
//! that type as opaque: it may move and copy them, never inspect them.
//! `secret` values pass through such functions. Two built-ins here take
//! something out of `secret` (`RELEASES`): `secret.matches` gives, as a
//! public `Bool`, whether a secret is a given public text, and
//! `declassify authorization` sends one as the token of tool calls.

use crate::ast::TyExpr;
use crate::check::{Names, Resolver};
use crate::effect::Effects;
use crate::lex::Pos;
use crate::parse::parse_type;
use crate::types::Scheme;
use crate::Error;
use std::collections::{BTreeMap, HashMap};

/// Declared before the program's own types.
pub(crate) const TYPES: &str = "type Option a := | None | Some a\n\
                                type Result a e := | Ok a | Err e\n\
                                type SolveError := | NotSquare | NotPositiveDefinite Nat | WrongLength | Singular Nat | NotTall\n\
                                type Triangle := | Lower | Upper\n\
                                type Diagonal := | Ones | Stored\n\
                                type FftError := | NoSamples | NotPowerOfTwo Nat | LengthMismatch\n\
                                type IoError := | NotFound | Denied | NotText | IoFailed\n\
                                type McpError := | Unreachable | Unauthorized | ToolFailed Int Str | BadReply Str | BadArgument Str\n\
                                type TensorError := | DataLength | ShapeMismatch | BadSubscript | SizeMismatch\n\
                                type SparseError := | BadOffsets | BadColumns | ValueCount | ProductShape | PastU32 | BadMask | ColumnMissing Nat\n\
                                type KnnError := | NoRows | NoDim | BadK | PointCount | NotFinite Nat | DistanceOverflow Nat | TooManyEdges\n";

/// What is recorded for a built-in that calls aprender.
pub struct Entry {
    pub name: &'static str,
    /// The aprender functions it calls, as `prelude/surface.txt` names them.
    pub covers: &'static [&'static str],
    /// The pv contract of those functions, a path in the aprender repo.
    pub contract: &'static str,
    pub audit: Audit,
    /// How far a result may be from that of another back end:
    /// `|a - b| <= atol + rtol * max(|a|, |b|)`. Both 0.0: the same bits.
    pub atol: f64,
    pub rtol: f64,
    /// A program that calls it once, and what the program gives.
    pub call: (&'static str, &'static str),
    /// A program that breaks what it requires, and what that gives: a
    /// result of the run, or `refused:` and what the compiler said.
    pub breaks: (&'static str, &'static str),
}

/// Who checked that a built-in cannot panic, and how.
pub struct Audit {
    /// The aprender commit that was audited.
    pub commit: &'static str,
    pub method: &'static str,
    pub reviewer: &'static str,
    /// The git authors of the aprender functions and of the code here
    /// that calls them. The reviewer is none of them.
    pub authors: &'static [&'static str],
}

/// The aprender commit the prelude was audited at.
pub const APRENDER_COMMIT: &str = "498ebe29d1789fcc5367ffaa3d35a5876fb0ee90";

/// The aprender release the build takes from crates.io. For each of the
/// five crates, `src` of this release was compared by hand with `src`
/// at `APRENDER_COMMIT` (`diff -r`) and is the same; no test here
/// repeats that comparison.
pub const APRENDER_VERSION: &str = "0.82.0";

const CHOLESKY_AUDIT: Audit = Audit {
    commit: APRENDER_COMMIT,
    method: "review, and 1,000,000 fuzz inputs with no panic (src/aprender.rs)",
    reviewer: "gemini-4-hydrogen-low",
    authors: &["Noah Gift", "Claude Fable 5.2"],
};

/// The f32 Cholesky and LU functions: every input the types allow was
/// run, and the reviewer read the aprender functions for panics.
const F32_AUDIT: Audit = Audit {
    commit: APRENDER_COMMIT,
    method: "review, and 1,000,000 fuzz inputs with no panic (src/aprender.rs)",
    reviewer: "gemini-4-hydrogen-low",
    authors: &["Noah Gift", "Claude Fable 5.2"],
};

/// The transforms: every input the types allow was run, and the reviewer
/// read the aprender functions for panics.
const FFT_AUDIT: Audit = Audit {
    commit: APRENDER_COMMIT,
    method: "review, and 1,000,000 fuzz inputs with no panic (src/fft.rs)",
    reviewer: "gemini-4-hydrogen-low",
    authors: &["Noah Gift", "Claude Fable 5.2"],
};

/// The generators: every key and counter the types allow was run, and
/// the reviewer read the aprender functions for panics.
const RAND_AUDIT: Audit = Audit {
    commit: APRENDER_COMMIT,
    method: "review, and 1,000,000 fuzz inputs with no panic (src/rand.rs)",
    reviewer: "gemini-4-hydrogen-low",
    authors: &["Noah Gift", "Claude Fable 5.2"],
};

/// The tensor functions: every input the types allow was run, and the
/// reviewer read the aprender functions for panics.
const TENSOR_AUDIT: Audit = Audit {
    commit: APRENDER_COMMIT,
    method: "review, and 1,000,000 fuzz inputs with no panic (src/tensor.rs)",
    reviewer: "gemini-4-hydrogen-low",
    authors: &["Noah Gift", "Claude Fable 5.2"],
};

/// The sparse functions: every input the types allow was run, and the
/// reviewer read the aprender functions for panics.
const SPARSE_AUDIT: Audit = Audit {
    commit: APRENDER_COMMIT,
    method: "review, and 1,000,000 fuzz inputs with no panic (src/sparse.rs)",
    reviewer: "gemini-4-hydrogen-low",
    authors: &["Noah Gift", "Claude Fable 5.2"],
};

/// The built-ins that call aprender.
pub const APRENDER: &[Entry] = &[
    Entry {
        name: "cholesky",
        covers: &["solve::cholesky_f64::cholesky_f64"],
        contract: "contracts/simular/f64-dense-solve-v1.yaml",
        audit: CHOLESKY_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec f64 ?) SolveError := cholesky [4.0, 2.0, 2.0, 5.0] 2",
            "Ok [2.0, 0.0, 1.0, 2.0]",
        ),
        breaks: (
            "def main : Result (Vec f64 ?) SolveError := cholesky [1.0, 2.0, 2.0, 1.0] 2",
            "Err (NotPositiveDefinite 1)",
        ),
    },
    Entry {
        name: "cholesky_solve",
        covers: &["solve::cholesky_f64::CholeskyF64::solve"],
        contract: "contracts/simular/f64-dense-solve-v1.yaml",
        audit: CHOLESKY_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec f64 ?) SolveError := \
             cholesky_solve [2.0, 0.0, 1.0, 2.0] 2 [8.0, 12.0]",
            "Ok [1.0, 2.0]",
        ),
        breaks: (
            "def main : Result (Vec f64 ?) SolveError := \
             cholesky_solve [2.0, 0.0, 1.0, 2.0] 2 [8.0]",
            "Err WrongLength",
        ),
    },
    Entry {
        name: "cholesky_f32",
        covers: &["solve::cholesky::cholesky"],
        contract: "contracts/dense-solve-f32-v1.yaml",
        audit: F32_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec f32 ?) SolveError := cholesky_f32 [4.0, 2.0, 2.0, 5.0] 2",
            "Ok [2.0, 0.0, 1.0, 2.0]",
        ),
        breaks: (
            "def main : Result (Vec f32 ?) SolveError := cholesky_f32 [1.0, 2.0, 2.0, 1.0] 2",
            "Err (NotPositiveDefinite 1)",
        ),
    },
    Entry {
        name: "cholesky_solve_f32",
        covers: &["solve::cholesky::CholeskyFactorization::solve"],
        contract: "contracts/dense-solve-f32-v1.yaml",
        audit: F32_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec f32 ?) SolveError := cholesky_solve_f32 [2.0, 0.0, 1.0, 2.0] 2 [8.0, 12.0]",
            "Ok [1.0, 2.0]",
        ),
        breaks: (
            "def main : Result (Vec f32 ?) SolveError := cholesky_solve_f32 [2.0, 0.0, 1.0, 2.0] 2 [8.0]",
            "Err WrongLength",
        ),
    },
    Entry {
        name: "lu_solve",
        covers: &["solve::lu::lu_factorize", "solve::lu::LuFactorization::solve"],
        contract: "contracts/dense-solve-f32-v1.yaml",
        audit: F32_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec f32 ?) SolveError := lu_solve [2.0, 5.0, 4.0, 6.0] 2 [12.0, 16.0]",
            "Ok [1.0, 2.0]",
        ),
        breaks: (
            "def main : Result (Vec f32 ?) SolveError := lu_solve [1.0, 2.0, 2.0, 4.0] 2 [1.0, 1.0]",
            "Err (Singular 1)",
        ),
    },
    Entry {
        name: "lu_l",
        covers: &["solve::lu::LuFactorization::extract_l"],
        contract: "contracts/dense-solve-f32-v1.yaml",
        audit: F32_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec f32 ?) SolveError := lu_l [2.0, 5.0, 4.0, 6.0] 2",
            "Ok [1.0, 0.0, 0.5, 1.0]",
        ),
        breaks: (
            "def main : Result (Vec f32 ?) SolveError := lu_l [1.0, 2.0, 2.0, 4.0] 2",
            "Err (Singular 1)",
        ),
    },
    Entry {
        name: "lu_u",
        covers: &["solve::lu::LuFactorization::extract_u"],
        contract: "contracts/dense-solve-f32-v1.yaml",
        audit: F32_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec f32 ?) SolveError := lu_u [2.0, 5.0, 4.0, 6.0] 2",
            "Ok [4.0, 6.0, 0.0, 2.0]",
        ),
        breaks: (
            "def main : Result (Vec f32 ?) SolveError := lu_u [2.0, 5.0, 4.0] 2",
            "Err NotSquare",
        ),
    },
    Entry {
        name: "lu_p",
        covers: &["solve::lu::LuFactorization::extract_p"],
        contract: "contracts/dense-solve-f32-v1.yaml",
        audit: F32_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec f32 ?) SolveError := lu_p [2.0, 5.0, 4.0, 6.0] 2",
            "Ok [0.0, 1.0, 1.0, 0.0]",
        ),
        breaks: (
            "def main : Result (Vec f32 ?) SolveError := lu_p [0.0, 0.0, 0.0, 0.0] 2",
            "Err (Singular 0)",
        ),
    },
    Entry {
        name: "syrk",
        covers: &["solve::blas3::syrk"],
        contract: "contracts/dense-blas3-qr-trsm-f32-v1.yaml",
        audit: F32_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec f32 ?) SolveError := syrk [1.0, 2.0, 3.0, 4.0] 2 2 2.0 3.0 [1.0, 1.0, 1.0, 1.0]",
            "Ok [13.0, 25.0, 25.0, 53.0]",
        ),
        breaks: (
            "def main : Result (Vec f32 ?) SolveError := syrk [1.0, 2.0, 3.0] 2 2 2.0 3.0 [1.0, 1.0, 1.0, 1.0]",
            "Err WrongLength",
        ),
    },
    Entry {
        name: "syr2k",
        covers: &["solve::blas3::syr2k"],
        contract: "contracts/dense-blas3-qr-trsm-f32-v1.yaml",
        audit: F32_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec f32 ?) SolveError := syr2k [1.0, 2.0, 3.0, 4.0] [1.0, 0.0, 0.0, 1.0] 2 2 1.0 0.0 [0.0, 0.0, 0.0, 0.0]",
            "Ok [2.0, 5.0, 5.0, 8.0]",
        ),
        breaks: (
            "def main : Result (Vec f32 ?) SolveError := syr2k [1.0, 2.0, 3.0, 4.0] [1.0, 0.0, 0.0] 2 2 1.0 0.0 [0.0, 0.0, 0.0, 0.0]",
            "Err WrongLength",
        ),
    },
    Entry {
        name: "trmm",
        covers: &["solve::blas3::trmm"],
        contract: "contracts/dense-blas3-qr-trsm-f32-v1.yaml",
        audit: F32_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec f32 ?) SolveError := trmm [2.0, 9.0, 3.0, 4.0] 2 2 2.0 [1.0, 2.0, 3.0, 4.0]",
            "Ok [4.0, 8.0, 30.0, 44.0]",
        ),
        breaks: (
            "def main : Result (Vec f32 ?) SolveError := trmm [2.0, 9.0, 3.0, 4.0] 2 2 2.0 [1.0, 2.0, 3.0]",
            "Err WrongLength",
        ),
    },
    Entry {
        name: "symm",
        covers: &["solve::blas3::symm"],
        contract: "contracts/dense-blas3-qr-trsm-f32-v1.yaml",
        audit: F32_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec f32 ?) SolveError := symm [1.0, 2.0, 2.0, 3.0] [1.0, 2.0] 2 1 2.0 1.0 [1.0, 1.0]",
            "Ok [11.0, 17.0]",
        ),
        breaks: (
            "def main : Result (Vec f32 ?) SolveError := symm [1.0, 2.0, 2.0, 3.0] [1.0, 2.0] 2 1 2.0 1.0 [1.0]",
            "Err WrongLength",
        ),
    },
    Entry {
        name: "qr_r",
        covers: &["solve::qr::qr_factorize", "solve::qr::QrFactorization::extract_r"],
        contract: "contracts/dense-blas3-qr-trsm-f32-v1.yaml",
        audit: F32_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec f32 ?) SolveError := qr_r [0.0, 1.0, 2.0, 3.0] 2 2",
            "Ok [-2.0, -3.0, 0.0, 1.0]",
        ),
        breaks: (
            "def main : Result (Vec f32 ?) SolveError := qr_r [0.0, 1.0] 1 2",
            "Err NotTall",
        ),
    },
    Entry {
        name: "qr_q",
        covers: &["solve::qr::QrFactorization::extract_q"],
        contract: "contracts/dense-blas3-qr-trsm-f32-v1.yaml",
        audit: F32_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec f32 ?) SolveError := qr_q [0.0, 1.0, 2.0, 3.0] 2 2",
            "Ok [0.0, 1.0, -1.0, 0.0]",
        ),
        breaks: (
            "def main : Result (Vec f32 ?) SolveError := qr_q [0.0, 1.0, 2.0] 2 2",
            "Err WrongLength",
        ),
    },
    Entry {
        name: "qr_solve",
        covers: &["solve::qr::QrFactorization::solve"],
        contract: "contracts/dense-blas3-qr-trsm-f32-v1.yaml",
        audit: F32_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec f32 ?) SolveError := qr_solve [0.0, 1.0, 2.0, 3.0] 2 2 [2.0, 8.0]",
            "Ok [1.0, 2.0]",
        ),
        breaks: (
            "def main : Result (Vec f32 ?) SolveError := qr_solve [0.0, 0.0, 0.0, 0.0] 2 2 [1.0, 1.0]",
            "Err (Singular 1)",
        ),
    },
    Entry {
        name: "trsm",
        covers: &["solve::trsm::trsm"],
        contract: "contracts/dense-blas3-qr-trsm-f32-v1.yaml",
        audit: F32_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec f32 ?) SolveError := trsm [2.0, 9.0, 3.0, 4.0] 2 2 Lower Stored [2.0, 4.0, 15.0, 22.0]",
            "Ok [1.0, 2.0, 3.0, 4.0]",
        ),
        breaks: (
            "def main : Result (Vec f32 ?) SolveError := trsm [0.0, 0.0, 0.0, 0.0] 2 1 Upper Stored [1.0, 1.0]",
            "Err (Singular 1)",
        ),
    },
    Entry {
        name: "fft",
        covers: &["fft::stockham::FftPlan::new", "fft::stockham::FftPlan::forward"],
        contract: "contracts/fft-f32-v1.yaml",
        audit: FFT_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec f32 ?, Vec f32 ?) FftError := fft [1.0, 2.0, 3.0, 4.0] [0.0, 0.0, 0.0, 0.0]",
            "Ok ([10.0, -2.0, -2.0, -2.0], [0.0, 2.0, 0.0, -2.0])",
        ),
        breaks: (
            "def main : Result (Vec f32 ?, Vec f32 ?) FftError := fft [1.0, 2.0, 3.0] [0.0, 0.0, 0.0]",
            "Err (NotPowerOfTwo 3)",
        ),
    },
    Entry {
        name: "ifft",
        covers: &["fft::stockham::FftPlan::inverse"],
        contract: "contracts/fft-f32-v1.yaml",
        audit: FFT_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec f32 ?, Vec f32 ?) FftError := ifft [10.0, -2.0, -2.0, -2.0] [0.0, 2.0, 0.0, -2.0]",
            "Ok ([1.0, 2.0, 3.0, 4.0], [0.0, 0.0, 0.0, 0.0])",
        ),
        breaks: (
            "def main : Result (Vec f32 ?, Vec f32 ?) FftError := ifft [1.0] [1.0, 2.0]",
            "Err LengthMismatch",
        ),
    },
    Entry {
        name: "rfft",
        covers: &["fft::stockham::fft_r2c", "fft::stockham::FftPlan::forward_r2c"],
        contract: "contracts/fft-f32-v1.yaml",
        audit: FFT_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec f32 ?, Vec f32 ?) FftError := rfft [1.0, 2.0, 3.0, 4.0]",
            "Ok ([10.0, -2.0, -2.0], [0.0, 2.0, 0.0])",
        ),
        breaks: (
            "def main : Result (Vec f32 ?, Vec f32 ?) FftError := rfft [1.0, 2.0, 3.0]",
            "Err (NotPowerOfTwo 3)",
        ),
    },
    Entry {
        name: "irfft",
        covers: &["fft::stockham::fft_c2r", "fft::stockham::FftPlan::inverse_c2r"],
        contract: "contracts/fft-f32-v1.yaml",
        audit: FFT_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec f32 ?) FftError := irfft [10.0, -2.0, -2.0] [0.0, 2.0, 0.0] 4",
            "Ok [1.0, 2.0, 3.0, 4.0]",
        ),
        breaks: (
            "def main : Result (Vec f32 ?) FftError := irfft [10.0, -2.0, -2.0] [0.0, 2.0, 0.0] 8",
            "Err LengthMismatch",
        ),
    },
    Entry {
        name: "fft2",
        covers: &["fft::stockham::fft_2d"],
        contract: "contracts/fft-f32-v1.yaml",
        audit: FFT_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec f32 ?, Vec f32 ?) FftError := fft2 [1.0, 2.0, 3.0, 4.0] [0.0, 0.0, 0.0, 0.0] 2 2",
            "Ok ([10.0, -2.0, -4.0, 0.0], [0.0, 0.0, 0.0, 0.0])",
        ),
        breaks: (
            "def main : Result (Vec f32 ?, Vec f32 ?) FftError := fft2 [1.0, 2.0, 3.0, 4.0] [0.0, 0.0, 0.0, 0.0] 2 4",
            "Err LengthMismatch",
        ),
    },
    Entry {
        name: "fft3",
        covers: &["fft::fft3d::fft_3d"],
        contract: "contracts/fft-f32-v1.yaml",
        audit: FFT_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec f32 ?, Vec f32 ?) FftError := fft3 [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0] [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0] 2 2 2",
            "Ok ([36.0, -4.0, -8.0, 0.0, -16.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0])",
        ),
        breaks: (
            "def main : Result (Vec f32 ?, Vec f32 ?) FftError := fft3 [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0] [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0] 2 0 2",
            "Err NoSamples",
        ),
    },
    Entry {
        name: "ifft3",
        covers: &["fft::fft3d::ifft_3d"],
        contract: "contracts/fft-f32-v1.yaml",
        audit: FFT_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec f32 ?, Vec f32 ?) FftError := ifft3 [36.0, -4.0, -8.0, 0.0, -16.0, 0.0, 0.0, 0.0] [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0] 2 2 2",
            "Ok ([1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0], [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0])",
        ),
        breaks: (
            "def main : Result (Vec f32 ?, Vec f32 ?) FftError := ifft3 [36.0, -4.0, -8.0, 0.0, -16.0, 0.0, 0.0, 0.0] [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0] 2 2 4",
            "Err LengthMismatch",
        ),
    },
    Entry {
        name: "fft_batched",
        covers: &["fft::fft3d::fft_batched"],
        contract: "contracts/fft-f32-v1.yaml",
        audit: FFT_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec f32 ?, Vec f32 ?) FftError := fft_batched [1.0, 2.0, 3.0, 4.0] [0.0, 0.0, 0.0, 0.0] 2 2 false",
            "Ok ([3.0, -1.0, 7.0, -1.0], [0.0, 0.0, 0.0, 0.0])",
        ),
        breaks: (
            "def main : Result (Vec f32 ?, Vec f32 ?) FftError := fft_batched [1.0, 2.0, 3.0] [0.0, 0.0, 0.0] 3 1 false",
            "Err (NotPowerOfTwo 3)",
        ),
    },
    Entry {
        name: "dft",
        covers: &["fft::bluestein::bluestein_fft"],
        contract: "contracts/fft-f32-v1.yaml",
        audit: FFT_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec f32 ?, Vec f32 ?) FftError := dft [1.0, 2.0, 3.0, 4.0] [0.0, 0.0, 0.0, 0.0] false",
            "Ok ([10.0, -2.0, -2.0, -2.0], [0.0, 2.0, 0.0, -2.0])",
        ),
        breaks: (
            "def main : Result (Vec f32 ?, Vec f32 ?) FftError := dft [1.0] [1.0, 2.0] false",
            "Err LengthMismatch",
        ),
    },
    Entry {
        name: "philox",
        covers: &["rand::philox::Philox4x32::generate_at"],
        contract: "contracts/rand-counter-v1.yaml",
        audit: RAND_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Option (Vec Nat 4) := philox [0, 0] [0, 0, 0, 0]",
            "Some [1713891541, 3781805453, 3159862348, 2600524760]",
        ),
        breaks: (
            "def main : Option (Vec Nat 4) := philox [4294967296, 0] [0, 0, 0, 0]",
            "None",
        ),
    },
    Entry {
        name: "threefry",
        covers: &["rand::threefry::Threefry4x64::generate_at"],
        contract: "contracts/rand-counter-v1.yaml",
        audit: RAND_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Vec Nat 4 := threefry [0, 0, 0, 0] [0, 0, 0, 0]",
            "[657963966844654903, 6166588228550287621, 5463532747209585884, 17161507908560806923]",
        ),
        // It requires only the two lengths, and the compiler checks them.
        breaks: (
            "def main : Vec Nat 4 := threefry [0, 0, 0] [0, 0, 0, 0]",
            "refused: 1:34: expected Vec Nat 4, found Vec Nat 3",
        ),
    },
    Entry {
        name: "threefry_f64",
        covers: &["rand::threefry::Threefry4x64::generate_at"],
        contract: "contracts/rand-counter-v1.yaml",
        audit: RAND_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Vec f64 4 := threefry_f64 [0, 0, 0, 0] [0, 0, 0, 0]",
            "[0.03566829811350769, 0.334291417710888, 0.2961787036985164, 0.9303272078794396]",
        ),
        breaks: (
            "def main : Vec f64 4 := threefry_f64 [0, 0, 0] [0, 0, 0, 0]",
            "refused: 1:38: expected Vec Nat 4, found Vec Nat 3",
        ),
    },
    Entry {
        name: "tensor",
        covers: &["tensor::tensor::Tensor::new"],
        contract: "contracts/tensor-einsum-f32-v1.yaml",
        audit: TENSOR_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec f32 ?) TensorError := tensor [2, 2] [1.0, 2.0, 3.0, 4.0]",
            "Ok [1.0, 2.0, 3.0, 4.0]",
        ),
        breaks: (
            "def main : Result (Vec f32 ?) TensorError := tensor [2, 3] [1.0, 2.0, 3.0, 4.0]",
            "Err DataLength",
        ),
    },
    Entry {
        name: "reshape",
        covers: &["tensor::tensor::Tensor::reshape"],
        contract: "contracts/tensor-einsum-f32-v1.yaml",
        audit: TENSOR_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec f32 ?) TensorError := reshape [2, 2] [1.0, 2.0, 3.0, 4.0] [4]",
            "Ok [1.0, 2.0, 3.0, 4.0]",
        ),
        breaks: (
            "def main : Result (Vec f32 ?) TensorError := reshape [2, 2] [1.0, 2.0, 3.0, 4.0] [3]",
            "Err ShapeMismatch",
        ),
    },
    Entry {
        name: "einsum",
        covers: &["tensor::einsum::einsum", "tensor::einsum::einsum_shape"],
        contract: "contracts/tensor-einsum-f32-v1.yaml",
        audit: TENSOR_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec Nat ?, Vec f32 ?) TensorError := einsum \"ij,jk->ki\" [2, 2] [1.0, 2.0, 3.0, 4.0] [2, 2] [5.0, 6.0, 7.0, 8.0]",
            "Ok ([2, 2], [19.0, 43.0, 22.0, 50.0])",
        ),
        breaks: (
            "def main : Result (Vec Nat ?, Vec f32 ?) TensorError := einsum \"ij,jk->iz\" [2, 2] [1.0, 2.0, 3.0, 4.0] [2, 2] [5.0, 6.0, 7.0, 8.0]",
            "Err BadSubscript",
        ),
    },
    Entry {
        name: "matmul",
        covers: &["tensor::einsum::matmul"],
        contract: "contracts/tensor-einsum-f32-v1.yaml",
        audit: TENSOR_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec Nat ?, Vec f32 ?) TensorError := matmul [2, 2] [1.0, 2.0, 3.0, 4.0] [2, 2] [5.0, 6.0, 7.0, 8.0]",
            "Ok ([2, 2], [19.0, 22.0, 43.0, 50.0])",
        ),
        breaks: (
            "def main : Result (Vec Nat ?, Vec f32 ?) TensorError := matmul [2, 2] [1.0, 2.0, 3.0, 4.0] [1, 4] [5.0, 6.0, 7.0, 8.0]",
            "Err SizeMismatch",
        ),
    },
    Entry {
        name: "batch_matmul",
        covers: &["tensor::einsum::batch_matmul"],
        contract: "contracts/tensor-einsum-f32-v1.yaml",
        audit: TENSOR_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec Nat ?, Vec f32 ?) TensorError := batch_matmul [1, 2, 2] [1.0, 2.0, 3.0, 4.0] [1, 2, 2] [5.0, 6.0, 7.0, 8.0]",
            "Ok ([1, 2, 2], [19.0, 22.0, 43.0, 50.0])",
        ),
        breaks: (
            "def main : Result (Vec Nat ?, Vec f32 ?) TensorError := batch_matmul [2, 2] [1.0, 2.0, 3.0, 4.0] [2, 2] [5.0, 6.0, 7.0, 8.0]",
            "Err BadSubscript",
        ),
    },
    Entry {
        name: "outer",
        covers: &["tensor::einsum::outer"],
        contract: "contracts/tensor-einsum-f32-v1.yaml",
        audit: TENSOR_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec Nat ?, Vec f32 ?) TensorError := outer [2] [1.0, 2.0] [3] [3.0, 4.0, 5.0]",
            "Ok ([2, 3], [3.0, 4.0, 5.0, 6.0, 8.0, 10.0])",
        ),
        breaks: (
            "def main : Result (Vec Nat ?, Vec f32 ?) TensorError := outer [2] [1.0, 2.0] [1, 3] [3.0, 4.0, 5.0]",
            "Err BadSubscript",
        ),
    },
    Entry {
        name: "trace",
        covers: &["tensor::einsum::trace"],
        contract: "contracts/tensor-einsum-f32-v1.yaml",
        audit: TENSOR_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result f32 TensorError := trace [2, 2] [1.0, 2.0, 3.0, 4.0]",
            "Ok 5.0",
        ),
        breaks: (
            "def main : Result f32 TensorError := trace [1, 4] [1.0, 2.0, 3.0, 4.0]",
            "Err BadSubscript",
        ),
    },
    Entry {
        name: "csr",
        covers: &["sparse::csr::CsrMatrix::new", "sparse::validate::validate_csr_invariants"],
        contract: "contracts/sparse-csr-f32-v1.yaml",
        audit: SPARSE_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result Nat SparseError := csr 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0]",
            "Ok 3",
        ),
        breaks: (
            "def main : Result Nat SparseError := csr 2 3 [0, 3, 2] [0, 2, 1] [1.0, 2.0, 3.0]",
            "Err BadOffsets",
        ),
    },
    Entry {
        name: "sparse_identity",
        covers: &["sparse::csr::CsrMatrix::identity"],
        contract: "contracts/sparse-csr-f32-v1.yaml",
        audit: SPARSE_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec Nat ?, Vec Nat ?, Vec f32 ?) SparseError := sparse_identity 2",
            "Ok ([0, 1, 2], [0, 1], [1.0, 1.0])",
        ),
        breaks: (
            "def main : Result (Vec Nat ?, Vec Nat ?, Vec f32 ?) SparseError := sparse_identity 4294967296",
            "Err PastU32",
        ),
    },
    Entry {
        name: "sparse_dense",
        covers: &["sparse::csr::CsrMatrix::to_dense"],
        contract: "contracts/sparse-csr-f32-v1.yaml",
        audit: SPARSE_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec f32 ?) SparseError := sparse_dense 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0]",
            "Ok [1.0, 0.0, 2.0, 0.0, 3.0, 0.0]",
        ),
        breaks: (
            "def main : Result (Vec f32 ?) SparseError := sparse_dense 2 3 [0, 2, 3] [0, 3, 1] [1.0, 2.0, 3.0]",
            "Err BadColumns",
        ),
    },
    Entry {
        name: "spmm",
        covers: &["sparse::ops::SparseOps::spmm"],
        contract: "contracts/sparse-csr-f32-v1.yaml",
        audit: SPARSE_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec f32 ?) SparseError := spmm 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] [1.0, 2.0, 3.0, 4.0, 5.0, 6.0] 2",
            "Ok [11.0, 14.0, 9.0, 12.0]",
        ),
        breaks: (
            "def main : Result (Vec f32 ?) SparseError := spmm 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] [1.0, 2.0, 3.0, 4.0, 5.0, 6.0] 3",
            "Err ProductShape",
        ),
    },
    Entry {
        name: "spgemm",
        covers: &["sparse::spgemm::spgemm"],
        contract: "contracts/sparse-csr-f32-v1.yaml",
        audit: SPARSE_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec Nat ?, Vec Nat ?, Vec f32 ?) SparseError := spgemm 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] 3 3 [0, 1, 2, 3] [0, 1, 2] [1.0, 1.0, 1.0]",
            "Ok ([0, 2, 3], [0, 2, 1], [1.0, 2.0, 3.0])",
        ),
        breaks: (
            "def main : Result (Vec Nat ?, Vec Nat ?, Vec f32 ?) SparseError := spgemm 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0]",
            "Err ProductShape",
        ),
    },
    Entry {
        name: "masked",
        covers: &["sparse::masked::MaskedCsrMatrix::new"],
        contract: "contracts/sparse-csr-f32-v1.yaml",
        audit: SPARSE_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result Nat SparseError := masked 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] [0, 1, 2] [1, 0]",
            "Ok 2",
        ),
        breaks: (
            "def main : Result Nat SparseError := masked 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] [0, 1, 1] [0]",
            "Err BadMask",
        ),
    },
    Entry {
        name: "observed_counts",
        covers: &["sparse::masked::MaskedCsrMatrix::column_observed_counts"],
        contract: "contracts/sparse-csr-f32-v1.yaml",
        audit: SPARSE_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec Nat ?) SparseError := observed_counts 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] [0, 1, 2] [1, 0]",
            "Ok [1, 1, 2]",
        ),
        breaks: (
            "def main : Result (Vec Nat ?) SparseError := observed_counts 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] [0, 1, 1] [0]",
            "Err BadMask",
        ),
    },
    Entry {
        name: "filter_columns",
        covers: &["sparse::masked::MaskedCsrMatrix::filter_columns"],
        contract: "contracts/sparse-csr-f32-v1.yaml",
        audit: SPARSE_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec Nat ?, Vec Nat ?, Vec Nat ?, Vec f32 ?, Vec Nat ?, Vec Nat ?) SparseError := filter_columns 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] [0, 1, 2] [1, 0] 1",
            "Ok ([0, 1, 2], [0, 2, 3], [0, 2, 1], [1.0, 2.0, 3.0], [0, 1, 2], [1, 0])",
        ),
        breaks: (
            "def main : Result (Vec Nat ?, Vec Nat ?, Vec Nat ?, Vec f32 ?, Vec Nat ?, Vec Nat ?) SparseError := filter_columns 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] [0, 1, 1] [0] 1",
            "Err BadMask",
        ),
    },
    Entry {
        name: "column_means",
        covers: &["sparse::masked::MaskedCsrMatrix::column_means"],
        contract: "contracts/sparse-csr-f32-v1.yaml",
        audit: SPARSE_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec f64 ?) SparseError := column_means 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] [0, 1, 2] [1, 0]",
            "Ok [1.0, 3.0, 1.0]",
        ),
        breaks: (
            "def main : Result (Vec f64 ?) SparseError := column_means 1 2 [0, 1] [0] [5.0] [0, 1] [1]",
            "Err (ColumnMissing 1)",
        ),
    },
    Entry {
        name: "sparse_column_means",
        covers: &["sparse::masked::MaskedCsrMatrix::unmasked"],
        contract: "contracts/sparse-csr-f32-v1.yaml",
        audit: SPARSE_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec f64 ?) SparseError := sparse_column_means 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0]",
            "Ok [0.5, 1.5, 1.0]",
        ),
        breaks: (
            "def main : Result (Vec f64 ?) SparseError := sparse_column_means 2 3 [1, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0]",
            "Err BadOffsets",
        ),
    },
    Entry {
        name: "knn_graph",
        covers: &["sparse::knn::knn_graph"],
        contract: "contracts/sparse-csr-f32-v1.yaml",
        audit: SPARSE_AUDIT,
        atol: 0.0,
        rtol: 0.0,
        call: (
            "def main : Result (Vec Nat ?, Vec Nat ?, Vec f32 ?) KnnError := knn_graph [0.0, 1.0, 3.0, 7.0] 4 1 1",
            "Ok ([0, 1, 2, 3, 4], [1, 0, 1, 2], [1.0, 1.0, 4.0, 16.0])",
        ),
        breaks: (
            "def main : Result (Vec Nat ?, Vec Nat ?, Vec f32 ?) KnnError := knn_graph [0.0, 1.0, 3.0, 7.0] 4 1 4",
            "Err BadK",
        ),
    },
];

/// Each built-in function with its type, and whether it is secret-safe:
/// whether it may be given `secret` values. A lower-case name is a type
/// variable, or a size where it stands as the length of a `Vec`.
///
/// A built-in can be given a `secret` only through a type variable or a
/// `secret` in its type, and a test below holds that only the ones
/// marked secret-safe have either.
pub(crate) const PRIMS: &[(&str, &str, bool)] = &[
    ("sum", "Vec f64 ? -> f64", false),
    ("map", "(a -> b) -> Vec a n -> Vec b n", true),
    ("fold", "(b -> a -> b) -> b -> Vec a ? -> b", true),
    ("zeros", "Nat -> Vec f64 ?", false),
    ("fill", "Nat -> a -> Vec a ?", true),
    ("fin", "Vec a n -> Nat -> Fin n", true),
    ("nat", "Fin n -> Nat", false),
    ("int_to_f64", "Int -> f64", false),
    ("f64_to_f32", "f64 -> f32", false),
    ("f32_to_f64", "f32 -> f64", false),
    ("nat_to_f64", "Nat -> f64", false),
    ("nat_to_f32", "Nat -> f32", false),
    ("sum_f32", "Vec f32 ? -> f32", false),
    ("sqrt_f64", "f64 -> f64", false),
    ("sqrt_f32", "f32 -> f32", false),
    ("is_finite_f64", "f64 -> Bool", false),
    ("is_finite_f32", "f32 -> Bool", false),
    ("exp_f64", "f64 -> f64", false),
    ("ln_f64", "f64 -> f64", false),
    ("sin_f64", "f64 -> f64", false),
    ("cos_f64", "f64 -> f64", false),
    ("tanh_f64", "f64 -> f64", false),
    ("abs_f64", "f64 -> f64", false),
    ("floor_f64", "f64 -> f64", false),
    ("ceil_f64", "f64 -> f64", false),
    ("trunc_f64", "f64 -> f64", false),
    ("nearest_f64", "f64 -> f64", false),
    ("atan2_f64", "f64 -> f64 -> f64", false),
    ("atan_f64", "f64 -> f64", false),
    ("asin_f64", "f64 -> f64", false),
    ("acos_f64", "f64 -> f64", false),
    ("sinh_f64", "f64 -> f64", false),
    ("cosh_f64", "f64 -> f64", false),
    ("log2_f64", "f64 -> f64", false),
    ("log10_f64", "f64 -> f64", false),
    ("tan_f64", "f64 -> f64", false),
    ("hypot_f64", "f64 -> f64 -> f64", false),
    ("expm1_f64", "f64 -> f64", false),
    ("ln1p_f64", "f64 -> f64", false),
    ("sigmoid_f64", "f64 -> f64", false),
    ("softplus_f64", "f64 -> f64", false),
    ("clamp_f64", "f64 -> f64 -> f64 -> f64", false),
    ("lerp_f64", "f64 -> f64 -> f64 -> f64", false),
    ("smoothstep_f64", "f64 -> f64 -> f64 -> f64", false),
    ("abs_f32", "f32 -> f32", false),
    ("ceil_f32", "f32 -> f32", false),
    ("floor_f32", "f32 -> f32", false),
    ("trunc_f32", "f32 -> f32", false),
    ("nearest_f32", "f32 -> f32", false),
    ("min_f32", "f32 -> f32 -> f32", false),
    ("max_f32", "f32 -> f32 -> f32", false),
    ("copysign_f32", "f32 -> f32 -> f32", false),
    ("clamp_f32", "f32 -> f32 -> f32 -> f32", false),
    ("lerp_f32", "f32 -> f32 -> f32 -> f32", false),
    ("smoothstep_f32", "f32 -> f32 -> f32 -> f32", false),
    ("hypot_f32", "f32 -> f32 -> f32", false),
    ("exp2_f64", "f64 -> f64", false),
    ("cbrt_f64", "f64 -> f64", false),
    ("erf_f64", "f64 -> f64", false),
    ("gelu_f64", "f64 -> f64", false),
    ("silu_f64", "f64 -> f64", false),
    ("sign_f64", "f64 -> f64", false),
    ("relu_f64", "f64 -> f64", false),
    ("relu_f32", "f32 -> f32", false),
    ("pow_f64", "f64 -> f64 -> f64", false),
    ("min_f64", "f64 -> f64 -> f64", false),
    ("max_f64", "f64 -> f64 -> f64", false),
    ("copysign_f64", "f64 -> f64 -> f64", false),
    (
        "cholesky",
        "Vec f64 ? -> Nat -> Result (Vec f64 ?) SolveError",
        false,
    ),
    (
        "cholesky_solve",
        "Vec f64 ? -> Nat -> Vec f64 ? -> Result (Vec f64 ?) SolveError",
        false,
    ),
    (
        "cholesky_f32",
        "Vec f32 ? -> Nat -> Result (Vec f32 ?) SolveError",
        false,
    ),
    (
        "cholesky_solve_f32",
        "Vec f32 ? -> Nat -> Vec f32 ? -> Result (Vec f32 ?) SolveError",
        false,
    ),
    (
        "lu_solve",
        "Vec f32 ? -> Nat -> Vec f32 ? -> Result (Vec f32 ?) SolveError",
        false,
    ),
    (
        "lu_l",
        "Vec f32 ? -> Nat -> Result (Vec f32 ?) SolveError",
        false,
    ),
    (
        "lu_u",
        "Vec f32 ? -> Nat -> Result (Vec f32 ?) SolveError",
        false,
    ),
    (
        "lu_p",
        "Vec f32 ? -> Nat -> Result (Vec f32 ?) SolveError",
        false,
    ),
    (
        "syrk",
        "Vec f32 ? -> Nat -> Nat -> f32 -> f32 -> Vec f32 ? -> Result (Vec f32 ?) SolveError",
        false,
    ),
    (
        "syr2k",
        "Vec f32 ? -> Vec f32 ? -> Nat -> Nat -> f32 -> f32 -> Vec f32 ? -> Result (Vec f32 ?) SolveError",
        false,
    ),
    (
        "trmm",
        "Vec f32 ? -> Nat -> Nat -> f32 -> Vec f32 ? -> Result (Vec f32 ?) SolveError",
        false,
    ),
    (
        "symm",
        "Vec f32 ? -> Vec f32 ? -> Nat -> Nat -> f32 -> f32 -> Vec f32 ? -> Result (Vec f32 ?) SolveError",
        false,
    ),
    (
        "qr_r",
        "Vec f32 ? -> Nat -> Nat -> Result (Vec f32 ?) SolveError",
        false,
    ),
    (
        "qr_q",
        "Vec f32 ? -> Nat -> Nat -> Result (Vec f32 ?) SolveError",
        false,
    ),
    (
        "qr_solve",
        "Vec f32 ? -> Nat -> Nat -> Vec f32 ? -> Result (Vec f32 ?) SolveError",
        false,
    ),
    (
        "trsm",
        "Vec f32 ? -> Nat -> Nat -> Triangle -> Diagonal -> Vec f32 ? -> Result (Vec f32 ?) SolveError",
        false,
    ),
    (
        "fft",
        "Vec f32 ? -> Vec f32 ? -> Result (Vec f32 ?, Vec f32 ?) FftError",
        false,
    ),
    (
        "ifft",
        "Vec f32 ? -> Vec f32 ? -> Result (Vec f32 ?, Vec f32 ?) FftError",
        false,
    ),
    (
        "rfft",
        "Vec f32 ? -> Result (Vec f32 ?, Vec f32 ?) FftError",
        false,
    ),
    (
        "irfft",
        "Vec f32 ? -> Vec f32 ? -> Nat -> Result (Vec f32 ?) FftError",
        false,
    ),
    (
        "fft2",
        "Vec f32 ? -> Vec f32 ? -> Nat -> Nat -> Result (Vec f32 ?, Vec f32 ?) FftError",
        false,
    ),
    (
        "fft3",
        "Vec f32 ? -> Vec f32 ? -> Nat -> Nat -> Nat -> Result (Vec f32 ?, Vec f32 ?) FftError",
        false,
    ),
    (
        "ifft3",
        "Vec f32 ? -> Vec f32 ? -> Nat -> Nat -> Nat -> Result (Vec f32 ?, Vec f32 ?) FftError",
        false,
    ),
    (
        "fft_batched",
        "Vec f32 ? -> Vec f32 ? -> Nat -> Nat -> Bool -> Result (Vec f32 ?, Vec f32 ?) FftError",
        false,
    ),
    (
        "dft",
        "Vec f32 ? -> Vec f32 ? -> Bool -> Result (Vec f32 ?, Vec f32 ?) FftError",
        false,
    ),
    (
        "philox",
        "Vec Nat 2 -> Vec Nat 4 -> Option (Vec Nat 4)",
        false,
    ),
    ("threefry", "Vec Nat 4 -> Vec Nat 4 -> Vec Nat 4", false),
    ("threefry_f64", "Vec Nat 4 -> Vec Nat 4 -> Vec f64 4", false),
    (
        "tensor",
        "Vec Nat ? -> Vec f32 ? -> Result (Vec f32 ?) TensorError",
        false,
    ),
    (
        "reshape",
        "Vec Nat ? -> Vec f32 ? -> Vec Nat ? -> Result (Vec f32 ?) TensorError",
        false,
    ),
    (
        "einsum",
        "Str -> Vec Nat ? -> Vec f32 ? -> Vec Nat ? -> Vec f32 ? -> Result (Vec Nat ?, Vec f32 ?) TensorError",
        false,
    ),
    (
        "matmul",
        "Vec Nat ? -> Vec f32 ? -> Vec Nat ? -> Vec f32 ? -> Result (Vec Nat ?, Vec f32 ?) TensorError",
        false,
    ),
    (
        "batch_matmul",
        "Vec Nat ? -> Vec f32 ? -> Vec Nat ? -> Vec f32 ? -> Result (Vec Nat ?, Vec f32 ?) TensorError",
        false,
    ),
    (
        "outer",
        "Vec Nat ? -> Vec f32 ? -> Vec Nat ? -> Vec f32 ? -> Result (Vec Nat ?, Vec f32 ?) TensorError",
        false,
    ),
    (
        "trace",
        "Vec Nat ? -> Vec f32 ? -> Result f32 TensorError",
        false,
    ),
    (
        "csr",
        "Nat -> Nat -> Vec Nat ? -> Vec Nat ? -> Vec f32 ? -> Result Nat SparseError",
        false,
    ),
    (
        "sparse_identity",
        "Nat -> Result (Vec Nat ?, Vec Nat ?, Vec f32 ?) SparseError",
        false,
    ),
    (
        "sparse_dense",
        "Nat -> Nat -> Vec Nat ? -> Vec Nat ? -> Vec f32 ? -> Result (Vec f32 ?) SparseError",
        false,
    ),
    (
        "spmm",
        "Nat -> Nat -> Vec Nat ? -> Vec Nat ? -> Vec f32 ? -> Vec f32 ? -> Nat -> Result (Vec f32 ?) SparseError",
        false,
    ),
    (
        "spgemm",
        "Nat -> Nat -> Vec Nat ? -> Vec Nat ? -> Vec f32 ? -> Nat -> Nat -> Vec Nat ? -> Vec Nat ? -> Vec f32 ? -> Result (Vec Nat ?, Vec Nat ?, Vec f32 ?) SparseError",
        false,
    ),
    (
        "masked",
        "Nat -> Nat -> Vec Nat ? -> Vec Nat ? -> Vec f32 ? -> Vec Nat ? -> Vec Nat ? -> Result Nat SparseError",
        false,
    ),
    (
        "observed_counts",
        "Nat -> Nat -> Vec Nat ? -> Vec Nat ? -> Vec f32 ? -> Vec Nat ? -> Vec Nat ? -> Result (Vec Nat ?) SparseError",
        false,
    ),
    (
        "filter_columns",
        "Nat -> Nat -> Vec Nat ? -> Vec Nat ? -> Vec f32 ? -> Vec Nat ? -> Vec Nat ? -> Nat -> Result (Vec Nat ?, Vec Nat ?, Vec Nat ?, Vec f32 ?, Vec Nat ?, Vec Nat ?) SparseError",
        false,
    ),
    (
        "column_means",
        "Nat -> Nat -> Vec Nat ? -> Vec Nat ? -> Vec f32 ? -> Vec Nat ? -> Vec Nat ? -> Result (Vec f64 ?) SparseError",
        false,
    ),
    (
        "sparse_column_means",
        "Nat -> Nat -> Vec Nat ? -> Vec Nat ? -> Vec f32 ? -> Result (Vec f64 ?) SparseError",
        false,
    ),
    (
        "knn_graph",
        "Vec f32 ? -> Nat -> Nat -> Nat -> Result (Vec Nat ?, Vec Nat ?, Vec f32 ?) KnnError",
        false,
    ),
    ("read_file", "Str -> Result Str IoError", false),
    ("secret_file", "Str -> Result (secret Str) IoError", false),
    // One bit of a secret, made public on purpose.
    ("secret_env", "Str -> Result (secret Str) IoError", false),
    ("secret.matches", "secret Str -> Str -> Bool", true),
    // The parser writes it for `declassify authorization`: from here
    // on, this run sends the text as the bearer token of every call of
    // a tool. What comes back is only whether the text can be sent:
    // `Err Unauthorized` when it could not be the value of a header.
    (
        "declassify.authorization",
        "secret Str -> Result () McpError",
        true,
    ),
    ("write_file", "Str -> Str -> Result Nat IoError", false),
    ("print", "Str -> Result Nat IoError", false),
    // The call of a tool on another server. Only the parser writes it:
    // `tool` is a keyword, so no program can name it. Its arguments
    // are the address, the name of the tool, the names of the
    // parameters, and their values (one value, or a tuple of them).
    ("tool", "Str -> Str -> Str -> a -> Result b McpError", false),
];

/// The built-ins whose result is not secret when they are given a
/// secret. `secret.matches` makes one bit public, whether the secret
/// is a given text. `declassify.authorization` makes one bit public,
/// whether the secret could be the value of a header; the secret
/// itself goes to the server the program then calls.
pub(crate) const RELEASES: [&str; 2] = ["secret.matches", "declassify.authorization"];

/// The built-ins that are `io`.
const IO: [&str; 5] = [
    "read_file",
    "secret_file",
    "secret_env",
    "write_file",
    "print",
];

/// The effects of a built-in. Every one not named here is `pure`.
pub(crate) fn effects(name: &str) -> Effects {
    if name == "tool" || name == "declassify.authorization" {
        Effects::MCP
    } else if IO.contains(&name) {
        Effects::IO
    } else {
        Effects::PURE
    }
}

pub(crate) fn prims(arity: &BTreeMap<String, usize>) -> Result<HashMap<String, Scheme>, Error> {
    let mut out = HashMap::new();
    for (name, text, _) in PRIMS {
        out.insert((*name).to_string(), scheme_of(text, arity)?);
    }
    Ok(out)
}

/// Reads the type of a built-in function.
pub(crate) fn scheme_of(text: &str, arity: &BTreeMap<String, usize>) -> Result<Scheme, Error> {
    let (params, ret) = match parse_type(text)? {
        TyExpr::Fn(params, ret) => (params, *ret),
        other => (Vec::new(), other),
    };
    let (mut ty_params, mut size_params) = (Vec::new(), Vec::new());
    let mut r = Resolver {
        arity,
        ty_params: Names::Open(&mut ty_params),
        sizes: Names::Open(&mut size_params),
        pos: Pos::default(),
    };
    let params = params
        .iter()
        .map(|t| r.ty(t))
        .collect::<Result<Vec<_>, _>>()?;
    let ret = r.ty(&ret)?;
    if let Some(both) = ty_params.iter().find(|p| size_params.contains(p)) {
        return Err(Error::at(
            Pos::default(),
            format!("`{both}` is used as a type and as a size"),
        ));
    }
    Ok(Scheme {
        ty_params,
        size_params,
        params,
        ret,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arity() -> BTreeMap<String, usize> {
        BTreeMap::from([
            ("Option".to_string(), 1),
            ("Result".to_string(), 2),
            ("SolveError".to_string(), 0),
            ("Triangle".to_string(), 0),
            ("Diagonal".to_string(), 0),
            ("FftError".to_string(), 0),
            ("IoError".to_string(), 0),
            ("McpError".to_string(), 0),
            ("TensorError".to_string(), 0),
            ("SparseError".to_string(), 0),
            ("KnnError".to_string(), 0),
        ])
    }

    #[test]
    fn every_builtin_reads_and_prints_back() {
        let all = prims(&arity()).unwrap();
        assert_eq!(all.len(), PRIMS.len());
        for (name, text, _) in PRIMS {
            let s = &all[*name];
            let shown = crate::types::Ty::Fn(s.params.clone(), Box::new(s.ret.clone()));
            assert_eq!(&shown.to_string(), text, "{name}");
        }
        let map = &all["map"];
        assert_eq!(map.ty_params, ["a", "b"]);
        assert_eq!(map.size_params, ["n"]);
    }

    /// Whether the mark of a built-in is right for its type.
    fn mark_ok(text: &str, secret_safe: bool) -> bool {
        let s = scheme_of(text, &arity()).unwrap();
        let open = !s.ty_params.is_empty() || s.params.iter().any(|t| t.has_secret());
        secret_safe || !open
    }

    /// A built-in that calls aprender has a check of its own, and that
    /// check must never read a secret: none is marked secret-safe, so
    /// by the test below none has a type that could take one, called
    /// or handed on as a value.
    #[test]
    fn no_builtin_that_calls_aprender_can_be_given_a_secret() {
        for entry in APRENDER {
            let found = PRIMS.iter().find(|(name, ..)| *name == entry.name);
            let (_, text, secret_safe) = found.unwrap_or_else(|| panic!("{}", entry.name));
            assert!(!secret_safe, "{}", entry.name);
            assert!(mark_ok(text, false), "{}", entry.name);
        }
        assert!(!APRENDER.is_empty());
    }

    #[test]
    fn only_a_secret_safe_builtin_can_be_given_a_secret() {
        for (name, text, secret_safe) in PRIMS {
            // `tool` sends its argument to another server, so it is not
            // secret-safe, and its type is open. No secret reaches it:
            // only the parser writes a call of it, on the parameters of
            // a function marked `tool`, and those hold no secret
            // (`tests/mcp_client.rs` plants one, plain and inside a type).
            if *name == "tool" {
                assert!(!*secret_safe);
                continue;
            }
            assert!(
                mark_ok(text, *secret_safe),
                "{name} is not marked secret-safe"
            );
        }
        // Planted: an entry that could take a secret without the mark.
        assert!(!mark_ok("(a -> b) -> Vec a n -> Vec b n", false));
        assert!(!mark_ok("secret Int -> Int", false));
        assert!(mark_ok("secret Int -> Int", true));
        assert!(mark_ok("Int -> f64", false));
    }

    #[test]
    fn a_type_without_an_arrow_is_a_constant() {
        let s = scheme_of("Option a", &arity()).unwrap();
        assert!(s.params.is_empty());
        assert_eq!(s.ret.to_string(), "Option a");
    }

    #[test]
    fn bad_builtin_types_are_refused() {
        let err = |text: &str| scheme_of(text, &arity()).unwrap_err().msg;
        assert!(err("Vec a a").contains("as a type and as a size"));
        assert!(err("a -> Vec n n").contains("as a type and as a size"));
        assert!(err("Nope a").contains("unknown type `Nope`"));
        assert!(err("a -> Nope").contains("unknown type `Nope`"));
        assert!(scheme_of("a ->", &arity()).is_err());
    }

    const SURFACE: &str = include_str!("../prelude/surface.txt");
    const EXCLUDED: &str = include_str!("../prelude/excluded.txt");
    const PENDING: &str = include_str!("../prelude/pending.txt");

    /// The lines of a list file that are not comments.
    fn lines(text: &str) -> Vec<&str> {
        text.lines().filter(|l| !l.starts_with('#')).collect()
    }

    /// What is wrong with the lists: a public function of aprender that
    /// is not in exactly one of them, or an entry that names no function.
    fn problems(
        surface: &[&str],
        covered: &[&str],
        excluded: &[&str],
        pending: &[&str],
    ) -> Vec<String> {
        let mut out = Vec::new();
        let paths: Vec<&str> = excluded
            .iter()
            .map(|l| l.split(" | ").next().unwrap_or(l))
            .collect();
        for line in excluded {
            if line
                .split(" | ")
                .nth(1)
                .is_none_or(|why| why.trim().is_empty())
            {
                out.push(format!("excluded without a reason: {line}"));
            }
        }
        let shut = |f: &str| -> usize {
            let covers = |p: &&&str| match p.strip_suffix('*') {
                Some(start) => f.starts_with(start),
                None => **p == f,
            };
            paths.iter().filter(covers).count()
        };
        for f in surface {
            let places =
                usize::from(covered.contains(f)) + shut(f) + usize::from(pending.contains(f));
            match places {
                1 => {}
                0 => out.push(format!("in no list: {f}")),
                _ => out.push(format!("in more than one list: {f}")),
            }
        }
        for name in covered.iter().chain(pending) {
            if !surface.contains(name) {
                out.push(format!("names no function of aprender: {name}"));
            }
        }
        for p in &paths {
            let start = p.strip_suffix('*').unwrap_or(p);
            let exact = start.len() == p.len();
            if !surface
                .iter()
                .any(|f| if exact { f == p } else { f.starts_with(start) })
            {
                out.push(format!("names no function of aprender: {p}"));
            }
        }
        out
    }

    fn covered() -> Vec<&'static str> {
        APRENDER
            .iter()
            .flat_map(|e| e.covers.iter().copied())
            .collect()
    }

    #[test]
    fn every_public_function_of_aprender_is_in_exactly_one_list() {
        let found = problems(
            &lines(SURFACE),
            &covered(),
            &lines(EXCLUDED),
            &lines(PENDING),
        );
        assert!(found.is_empty(), "{found:#?}");
    }

    #[test]
    fn a_broken_list_is_reported() {
        let surface = ["a::f", "a::g", "b::T::h"];
        let ok = problems(
            &surface,
            &["a::f"],
            &["b::T::* | .is_none_or(|why| why.trim().is_empty())"],
            &["a::g"],
        );
        assert!(ok.is_empty(), "{ok:?}");
        let found = |c: &[&str], x: &[&str], p: &[&str]| problems(&surface, c, x, p).join("\n");
        assert!(found(
            &["a::f"],
            &["b::T::* | .is_none_or(|why| why.trim().is_empty())"],
            &[]
        )
        .contains("in no list: a::g"));
        assert!(found(
            &["a::f", "a::g"],
            &["b::* | .is_none_or(|why| why.trim().is_empty())"],
            &["a::g"]
        )
        .contains("in more than one list: a::g"));
        assert!(found(&["a::f"], &["b::T::h"], &["a::g"])
            .contains("excluded without a reason: b::T::h"));
        let twice = found(&["a::f"], &["b::T::* | why", "b::T::h | why"], &["a::g"]);
        assert!(twice.contains("in more than one list: b::T::h"));
        assert!(found(&["a::f"], &["b::T::h | "], &["a::g"]).contains("excluded without a reason"));
        assert!(found(
            &["a::f", "a::z"],
            &["b::T::* | .is_none_or(|why| why.trim().is_empty())"],
            &["a::g"]
        )
        .contains("names no function of aprender: a::z"));
        assert!(found(
            &["a::f"],
            &[
                "b::T::* | .is_none_or(|why| why.trim().is_empty())",
                "c::* | why"
            ],
            &["a::g"]
        )
        .contains("names no function of aprender: c::*"));
        assert!(found(
            &["a::f"],
            &[
                "b::T::* | .is_none_or(|why| why.trim().is_empty())",
                "a::q | why"
            ],
            &["a::g"]
        )
        .contains("names no function of aprender: a::q"));
    }

    /// The release check of R2. It fails until the prelude holds every
    /// function that is not excluded; run it with `--ignored`.
    #[test]
    #[ignore = "release check: fails while prelude/pending.txt has entries"]
    fn no_function_of_aprender_is_pending() {
        assert_eq!(lines(PENDING), Vec::<&str>::new());
    }

    #[test]
    fn the_lists_name_one_aprender_commit_and_the_build_one_release() {
        assert_eq!(
            SURFACE.lines().next(),
            Some(format!("# aprender {APRENDER_COMMIT}").as_str())
        );
        let manifest = include_str!("../Cargo.toml");
        let deps: Vec<&str> = manifest
            .lines()
            .filter(|l| l.starts_with("aprender-"))
            .collect();
        assert_eq!(deps.len(), 5);
        for dep in deps {
            // The exact release, and from nowhere but the registry.
            let wants = format!(" = \"={APRENDER_VERSION}\"");
            assert!(dep.ends_with(&wants), "{dep}");
        }
        assert!(!manifest.contains("git =") && !manifest.contains("rev ="));
        // What the build resolves: `ruchy`, and those five at that
        // release from the registry. A dependency written any other
        // way in the manifest shows here.
        let lock = include_str!("../Cargo.lock");
        let packages: Vec<&str> = lock.split("[[package]]\n").skip(1).collect();
        let registry = "source = \"registry+https://github.com/rust-lang/crates.io-index\"\n";
        let release = format!("version = \"{APRENDER_VERSION}\"\n");
        let ours = |p: &&&str| p.starts_with("name = \"aprender-");
        assert_eq!(packages.iter().filter(ours).count(), 5);
        assert_eq!(packages.len(), 6);
        for p in packages.iter().filter(ours) {
            assert!(p.contains(&release) && p.contains(registry), "{p}");
            assert!(
                p.contains("checksum = \"") && !p.contains("dependencies = ["),
                "{p}"
            );
        }
        assert!(packages.iter().any(|p| p.starts_with("name = \"ruchy\"\n")));
    }

    /// What is wrong with the record of an entry.
    fn record_problems(e: &Entry) -> Vec<&'static str> {
        let mut out = Vec::new();
        if !PRIMS.iter().any(|(name, ..)| *name == e.name) {
            out.push("it is not a built-in");
        }
        if e.covers.is_empty() {
            out.push("it covers no function of aprender");
        }
        if !e.contract.starts_with("contracts/") || !e.contract.ends_with(".yaml") {
            out.push("it has no pv contract");
        }
        if e.audit.commit != APRENDER_COMMIT {
            out.push("it was audited at another commit");
        }
        if e.audit.method.is_empty() || e.audit.reviewer.is_empty() || e.audit.authors.is_empty() {
            out.push("its audit record is not complete");
        }
        let reviewer = e.audit.reviewer.to_lowercase();
        if e.audit.authors.iter().any(|a| {
            let a = a.to_lowercase();
            a.contains(&reviewer) || reviewer.contains(&a)
        }) {
            out.push("its reviewer is one of its authors");
        }
        if !(0.0..=1e-12).contains(&e.atol) || !(0.0..=1e-9).contains(&e.rtol) {
            out.push("its tolerance is outside the limits");
        }
        out
    }

    #[test]
    fn every_aprender_builtin_has_a_full_record() {
        for e in APRENDER {
            assert_eq!(record_problems(e), Vec::<&str>::new(), "{}", e.name);
        }
        // A built-in is recorded exactly when the code that calls
        // aprender runs it.
        for (name, ..) in PRIMS {
            let prim = crate::code::Prim::named(name).unwrap();
            let args = vec![crate::value::Value::Nat(0); prim.arity()];
            let runs = crate::aprender::call(prim, &args).is_some();
            let recorded = APRENDER.iter().filter(|e| e.name == *name).count();
            assert_eq!(recorded, usize::from(runs), "{name}");
        }
    }

    #[test]
    fn a_broken_record_is_reported() {
        let good = || Entry {
            name: "cholesky",
            covers: &["solve::cholesky_f64::cholesky_f64"],
            contract: "contracts/x.yaml",
            audit: Audit {
                commit: APRENDER_COMMIT,
                method: "review",
                reviewer: "someone else",
                authors: &["An Author"],
            },
            atol: 0.0,
            rtol: 0.0,
            call: ("", ""),
            breaks: ("", ""),
        };
        assert!(record_problems(&good()).is_empty());
        let with = |change: fn(&mut Entry)| {
            let mut e = good();
            change(&mut e);
            record_problems(&e)
        };
        assert_eq!(with(|e| e.name = "nope"), ["it is not a built-in"]);
        assert_eq!(
            with(|e| e.covers = &[]),
            ["it covers no function of aprender"]
        );
        assert_eq!(with(|e| e.contract = ""), ["it has no pv contract"]);
        assert_eq!(
            with(|e| e.audit.commit = "abc"),
            ["it was audited at another commit"]
        );
        assert_eq!(
            with(|e| e.audit.method = ""),
            ["its audit record is not complete"]
        );
        assert_eq!(
            with(|e| e.audit.reviewer = "an author"),
            ["its reviewer is one of its authors"]
        );
        assert_eq!(
            with(|e| e.rtol = 1e-8),
            ["its tolerance is outside the limits"]
        );
        assert_eq!(
            with(|e| e.atol = f64::NAN),
            ["its tolerance is outside the limits"]
        );
    }

    fn run(src: &str) -> String {
        let prog =
            crate::parse::parse(&format!("{src}\n")).unwrap_or_else(|e| panic!("{e}\n{src}"));
        let checked = match crate::check::check(&prog) {
            Ok(checked) => checked,
            Err(e) => return format!("refused: {e}"),
        };
        match crate::vm::run(&crate::lower::lower(&checked)) {
            Ok(text) => text,
            Err(fault) => format!("fault: {fault}"),
        }
    }

    #[test]
    fn every_aprender_builtin_runs_with_no_import() {
        for e in APRENDER {
            assert_eq!(run(e.call.0), e.call.1, "{}", e.name);
        }
    }

    #[test]
    fn every_aprender_builtin_reports_an_input_that_breaks_what_it_requires() {
        for e in APRENDER {
            assert_eq!(run(e.breaks.0), e.breaks.1, "{}", e.name);
            assert_ne!(e.breaks.0, e.call.0, "{}", e.name);
        }
    }
}
