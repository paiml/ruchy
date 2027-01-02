//! The built-in types and functions, as the checker sees them. This is
//! the starting set; the full prelude over aprender comes with the
//! interpreter.
//!
//! A built-in whose type has a bare type variable must treat values of
//! that type as opaque: it may move and copy them, never inspect them.
//! `secret` values pass through such functions. Three built-ins here take
//! something out of `secret` (`RELEASES`): `secret.matches` gives, as a
//! public `Bool`, whether a secret is a given public text,
//! `declassify authorization` sends one as the token of tool calls, and
//! `exec_with_secrets` forwards explicit `(name, secret Str)` pairs into
//! an authorized child process's environment.

use crate::ast::TyExpr;
use crate::check::{Names, Resolver};
use crate::effect::Effects;
use crate::lex::Pos;
use crate::ordered::Map;
use crate::parse::parse_type;
use crate::types::Scheme;
use crate::Error;
use std::cell::OnceCell;
use std::collections::HashMap;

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

/// The aprender release the tests take from crates.io, to hold the kernels
/// of `src/rust/kernels` against. For each of the five crates, `src` of this
/// release was compared by hand with `src` at `APRENDER_COMMIT` (`diff -r`)
/// and is the same; no test here repeats that comparison.
pub const APRENDER_VERSION: &str = "0.83.2";

const fn audit(method: &'static str) -> Audit {
    Audit {
        commit: APRENDER_COMMIT,
        method,
        reviewer: "gemini-4-hydrogen-low",
        authors: &["Noah Gift", "Claude Fable 5.2"],
    }
}

const fn entry(
    name: &'static str,
    covers: &'static [&'static str],
    contract: &'static str,
    audit: Audit,
    call: (&'static str, &'static str),
    breaks: (&'static str, &'static str),
) -> Entry {
    Entry {
        name,
        covers,
        contract,
        audit,
        atol: 0.0,
        rtol: 0.0,
        call,
        breaks,
    }
}

const CHOLESKY_AUDIT: Audit =
    audit("review, and 1,000,000 fuzz inputs with no panic (src/aprender.rs)");
const F32_AUDIT: Audit = audit("review, and 1,000,000 fuzz inputs with no panic (src/aprender.rs)");
const FFT_AUDIT: Audit = audit("review, and 1,000,000 fuzz inputs with no panic (src/fft.rs)");
const RAND_AUDIT: Audit = audit("review, and 1,000,000 fuzz inputs with no panic (src/rand.rs)");
const TENSOR_AUDIT: Audit =
    audit("review, and 1,000,000 fuzz inputs with no panic (src/tensor.rs)");
const SPARSE_AUDIT: Audit =
    audit("review, and 1,000,000 fuzz inputs with no panic (src/sparse.rs)");

/// The built-ins with an algorithm of aprender, and what it covers there.
pub const APRENDER: &[Entry] = &[
    entry("cholesky", &["solve::cholesky_f64::cholesky_f64"], "contracts/simular/f64-dense-solve-v1.yaml", CHOLESKY_AUDIT, ("def main : Result (Vec f64 ?) SolveError := cholesky [4.0, 2.0, 2.0, 5.0] 2", "Ok [2.0, 0.0, 1.0, 2.0]"), ("def main : Result (Vec f64 ?) SolveError := cholesky [1.0, 2.0, 2.0, 1.0] 2", "Err (NotPositiveDefinite 1)")),
    entry("cholesky_solve", &["solve::cholesky_f64::CholeskyF64::solve"], "contracts/simular/f64-dense-solve-v1.yaml", CHOLESKY_AUDIT, ("def main : Result (Vec f64 ?) SolveError := cholesky_solve [2.0, 0.0, 1.0, 2.0] 2 [8.0, 12.0]", "Ok [1.0, 2.0]"), ("def main : Result (Vec f64 ?) SolveError := cholesky_solve [2.0, 0.0, 1.0, 2.0] 2 [8.0]", "Err WrongLength")),
    entry("cholesky_f32", &["solve::cholesky::cholesky"], "contracts/dense-solve-f32-v1.yaml", F32_AUDIT, ("def main : Result (Vec f32 ?) SolveError := cholesky_f32 [4.0, 2.0, 2.0, 5.0] 2", "Ok [2.0, 0.0, 1.0, 2.0]"), ("def main : Result (Vec f32 ?) SolveError := cholesky_f32 [1.0, 2.0, 2.0, 1.0] 2", "Err (NotPositiveDefinite 1)")),
    entry("cholesky_solve_f32", &["solve::cholesky::CholeskyFactorization::solve"], "contracts/dense-solve-f32-v1.yaml", F32_AUDIT, ("def main : Result (Vec f32 ?) SolveError := cholesky_solve_f32 [2.0, 0.0, 1.0, 2.0] 2 [8.0, 12.0]", "Ok [1.0, 2.0]"), ("def main : Result (Vec f32 ?) SolveError := cholesky_solve_f32 [2.0, 0.0, 1.0, 2.0] 2 [8.0]", "Err WrongLength")),
    entry("lu_solve", &["solve::lu::lu_factorize", "solve::lu::LuFactorization::solve"], "contracts/dense-solve-f32-v1.yaml", F32_AUDIT, ("def main : Result (Vec f32 ?) SolveError := lu_solve [2.0, 5.0, 4.0, 6.0] 2 [12.0, 16.0]", "Ok [1.0, 2.0]"), ("def main : Result (Vec f32 ?) SolveError := lu_solve [1.0, 2.0, 2.0, 4.0] 2 [1.0, 1.0]", "Err (Singular 1)")),
    entry("lu_l", &["solve::lu::LuFactorization::extract_l"], "contracts/dense-solve-f32-v1.yaml", F32_AUDIT, ("def main : Result (Vec f32 ?) SolveError := lu_l [2.0, 5.0, 4.0, 6.0] 2", "Ok [1.0, 0.0, 0.5, 1.0]"), ("def main : Result (Vec f32 ?) SolveError := lu_l [1.0, 2.0, 2.0, 4.0] 2", "Err (Singular 1)")),
    entry("lu_u", &["solve::lu::LuFactorization::extract_u"], "contracts/dense-solve-f32-v1.yaml", F32_AUDIT, ("def main : Result (Vec f32 ?) SolveError := lu_u [2.0, 5.0, 4.0, 6.0] 2", "Ok [4.0, 6.0, 0.0, 2.0]"), ("def main : Result (Vec f32 ?) SolveError := lu_u [2.0, 5.0, 4.0] 2", "Err NotSquare")),
    entry("lu_p", &["solve::lu::LuFactorization::extract_p"], "contracts/dense-solve-f32-v1.yaml", F32_AUDIT, ("def main : Result (Vec f32 ?) SolveError := lu_p [2.0, 5.0, 4.0, 6.0] 2", "Ok [0.0, 1.0, 1.0, 0.0]"), ("def main : Result (Vec f32 ?) SolveError := lu_p [0.0, 0.0, 0.0, 0.0] 2", "Err (Singular 0)")),
    entry("syrk", &["solve::blas3::syrk"], "contracts/dense-blas3-qr-trsm-f32-v1.yaml", F32_AUDIT, ("def main : Result (Vec f32 ?) SolveError := syrk [1.0, 2.0, 3.0, 4.0] 2 2 2.0 3.0 [1.0, 1.0, 1.0, 1.0]", "Ok [13.0, 25.0, 25.0, 53.0]"), ("def main : Result (Vec f32 ?) SolveError := syrk [1.0, 2.0, 3.0] 2 2 2.0 3.0 [1.0, 1.0, 1.0, 1.0]", "Err WrongLength")),
    entry("syr2k", &["solve::blas3::syr2k"], "contracts/dense-blas3-qr-trsm-f32-v1.yaml", F32_AUDIT, ("def main : Result (Vec f32 ?) SolveError := syr2k [1.0, 2.0, 3.0, 4.0] [1.0, 0.0, 0.0, 1.0] 2 2 1.0 0.0 [0.0, 0.0, 0.0, 0.0]", "Ok [2.0, 5.0, 5.0, 8.0]"), ("def main : Result (Vec f32 ?) SolveError := syr2k [1.0, 2.0, 3.0, 4.0] [1.0, 0.0, 0.0] 2 2 1.0 0.0 [0.0, 0.0, 0.0, 0.0]", "Err WrongLength")),
    entry("trmm", &["solve::blas3::trmm"], "contracts/dense-blas3-qr-trsm-f32-v1.yaml", F32_AUDIT, ("def main : Result (Vec f32 ?) SolveError := trmm [2.0, 9.0, 3.0, 4.0] 2 2 2.0 [1.0, 2.0, 3.0, 4.0]", "Ok [4.0, 8.0, 30.0, 44.0]"), ("def main : Result (Vec f32 ?) SolveError := trmm [2.0, 9.0, 3.0, 4.0] 2 2 2.0 [1.0, 2.0, 3.0]", "Err WrongLength")),
    entry("symm", &["solve::blas3::symm"], "contracts/dense-blas3-qr-trsm-f32-v1.yaml", F32_AUDIT, ("def main : Result (Vec f32 ?) SolveError := symm [1.0, 2.0, 2.0, 3.0] [1.0, 2.0] 2 1 2.0 1.0 [1.0, 1.0]", "Ok [11.0, 17.0]"), ("def main : Result (Vec f32 ?) SolveError := symm [1.0, 2.0, 2.0, 3.0] [1.0, 2.0] 2 1 2.0 1.0 [1.0]", "Err WrongLength")),
    entry("qr_r", &["solve::qr::qr_factorize", "solve::qr::QrFactorization::extract_r"], "contracts/dense-blas3-qr-trsm-f32-v1.yaml", F32_AUDIT, ("def main : Result (Vec f32 ?) SolveError := qr_r [0.0, 1.0, 2.0, 3.0] 2 2", "Ok [-2.0, -3.0, 0.0, 1.0]"), ("def main : Result (Vec f32 ?) SolveError := qr_r [0.0, 1.0] 1 2", "Err NotTall")),
    entry("qr_q", &["solve::qr::QrFactorization::extract_q"], "contracts/dense-blas3-qr-trsm-f32-v1.yaml", F32_AUDIT, ("def main : Result (Vec f32 ?) SolveError := qr_q [0.0, 1.0, 2.0, 3.0] 2 2", "Ok [0.0, 1.0, -1.0, 0.0]"), ("def main : Result (Vec f32 ?) SolveError := qr_q [0.0, 1.0, 2.0] 2 2", "Err WrongLength")),
    entry("qr_solve", &["solve::qr::QrFactorization::solve"], "contracts/dense-blas3-qr-trsm-f32-v1.yaml", F32_AUDIT, ("def main : Result (Vec f32 ?) SolveError := qr_solve [0.0, 1.0, 2.0, 3.0] 2 2 [2.0, 8.0]", "Ok [1.0, 2.0]"), ("def main : Result (Vec f32 ?) SolveError := qr_solve [0.0, 0.0, 0.0, 0.0] 2 2 [1.0, 1.0]", "Err (Singular 1)")),
    entry("trsm", &["solve::trsm::trsm"], "contracts/dense-blas3-qr-trsm-f32-v1.yaml", F32_AUDIT, ("def main : Result (Vec f32 ?) SolveError := trsm [2.0, 9.0, 3.0, 4.0] 2 2 Lower Stored [2.0, 4.0, 15.0, 22.0]", "Ok [1.0, 2.0, 3.0, 4.0]"), ("def main : Result (Vec f32 ?) SolveError := trsm [0.0, 0.0, 0.0, 0.0] 2 1 Upper Stored [1.0, 1.0]", "Err (Singular 1)")),
    entry("fft", &["fft::stockham::FftPlan::new", "fft::stockham::FftPlan::forward"], "contracts/fft-f32-v1.yaml", FFT_AUDIT, ("def main : Result (Vec f32 ?, Vec f32 ?) FftError := fft [1.0, 2.0, 3.0, 4.0] [0.0, 0.0, 0.0, 0.0]", "Ok ([10.0, -2.0, -2.0, -2.0], [0.0, 2.0, 0.0, -2.0])"), ("def main : Result (Vec f32 ?, Vec f32 ?) FftError := fft [1.0, 2.0, 3.0] [0.0, 0.0, 0.0]", "Err (NotPowerOfTwo 3)")),
    entry("ifft", &["fft::stockham::FftPlan::inverse"], "contracts/fft-f32-v1.yaml", FFT_AUDIT, ("def main : Result (Vec f32 ?, Vec f32 ?) FftError := ifft [10.0, -2.0, -2.0, -2.0] [0.0, 2.0, 0.0, -2.0]", "Ok ([1.0, 2.0, 3.0, 4.0], [0.0, 0.0, 0.0, 0.0])"), ("def main : Result (Vec f32 ?, Vec f32 ?) FftError := ifft [1.0] [1.0, 2.0]", "Err LengthMismatch")),
    entry("rfft", &["fft::stockham::fft_r2c", "fft::stockham::FftPlan::forward_r2c"], "contracts/fft-f32-v1.yaml", FFT_AUDIT, ("def main : Result (Vec f32 ?, Vec f32 ?) FftError := rfft [1.0, 2.0, 3.0, 4.0]", "Ok ([10.0, -2.0, -2.0], [0.0, 2.0, 0.0])"), ("def main : Result (Vec f32 ?, Vec f32 ?) FftError := rfft [1.0, 2.0, 3.0]", "Err (NotPowerOfTwo 3)")),
    entry("irfft", &["fft::stockham::fft_c2r", "fft::stockham::FftPlan::inverse_c2r"], "contracts/fft-f32-v1.yaml", FFT_AUDIT, ("def main : Result (Vec f32 ?) FftError := irfft [10.0, -2.0, -2.0] [0.0, 2.0, 0.0] 4", "Ok [1.0, 2.0, 3.0, 4.0]"), ("def main : Result (Vec f32 ?) FftError := irfft [10.0, -2.0, -2.0] [0.0, 2.0, 0.0] 8", "Err LengthMismatch")),
    entry("fft2", &["fft::stockham::fft_2d"], "contracts/fft-f32-v1.yaml", FFT_AUDIT, ("def main : Result (Vec f32 ?, Vec f32 ?) FftError := fft2 [1.0, 2.0, 3.0, 4.0] [0.0, 0.0, 0.0, 0.0] 2 2", "Ok ([10.0, -2.0, -4.0, 0.0], [0.0, 0.0, 0.0, 0.0])"), ("def main : Result (Vec f32 ?, Vec f32 ?) FftError := fft2 [1.0, 2.0, 3.0, 4.0] [0.0, 0.0, 0.0, 0.0] 2 4", "Err LengthMismatch")),
    entry("fft3", &["fft::fft3d::fft_3d"], "contracts/fft-f32-v1.yaml", FFT_AUDIT, ("def main : Result (Vec f32 ?, Vec f32 ?) FftError := fft3 [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0] [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0] 2 2 2", "Ok ([36.0, -4.0, -8.0, 0.0, -16.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0])"), ("def main : Result (Vec f32 ?, Vec f32 ?) FftError := fft3 [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0] [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0] 2 0 2", "Err NoSamples")),
    entry("ifft3", &["fft::fft3d::ifft_3d"], "contracts/fft-f32-v1.yaml", FFT_AUDIT, ("def main : Result (Vec f32 ?, Vec f32 ?) FftError := ifft3 [36.0, -4.0, -8.0, 0.0, -16.0, 0.0, 0.0, 0.0] [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0] 2 2 2", "Ok ([1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0], [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0])"), ("def main : Result (Vec f32 ?, Vec f32 ?) FftError := ifft3 [36.0, -4.0, -8.0, 0.0, -16.0, 0.0, 0.0, 0.0] [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0] 2 2 4", "Err LengthMismatch")),
    entry("fft_batched", &["fft::fft3d::fft_batched"], "contracts/fft-f32-v1.yaml", FFT_AUDIT, ("def main : Result (Vec f32 ?, Vec f32 ?) FftError := fft_batched [1.0, 2.0, 3.0, 4.0] [0.0, 0.0, 0.0, 0.0] 2 2 false", "Ok ([3.0, -1.0, 7.0, -1.0], [0.0, 0.0, 0.0, 0.0])"), ("def main : Result (Vec f32 ?, Vec f32 ?) FftError := fft_batched [1.0, 2.0, 3.0] [0.0, 0.0, 0.0] 3 1 false", "Err (NotPowerOfTwo 3)")),
    entry("dft", &["fft::bluestein::bluestein_fft"], "contracts/fft-f32-v1.yaml", FFT_AUDIT, ("def main : Result (Vec f32 ?, Vec f32 ?) FftError := dft [1.0, 2.0, 3.0, 4.0] [0.0, 0.0, 0.0, 0.0] false", "Ok ([10.0, -2.0, -2.0, -2.0], [0.0, 2.0, 0.0, -2.0])"), ("def main : Result (Vec f32 ?, Vec f32 ?) FftError := dft [1.0] [1.0, 2.0] false", "Err LengthMismatch")),
    entry("philox", &["rand::philox::Philox4x32::generate_at"], "contracts/rand-counter-v1.yaml", RAND_AUDIT, ("def main : Option (Vec Nat 4) := philox [0, 0] [0, 0, 0, 0]", "Some [1713891541, 3781805453, 3159862348, 2600524760]"), ("def main : Option (Vec Nat 4) := philox [4294967296, 0] [0, 0, 0, 0]", "None")),
    entry("threefry", &["rand::threefry::Threefry4x64::generate_at"], "contracts/rand-counter-v1.yaml", RAND_AUDIT, ("def main : Vec Nat 4 := threefry [0, 0, 0, 0] [0, 0, 0, 0]", "[657963966844654903, 6166588228550287621, 5463532747209585884, 17161507908560806923]"), ("def main : Vec Nat 4 := threefry [0, 0, 0] [0, 0, 0, 0]", "refused: 1:34: expected Vec Nat 4, found Vec Nat 3")),
    entry("threefry_f64", &["rand::threefry::Threefry4x64::generate_at"], "contracts/rand-counter-v1.yaml", RAND_AUDIT, ("def main : Vec f64 4 := threefry_f64 [0, 0, 0, 0] [0, 0, 0, 0]", "[0.03566829811350769, 0.334291417710888, 0.2961787036985164, 0.9303272078794396]"), ("def main : Vec f64 4 := threefry_f64 [0, 0, 0] [0, 0, 0, 0]", "refused: 1:38: expected Vec Nat 4, found Vec Nat 3")),
    entry("tensor", &["tensor::tensor::Tensor::new"], "contracts/tensor-einsum-f32-v1.yaml", TENSOR_AUDIT, ("def main : Result (Vec f32 ?) TensorError := tensor [2, 2] [1.0, 2.0, 3.0, 4.0]", "Ok [1.0, 2.0, 3.0, 4.0]"), ("def main : Result (Vec f32 ?) TensorError := tensor [2, 3] [1.0, 2.0, 3.0, 4.0]", "Err DataLength")),
    entry("reshape", &["tensor::tensor::Tensor::reshape"], "contracts/tensor-einsum-f32-v1.yaml", TENSOR_AUDIT, ("def main : Result (Vec f32 ?) TensorError := reshape [2, 2] [1.0, 2.0, 3.0, 4.0] [4]", "Ok [1.0, 2.0, 3.0, 4.0]"), ("def main : Result (Vec f32 ?) TensorError := reshape [2, 2] [1.0, 2.0, 3.0, 4.0] [3]", "Err ShapeMismatch")),
    entry("einsum", &["tensor::einsum::einsum", "tensor::einsum::einsum_shape"], "contracts/tensor-einsum-f32-v1.yaml", TENSOR_AUDIT, ("def main : Result (Vec Nat ?, Vec f32 ?) TensorError := einsum \"ij,jk->ki\" [2, 2] [1.0, 2.0, 3.0, 4.0] [2, 2] [5.0, 6.0, 7.0, 8.0]", "Ok ([2, 2], [19.0, 43.0, 22.0, 50.0])"), ("def main : Result (Vec Nat ?, Vec f32 ?) TensorError := einsum \"ij,jk->iz\" [2, 2] [1.0, 2.0, 3.0, 4.0] [2, 2] [5.0, 6.0, 7.0, 8.0]", "Err BadSubscript")),
    entry("matmul", &["tensor::einsum::matmul"], "contracts/tensor-einsum-f32-v1.yaml", TENSOR_AUDIT, ("def main : Result (Vec Nat ?, Vec f32 ?) TensorError := matmul [2, 2] [1.0, 2.0, 3.0, 4.0] [2, 2] [5.0, 6.0, 7.0, 8.0]", "Ok ([2, 2], [19.0, 22.0, 43.0, 50.0])"), ("def main : Result (Vec Nat ?, Vec f32 ?) TensorError := matmul [2, 2] [1.0, 2.0, 3.0, 4.0] [1, 4] [5.0, 6.0, 7.0, 8.0]", "Err SizeMismatch")),
    entry("batch_matmul", &["tensor::einsum::batch_matmul"], "contracts/tensor-einsum-f32-v1.yaml", TENSOR_AUDIT, ("def main : Result (Vec Nat ?, Vec f32 ?) TensorError := batch_matmul [1, 2, 2] [1.0, 2.0, 3.0, 4.0] [1, 2, 2] [5.0, 6.0, 7.0, 8.0]", "Ok ([1, 2, 2], [19.0, 22.0, 43.0, 50.0])"), ("def main : Result (Vec Nat ?, Vec f32 ?) TensorError := batch_matmul [2, 2] [1.0, 2.0, 3.0, 4.0] [2, 2] [5.0, 6.0, 7.0, 8.0]", "Err BadSubscript")),
    entry("outer", &["tensor::einsum::outer"], "contracts/tensor-einsum-f32-v1.yaml", TENSOR_AUDIT, ("def main : Result (Vec Nat ?, Vec f32 ?) TensorError := outer [2] [1.0, 2.0] [3] [3.0, 4.0, 5.0]", "Ok ([2, 3], [3.0, 4.0, 5.0, 6.0, 8.0, 10.0])"), ("def main : Result (Vec Nat ?, Vec f32 ?) TensorError := outer [2] [1.0, 2.0] [1, 3] [3.0, 4.0, 5.0]", "Err BadSubscript")),
    entry("trace", &["tensor::einsum::trace"], "contracts/tensor-einsum-f32-v1.yaml", TENSOR_AUDIT, ("def main : Result f32 TensorError := trace [2, 2] [1.0, 2.0, 3.0, 4.0]", "Ok 5.0"), ("def main : Result f32 TensorError := trace [1, 4] [1.0, 2.0, 3.0, 4.0]", "Err BadSubscript")),
    entry("csr", &["sparse::csr::CsrMatrix::new", "sparse::validate::validate_csr_invariants"], "contracts/sparse-csr-f32-v1.yaml", SPARSE_AUDIT, ("def main : Result Nat SparseError := csr 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0]", "Ok 3"), ("def main : Result Nat SparseError := csr 2 3 [0, 3, 2] [0, 2, 1] [1.0, 2.0, 3.0]", "Err BadOffsets")),
    entry("sparse_identity", &["sparse::csr::CsrMatrix::identity"], "contracts/sparse-csr-f32-v1.yaml", SPARSE_AUDIT, ("def main : Result (Vec Nat ?, Vec Nat ?, Vec f32 ?) SparseError := sparse_identity 2", "Ok ([0, 1, 2], [0, 1], [1.0, 1.0])"), ("def main : Result (Vec Nat ?, Vec Nat ?, Vec f32 ?) SparseError := sparse_identity 4294967296", "Err PastU32")),
    entry("sparse_dense", &["sparse::csr::CsrMatrix::to_dense"], "contracts/sparse-csr-f32-v1.yaml", SPARSE_AUDIT, ("def main : Result (Vec f32 ?) SparseError := sparse_dense 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0]", "Ok [1.0, 0.0, 2.0, 0.0, 3.0, 0.0]"), ("def main : Result (Vec f32 ?) SparseError := sparse_dense 2 3 [0, 2, 3] [0, 3, 1] [1.0, 2.0, 3.0]", "Err BadColumns")),
    entry("spmm", &["sparse::ops::SparseOps::spmm"], "contracts/sparse-csr-f32-v1.yaml", SPARSE_AUDIT, ("def main : Result (Vec f32 ?) SparseError := spmm 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] [1.0, 2.0, 3.0, 4.0, 5.0, 6.0] 2", "Ok [11.0, 14.0, 9.0, 12.0]"), ("def main : Result (Vec f32 ?) SparseError := spmm 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] [1.0, 2.0, 3.0, 4.0, 5.0, 6.0] 3", "Err ProductShape")),
    entry("spgemm", &["sparse::spgemm::spgemm"], "contracts/sparse-csr-f32-v1.yaml", SPARSE_AUDIT, ("def main : Result (Vec Nat ?, Vec Nat ?, Vec f32 ?) SparseError := spgemm 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] 3 3 [0, 1, 2, 3] [0, 1, 2] [1.0, 1.0, 1.0]", "Ok ([0, 2, 3], [0, 2, 1], [1.0, 2.0, 3.0])"), ("def main : Result (Vec Nat ?, Vec Nat ?, Vec f32 ?) SparseError := spgemm 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0]", "Err ProductShape")),
    entry("masked", &["sparse::masked::MaskedCsrMatrix::new"], "contracts/sparse-csr-f32-v1.yaml", SPARSE_AUDIT, ("def main : Result Nat SparseError := masked 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] [0, 1, 2] [1, 0]", "Ok 2"), ("def main : Result Nat SparseError := masked 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] [0, 1, 1] [0]", "Err BadMask")),
    entry("observed_counts", &["sparse::masked::MaskedCsrMatrix::column_observed_counts"], "contracts/sparse-csr-f32-v1.yaml", SPARSE_AUDIT, ("def main : Result (Vec Nat ?) SparseError := observed_counts 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] [0, 1, 2] [1, 0]", "Ok [1, 1, 2]"), ("def main : Result (Vec Nat ?) SparseError := observed_counts 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] [0, 1, 1] [0]", "Err BadMask")),
    entry("filter_columns", &["sparse::masked::MaskedCsrMatrix::filter_columns"], "contracts/sparse-csr-f32-v1.yaml", SPARSE_AUDIT, ("def main : Result (Vec Nat ?, Vec Nat ?, Vec Nat ?, Vec f32 ?, Vec Nat ?, Vec Nat ?) SparseError := filter_columns 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] [0, 1, 2] [1, 0] 1", "Ok ([0, 1, 2], [0, 2, 3], [0, 2, 1], [1.0, 2.0, 3.0], [0, 1, 2], [1, 0])"), ("def main : Result (Vec Nat ?, Vec Nat ?, Vec Nat ?, Vec f32 ?, Vec Nat ?, Vec Nat ?) SparseError := filter_columns 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] [0, 1, 1] [0] 1", "Err BadMask")),
    entry("column_means", &["sparse::masked::MaskedCsrMatrix::column_means"], "contracts/sparse-csr-f32-v1.yaml", SPARSE_AUDIT, ("def main : Result (Vec f64 ?) SparseError := column_means 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] [0, 1, 2] [1, 0]", "Ok [1.0, 3.0, 1.0]"), ("def main : Result (Vec f64 ?) SparseError := column_means 1 2 [0, 1] [0] [5.0] [0, 1] [1]", "Err (ColumnMissing 1)")),
    entry("sparse_column_means", &["sparse::masked::MaskedCsrMatrix::unmasked"], "contracts/sparse-csr-f32-v1.yaml", SPARSE_AUDIT, ("def main : Result (Vec f64 ?) SparseError := sparse_column_means 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0]", "Ok [0.5, 1.5, 1.0]"), ("def main : Result (Vec f64 ?) SparseError := sparse_column_means 2 3 [1, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0]", "Err BadOffsets")),
    entry("knn_graph", &["sparse::knn::knn_graph"], "contracts/sparse-csr-f32-v1.yaml", SPARSE_AUDIT, ("def main : Result (Vec Nat ?, Vec Nat ?, Vec f32 ?) KnnError := knn_graph [0.0, 1.0, 3.0, 7.0] 4 1 1", "Ok ([0, 1, 2, 3, 4], [1, 0, 1, 2], [1.0, 1.0, 4.0, 16.0])"), ("def main : Result (Vec Nat ?, Vec Nat ?, Vec f32 ?) KnnError := knn_graph [0.0, 1.0, 3.0, 7.0] 4 1 4", "Err BadK")),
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
    ("wrapping_add", "Nat -> Nat -> Nat", false),
    ("wrapping_sub", "Nat -> Nat -> Nat", false),
    ("wrapping_mul", "Nat -> Nat -> Nat", false),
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
    ("fma_f32", "f32 -> f32 -> f32 -> f32", false),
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
    ("env_var", "Str -> Result Str IoError", false),
    ("args", "() -> Result (Vec Str ?) IoError", false),
    ("read_stdin", "() -> Result Str IoError", false),
    ("read_tty_secret", "Str -> Result (secret Str) IoError", false),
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
    ("append_file", "Str -> Str -> Result Nat IoError", false),
    ("remove_file", "Str -> Result () IoError", false),
    ("path_exists", "Str -> Result Bool IoError", false),
    ("is_file", "Str -> Result Bool IoError", false),
    ("is_dir", "Str -> Result Bool IoError", false),
    ("list_dir", "Str -> Result (Vec Str ?) IoError", false),
    ("mkdir_p", "Str -> Result () IoError", false),
    ("cwd", "() -> Result Str IoError", false),
    ("realpath", "Str -> Result Str IoError", false),
    ("mktemp_dir", "Str -> Result Str IoError", false),
    ("remove_temp_dir", "Str -> Result () IoError", false),
    ("file_size", "Str -> Result Nat IoError", false),
    ("is_symlink", "Str -> Result Bool IoError", false),
    ("is_executable", "Str -> Result Bool IoError", false),
    ("chmod_mode", "Str -> Nat -> Result () IoError", false),
    ("copy_file", "Str -> Str -> Result Nat IoError", false),
    ("rename_file", "Str -> Str -> Result () IoError", false),
    ("walk_dir", "Str -> Result (Vec Str ?) IoError", false),
    ("exit", "Int -> Result () IoError", false),
    ("print", "Str -> Result Nat IoError", false),
    ("eprint", "Str -> Result Nat IoError", false),
    (
        "exec",
        "Str -> Vec Str ? -> Result (Int, Str, Str) IoError",
        false,
    ),
    ("exec_ok", "Str -> Vec Str ? -> Result Str IoError", false),
    (
        "pipe",
        "Str -> Vec Str ? -> Str -> Vec Str ? -> Result (Int, Str, Str) IoError",
        false,
    ),
    (
        "exec_timeout",
        "Nat -> Str -> Vec Str ? -> Result (Int, Str, Str) IoError",
        false,
    ),
    (
        "exec_with",
        "Str -> Vec Str ? -> Str -> Vec (Str, Str) ? -> Str -> Result (Int, Str, Str) IoError",
        false,
    ),
    (
        "exec_with_secrets",
        "Str -> Vec Str ? -> Str -> Vec (Str, Str) ? -> Vec (Str, secret Str) ? -> Str -> Result (Int, Str, Str) IoError",
        true,
    ),
    ("json_get", "Str -> Str -> Result Str IoError", false),
    ("str_split", "Str -> Str -> Vec Str ?", false),
    ("str_lines", "Str -> Vec Str ?", false),
    ("str_join", "Str -> Vec Str ? -> Str", false),
    ("str_trim", "Str -> Str", false),
    ("str_contains", "Str -> Str -> Bool", false),
    ("str_starts_with", "Str -> Str -> Bool", false),
    ("str_ends_with", "Str -> Str -> Bool", false),
    ("str_replace", "Str -> Str -> Str -> Str", false),
    ("str_slice", "Str -> Nat -> Nat -> Str", false),
    ("parse_int", "Str -> Result Int IoError", false),
    ("int_to_str", "Int -> Str", false),
    ("nat_to_str", "Nat -> Str", false),
    ("path_join", "Str -> Str -> Str", false),
    ("path_dirname", "Str -> Str", false),
    ("path_basename", "Str -> Str", false),
    ("path_ext", "Str -> Str", false),
    ("str_match_glob", "Str -> Str -> Bool", false),
    ("now_epoch_ms", "() -> Result Nat IoError", false),
    ("now_utc_iso", "() -> Result Str IoError", false),
    ("now_monotonic_ms", "() -> Result Nat IoError", false),
    ("sleep_ms", "Nat -> Result () IoError", false),
    ("sha256_str", "Str -> Str", false),
    ("sha256_file", "Str -> Result Str IoError", false),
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
/// `exec_with_secrets` forwards explicit `(name, secret Str)` pairs
/// into an authorized child process's environment (after scrubbing
/// inherited secret-named variables) and returns the child's exit
/// status and stdout/stderr.
pub(crate) const RELEASES: [&str; 3] = [
    "secret.matches",
    "declassify.authorization",
    "exec_with_secrets",
];

/// The effects of a built-in. Every one not named here is `pure`.
pub(crate) fn effects(name: &str) -> Effects {
    match name {
        "tool" | "declassify.authorization" => Effects::MCP,
        "read_file" | "secret_file" | "secret_env" | "env_var" | "args" | "read_stdin"
        | "read_tty_secret" | "write_file" | "append_file" | "remove_file" | "path_exists"
        | "is_file" | "is_dir" | "list_dir" | "mkdir_p" | "cwd" | "realpath" | "mktemp_dir"
        | "remove_temp_dir" | "file_size" | "is_symlink" | "is_executable" | "chmod_mode"
        | "copy_file" | "rename_file" | "walk_dir" | "now_epoch_ms" | "now_utc_iso"
        | "now_monotonic_ms" | "sleep_ms" | "sha256_file" | "exit" | "print" | "eprint" => {
            Effects::IO
        }
        "exec" | "exec_ok" | "pipe" | "exec_timeout" | "exec_with" | "exec_with_secrets" => {
            Effects::EXEC
        }
        _ => Effects::PURE,
    }
}

/// The built-in functions of a program. The type of one is read when the
/// program first names it, so a start costs nothing for the others.
pub(crate) struct Prims {
    all: HashMap<&'static str, (&'static str, OnceCell<Scheme>)>,
}

impl Prims {
    pub(crate) fn new() -> Prims {
        let all = PRIMS
            .iter()
            .map(|(n, text, _)| (*n, (*text, OnceCell::new())));
        Prims { all: all.collect() }
    }

    pub(crate) fn has(&self, name: &str) -> bool {
        self.all.contains_key(name)
    }

    /// The type of the built-in with this name, if there is one.
    pub(crate) fn get(
        &self,
        name: &str,
        arity: &Map<String, usize>,
    ) -> Result<Option<&Scheme>, Error> {
        let Some((text, read)) = self.all.get(name) else {
            return Ok(None);
        };
        if let Some(scheme) = read.get() {
            return Ok(Some(scheme));
        }
        let scheme = scheme_of(text, arity)?;
        Ok(Some(read.get_or_init(|| scheme)))
    }

    /// How many of the types have been read.
    #[cfg(test)]
    pub(crate) fn read(&self) -> usize {
        self.all.values().filter(|(_, s)| s.get().is_some()).count()
    }
}

/// Reads the type of a built-in function.
pub(crate) fn scheme_of(text: &str, arity: &Map<String, usize>) -> Result<Scheme, Error> {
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

    fn arity() -> Map<String, usize> {
        Map::from_iter([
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
        let (all, arity) = (Prims::new(), arity());
        assert_eq!(all.all.len(), PRIMS.len());
        assert_eq!(all.read(), 0);
        assert!(!all.has("no such name") && all.get("no such name", &arity).unwrap().is_none());
        for (n, (name, text, _)) in PRIMS.iter().enumerate() {
            assert!(all.has(name));
            let s = all.get(name, &arity).unwrap().unwrap();
            // It alone was read, and is not read again.
            assert_eq!(all.read(), n + 1);
            assert!(std::ptr::eq(s, all.get(name, &arity).unwrap().unwrap()));
            let shown = crate::types::Ty::Fn(s.params.clone(), Box::new(s.ret.clone()));
            assert_eq!(&shown.to_string(), text, "{name}");
        }
        let map = all.get("map", &arity).unwrap().unwrap();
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
            // (`tests/suite/mcp_client.rs` plants one, plain and inside a type).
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
        let mut manifest = include_str!("../Cargo.toml").to_string();
        if crate::tests::in_package() {
            // There a dependency is a table of its own.
            manifest = manifest.replace("[dev-dependencies.", "");
            manifest = manifest.replace("]\nversion = ", " = ");
        }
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
        // What the tests resolve: `ruchy`, and those five at that
        // release from the registry. A dependency written any other
        // way in the manifest shows here.
        let lock = include_str!("../Cargo.lock");
        let packages: Vec<&str> = lock.split("[[package]]\n").skip(1).collect();
        let registry = "source = \"registry+https://github.com/rust-lang/crates.io-index\"\n";
        let release = format!("version = \"{APRENDER_VERSION}\"\n");
        let ours = |p: &&&str| p.starts_with("name = \"aprender-");
        let is_cot = |p: &&&str| p.starts_with("name = \"ruchy-cot\"\n");
        let is_embed = |p: &&&str| p.starts_with("name = \"ruchy-embed\"\n");
        let is_grammar = |p: &&&str| p.starts_with("name = \"ruchy-grammar-oracle\"\n");
        let is_kernels = |p: &&&str| p.starts_with("name = \"ruchy-kernels\"\n");
        let is_lambda_abi = |p: &&&str| p.starts_with("name = \"ruchy-lambda-abi\"\n");
        let is_lean_bundle = |p: &&&str| p.starts_with("name = \"ruchy-lean-bundle\"\n");
        let is_lower = |p: &&&str| p.starts_with("name = \"ruchy-lower\"\n");
        let is_oracle = |p: &&&str| p.starts_with("name = \"ruchy-oracle\"\n");
        let is_prof = |p: &&&str| p.starts_with("name = \"ruchy-prof\"\n");
        let is_quant = |p: &&&str| p.starts_with("name = \"ruchy-quant\"\n");
        let is_replace_audit = |p: &&&str| p.starts_with("name = \"ruchy-replace-audit\"\n");
        let is_sealed_bench = |p: &&&str| p.starts_with("name = \"ruchy-sealed-bench\"\n");
        let is_self_check = |p: &&&str| p.starts_with("name = \"ruchy-self-check\"\n");
        let is_session = |p: &&&str| p.starts_with("name = \"ruchy-session\"\n");
        assert_eq!(packages.iter().filter(ours).count(), 5);
        let cot_count = packages.iter().filter(is_cot).count();
        let embed_count = packages.iter().filter(is_embed).count();
        let grammar_count = packages.iter().filter(is_grammar).count();
        let kernels_count = packages.iter().filter(is_kernels).count();
        let lambda_abi_count = packages.iter().filter(is_lambda_abi).count();
        let lean_bundle_count = packages.iter().filter(is_lean_bundle).count();
        let lower_count = packages.iter().filter(is_lower).count();
        let oracle_count = packages.iter().filter(is_oracle).count();
        let prof_count = packages.iter().filter(is_prof).count();
        let quant_count = packages.iter().filter(is_quant).count();
        let replace_audit_count = packages.iter().filter(is_replace_audit).count();
        let sealed_bench_count = packages.iter().filter(is_sealed_bench).count();
        let self_check_count = packages.iter().filter(is_self_check).count();
        let session_count = packages.iter().filter(is_session).count();
        assert!(cot_count <= 1);
        assert!(embed_count <= 1);
        assert!(grammar_count <= 1);
        assert!(kernels_count <= 1);
        assert!(lambda_abi_count <= 1);
        assert!(lean_bundle_count <= 1);
        assert!(lower_count <= 1);
        assert!(oracle_count <= 1);
        assert!(prof_count <= 1);
        assert!(quant_count <= 1);
        assert!(replace_audit_count <= 1);
        assert!(sealed_bench_count <= 1);
        assert!(self_check_count <= 1);
        assert!(session_count <= 1);
        assert_eq!(
            packages.len(),
            6 + cot_count
                + embed_count
                + grammar_count
                + kernels_count
                + lambda_abi_count
                + lean_bundle_count
                + lower_count
                + oracle_count
                + prof_count
                + quant_count
                + replace_audit_count
                + sealed_bench_count
                + self_check_count
                + session_count
        );
        for p in packages.iter().filter(|p| {
            is_cot(p)
                || is_embed(p)
                || is_grammar(p)
                || is_kernels(p)
                || is_lambda_abi(p)
                || is_lean_bundle(p)
                || is_lower(p)
                || is_oracle(p)
                || is_prof(p)
                || is_quant(p)
                || is_replace_audit(p)
                || is_sealed_bench(p)
                || is_self_check(p)
                || is_session(p)
        }) {
            assert!(
                !p.contains("source = \"") && !p.contains("dependencies = ["),
                "{p}"
            );
        }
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
        // A built-in is recorded exactly when the code that runs the
        // kernels of aprender runs it.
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
