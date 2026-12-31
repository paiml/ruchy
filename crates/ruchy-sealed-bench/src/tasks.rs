//! Fresh unseen 5-target sealed benchmark tasks (5 tasks per target = 25 total).

use crate::contamination::is_invisible;
use crate::error::BenchError;
use std::collections::{BTreeMap, BTreeSet};

/// Expected number of tasks per target in the canonical balanced suite.
pub const TASKS_PER_TARGET: usize = 5;
/// Maximum prompt byte length accepted by `validate_suite`.
pub const MAX_PROMPT_BYTES: usize = 8192;
/// Maximum test vectors per task accepted by `validate_suite`.
pub const MAX_VECTORS_PER_TASK: usize = 64;

/// Compilation/verification target evaluated by the sealed benchmark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TargetKind {
    /// Safe Rust backend.
    Rust,
    /// PTX GPU kernel backend.
    Ptx,
    /// Verified assembly backend.
    Asm,
    /// Rattle bounded-memory kernel backend.
    Rattle,
    /// Lean 4 theorem-proving obligation backend.
    Lean,
}

impl TargetKind {
    /// All five canonical targets in deterministic display order.
    pub const ALL: [Self; 5] = [Self::Rust, Self::Ptx, Self::Asm, Self::Rattle, Self::Lean];

    /// Canonical lowercase tag string.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::Ptx => "ptx",
            Self::Asm => "asm",
            Self::Rattle => "rattle",
            Self::Lean => "lean",
        }
    }
}

/// Expected output specification for a deterministic test vector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VectorSpec {
    /// Exact 64-bit signed integer result.
    Int(i64),
    /// Bit-exact IEEE-754 `f64` representation (`f64::to_bits()`).
    F64Bits(u64),
}

/// Deterministic input/expected-output test vector for a sealed task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestVector {
    /// Ordered integer inputs (or encoded parameters).
    pub inputs: Vec<i64>,
    /// Exact expected output.
    pub expected: VectorSpec,
}

/// One sealed benchmark task targeting a specific Ruchy backend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SealedTask {
    /// Unique lowercase ASCII slug identifier.
    pub id: String,
    /// Target backend.
    pub target: TargetKind,
    /// Short human-readable title.
    pub title: String,
    /// Self-contained specification prompt.
    pub prompt: String,
    /// Expected Ruchy/target contract signature.
    pub contract_signature: String,
    /// Deterministic test vectors.
    pub vectors: Vec<TestVector>,
    /// Expected exported symbol or Lean theorem name.
    pub expected_theorem_or_symbol: String,
}

fn task(
    id: &str,
    target: TargetKind,
    title: &str,
    prompt: &str,
    sig: &str,
    vectors: Vec<TestVector>,
    symbol: &str,
) -> SealedTask {
    SealedTask {
        id: id.to_string(),
        target,
        title: title.to_string(),
        prompt: prompt.to_string(),
        contract_signature: sig.to_string(),
        vectors,
        expected_theorem_or_symbol: symbol.to_string(),
    }
}

fn iv(inputs: &[i64], expected: i64) -> TestVector {
    TestVector {
        inputs: inputs.to_vec(),
        expected: VectorSpec::Int(expected),
    }
}

fn fv(inputs: &[i64], expected: f64) -> TestVector {
    TestVector {
        inputs: inputs.to_vec(),
        expected: VectorSpec::F64Bits(expected.to_bits()),
    }
}

/// Construct the canonical 25-task fresh unseen sealed benchmark suite (5 per target).
pub fn fresh_sealed_suite() -> Vec<SealedTask> {
    let mut out = Vec::with_capacity(25);
    out.extend(rust_tasks());
    out.extend(ptx_tasks());
    out.extend(asm_tasks());
    out.extend(rattle_tasks());
    out.extend(lean_tasks());
    out
}

fn rust_tasks() -> Vec<SealedTask> {
    vec![
        task(
            "rust-01-gray-decode",
            TargetKind::Rust,
            "Iterative Gray Code Decoder",
            "Write a pure Ruchy function decoding a non-negative Gray-coded integer into binary using bounded shift-xor iterations.",
            "def gray_decode (g : Nat) : Nat",
            vec![iv(&[0], 0), iv(&[3], 2), iv(&[6], 4), iv(&[15], 10)],
            "gray_decode",
        ),
        task(
            "rust-02-clamped-ema",
            TargetKind::Rust,
            "Clamped Exponential Moving Average",
            "Compute an integer EMA initialized at xs[0] with step acc = clamp((acc + x) / 2, lo, hi) over xs[1..].",
            "def clamped_ema (xs : Vec Int n) (lo : Int) (hi : Int) : Int",
            vec![iv(&[10, 20, 30], 22), iv(&[-50, 50, 0], 0)],
            "clamped_ema",
        ),
        task(
            "rust-03-horner-chebyshev",
            TargetKind::Rust,
            "Clenshaw Chebyshev Evaluator",
            "Evaluate a degree-4 Chebyshev polynomial via Clenshaw recurrence using deterministic f64 arithmetic.",
            "def clenshaw4 (x : f64) (c : Vec f64 5) : f64",
            vec![fv(&[0], 1.0), fv(&[1], 5.0)],
            "clenshaw4",
        ),
        task(
            "rust-04-run-length-count",
            TargetKind::Rust,
            "Adjacent Run Counter",
            "Return the number of maximal contiguous constant runs in an integer sequence, returning 0 for empty input.",
            "def count_runs (xs : Vec Int n) : Nat",
            vec![iv(&[], 0), iv(&[5, 5, 5], 1), iv(&[1, 1, 2, 3, 3, 1], 4)],
            "count_runs",
        ),
        task(
            "rust-05-kahan-dot",
            TargetKind::Rust,
            "Compensated Kahan Dot Product",
            "Compute a compensated summation dot product of two equal-length f64 vectors preserving deterministic rounding.",
            "def kahan_dot (a : Vec f64 n) (b : Vec f64 n) : f64",
            vec![fv(&[1, 2, 3], 14.0), fv(&[0, 0], 0.0)],
            "kahan_dot",
        ),
    ]
}

fn ptx_tasks() -> Vec<SealedTask> {
    vec![
        task(
            "ptx-01-silu-scale",
            TargetKind::Ptx,
            "Fused Scaled SiLU Elementwise Kernel",
            "Emit a PTX kernel computing scale * x / (1 + exp(-x)) per thread index with boundary guard tid < n.",
            "def silu_scale_ptx (x : Vec f32 n) (scale : f32) (i : Nat) : f32",
            vec![fv(&[0], 0.0), fv(&[1], 0.731_058_597_564_697_3)],
            "silu_scale_ptx",
        ),
        task(
            "ptx-02-warp-max-abs",
            TargetKind::Ptx,
            "Block-Strided Max-Abs Reduction Kernel",
            "Emit a PTX reduction kernel computing max_i |x[i]| across a 1D f32 buffer using warp-level butterfly shuffles.",
            "def warp_max_abs_ptx (x : Vec f32 n) : f32",
            vec![fv(&[-7, 3, 4], 7.0), fv(&[0], 0.0)],
            "warp_max_abs_ptx",
        ),
        task(
            "ptx-03-affine-clip",
            TargetKind::Ptx,
            "Fused Affine Transform with Symmetric Clip",
            "Emit a PTX kernel computing clamp(fma(a[i], alpha, beta), -bound, bound) with zero divergent branches.",
            "def affine_clip_ptx (a : Vec f32 n) (alpha : f32) (beta : f32) (bound : f32) (i : Nat) : f32",
            vec![fv(&[2, 3, 1, 5], 5.0), fv(&[1, 2, 0, 5], 2.0)],
            "affine_clip_ptx",
        ),
        task(
            "ptx-04-rms-inv-norm",
            TargetKind::Ptx,
            "Row-Wise Inverse RMS Scale Kernel",
            "Emit a PTX kernel computing 1 / sqrt(mean(x^2) + eps) for row-normalized transformer activations.",
            "def rms_inv_norm_ptx (x : Vec f32 n) (eps : f32) : f32",
            vec![fv(&[3, 4], 0.282_842_712_474_619)],
            "rms_inv_norm_ptx",
        ),
        task(
            "ptx-05-hist-bin-clamp",
            TargetKind::Ptx,
            "Quantized Histogram Bin Index Kernel",
            "Emit a PTX kernel mapping normalized samples into [0, bins - 1] integer histogram indices without out-of-range writes.",
            "def hist_bin_ptx (x : Vec f32 n) (bins : Nat) (i : Nat) : Nat",
            vec![iv(&[0, 16], 0), iv(&[1, 16], 15)],
            "hist_bin_ptx",
        ),
    ]
}

fn asm_tasks() -> Vec<SealedTask> {
    vec![
        task(
            "asm-01-popcount-u64",
            TargetKind::Asm,
            "Verified 64-Bit Population Count",
            "Implement branchless u64 popcount matching the interpreter specification across all 64 bit positions.",
            "def popcount_u64 (x : Nat) : Nat",
            vec![iv(&[0], 0), iv(&[255], 8), iv(&[0x5555_5555], 16)],
            "popcount_u64",
        ),
        task(
            "asm-02-byte-xor-fold",
            TargetKind::Asm,
            "SIMD-Friendly Byte XOR Checksum",
            "Compute the XOR fold over all bytes of a slice with a verified scalar tail for arbitrary lengths.",
            "def xor_fold_bytes (buf : Vec u8 n) : u64",
            vec![iv(&[], 0), iv(&[1, 2, 3], 0), iv(&[0xaa, 0x55], 0xff)],
            "xor_fold_bytes",
        ),
        task(
            "asm-03-find-first-diff",
            TargetKind::Asm,
            "First Differing Index Search",
            "Return the smallest index where two equal-length byte slices differ, or n if all bytes match.",
            "def first_diff (a : Vec u8 n) (b : Vec u8 n) : Nat",
            vec![iv(&[1, 2, 3, 1, 2, 3], 3), iv(&[1, 2, 3, 1, 9, 3], 1)],
            "first_diff",
        ),
        task(
            "asm-04-ascii-digit-span",
            TargetKind::Asm,
            "Leading ASCII Digit Prefix Length",
            "Count the length of the longest leading prefix of ASCII digits 0..=9 in a byte slice.",
            "def digit_prefix_len (buf : Vec u8 n) : Nat",
            vec![iv(&[48, 57, 65], 2), iv(&[65, 48], 0)],
            "digit_prefix_len",
        ),
        task(
            "asm-05-saturating-sub-sum",
            TargetKind::Asm,
            "Saturating Positive Difference Sum",
            "Sum max(a[i] - b[i], 0) over equal-length unsigned slices without wraparound.",
            "def sat_sub_sum (a : Vec u8 n) (b : Vec u8 n) : u64",
            vec![iv(&[10, 5, 3, 8], 7), iv(&[2, 2, 5, 5], 0)],
            "sat_sub_sum",
        ),
    ]
}

fn rattle_tasks() -> Vec<SealedTask> {
    vec![
        task(
            "rattle-01-ring-push-sum",
            TargetKind::Rattle,
            "Fixed-Capacity Ring Buffer Window Sum",
            "Maintain a bounded ring buffer of capacity 8 with zero heap growth and return the active window sum.",
            "def ring_window_sum (xs : Vec Int n) : Int",
            vec![iv(&[1, 2, 3, 4], 10), iv(&[1, 1, 1, 1, 1, 1, 1, 1, 9], 16)],
            "ring_window_sum",
        ),
        task(
            "rattle-02-stencil-1d",
            TargetKind::Rattle,
            "Three-Point Bounded 1D Stencil",
            "Compute an out-of-place 3-point stencil (left + 2*mid + right) / 4 with clamped boundary indexing.",
            "def stencil_1d_sum (xs : Vec Int n) : Int",
            vec![iv(&[4, 4, 4, 4], 16), iv(&[0, 8, 0], 8)],
            "stencil_1d_sum",
        ),
        task(
            "rattle-03-prefix-max-gap",
            TargetKind::Rattle,
            "Bounded Prefix-Max Drawdown",
            "Compute the maximum drawdown max_{j >= i}(xs[i] - xs[j]) in one bounded O(1)-space pass.",
            "def max_drawdown (xs : Vec Int n) : Int",
            vec![iv(&[10, 4, 12, 3, 9], 9), iv(&[1, 2, 3], 0)],
            "max_drawdown",
        ),
        task(
            "rattle-04-median3-filter",
            TargetKind::Rattle,
            "In-Bounds Median-of-Three Filter",
            "Apply a 3-element median filter over a fixed-bounds slice and return the sum of interior 3-element medians.",
            "def median3_checksum (xs : Vec Int n) : Int",
            vec![iv(&[1, 100, 2, 3, 50], 8), iv(&[7, 7, 7], 7)],
            "median3_checksum",
        ),
        task(
            "rattle-05-bitpack-4bit",
            TargetKind::Rattle,
            "Nibble Bit-Packing Checksum",
            "Pack pairs of 4-bit clamped values into bytes in bounded scratch memory and return their sum.",
            "def nibble_pack_sum (xs : Vec Nat n) : Nat",
            vec![iv(&[1, 2, 3, 4], 70), iv(&[0, 0], 0)],
            "nibble_pack_sum",
        ),
    ]
}

fn lean_tasks() -> Vec<SealedTask> {
    vec![
        task(
            "lean-01-clamp-bounds",
            TargetKind::Lean,
            "Clamp Interval Soundness Theorem",
            "Prove in Lean 4 that for all lo <= hi and x, lo <= clamp x lo hi and clamp x lo hi <= hi.",
            "theorem clamp_in_bounds (x lo hi : Int) (h : lo <= hi) : lo <= clamp x lo hi ∧ clamp x lo hi <= hi",
            vec![iv(&[5, 0, 10], 5), iv(&[-3, 0, 10], 0), iv(&[99, 0, 10], 10)],
            "clamp_in_bounds",
        ),
        task(
            "lean-02-xor-involution",
            TargetKind::Lean,
            "Bitwise XOR Self-Inverse Theorem",
            "Prove in Lean 4 that for all 64-bit natural words x and k, (x ^^^ k) ^^^ k = x.",
            "theorem xor_self_inverse (x k : UInt64) : (x ^^^ k) ^^^ k = x",
            vec![iv(&[42, 17], 42), iv(&[0, 255], 0)],
            "xor_self_inverse",
        ),
        task(
            "lean-03-prefix-monotone",
            TargetKind::Lean,
            "Non-Negative Prefix Sum Monotonicity",
            "Prove in Lean 4 that prefix sums of a list of Nat values are monotonically non-decreasing.",
            "theorem prefix_sum_monotone (xs : List Nat) (i j : Nat) (h : i <= j) : prefixSum xs i <= prefixSum xs j",
            vec![iv(&[1, 2, 3], 6), iv(&[0, 0], 0)],
            "prefix_sum_monotone",
        ),
        task(
            "lean-04-div-mod-reconstruct",
            TargetKind::Lean,
            "Euclidean Division Reconstruction",
            "Prove in Lean 4 that for all a : Nat and b > 0, b * (a / b) + a % b = a and a % b < b.",
            "theorem div_mod_reconstruct (a b : Nat) (hb : 0 < b) : b * (a / b) + a % b = a ∧ a % b < b",
            vec![iv(&[17, 5], 17), iv(&[0, 3], 0)],
            "div_mod_reconstruct",
        ),
        task(
            "lean-05-min-comm-assoc",
            TargetKind::Lean,
            "Integer Minimum Commutativity and Associativity",
            "Prove in Lean 4 that min on Int is commutative, associative, and idempotent.",
            "theorem int_min_comm_assoc (a b c : Int) : min a b = min b a ∧ min (min a b) c = min a (min b c)",
            vec![iv(&[3, -1, 7], -1), iv(&[4, 4, 4], 4)],
            "int_min_comm_assoc",
        ),
    ]
}

fn is_valid_slug(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// Validate suite uniqueness, balanced 5-per-target coverage, non-empty fields, and size caps.
pub fn validate_suite(tasks: &[SealedTask]) -> Result<(), BenchError> {
    if tasks.is_empty() {
        return Err(BenchError::EmptySuite);
    }
    let mut seen_ids = BTreeSet::new();
    let mut counts: BTreeMap<TargetKind, usize> = BTreeMap::new();
    for t in tasks {
        validate_task(t, &mut seen_ids)?;
        *counts.entry(t.target).or_insert(0) += 1;
    }
    for target in TargetKind::ALL {
        let got = counts.get(&target).copied().unwrap_or(0);
        if got != TASKS_PER_TARGET {
            return Err(BenchError::UnbalancedTargets {
                target: target.as_str(),
                got,
                expected: TASKS_PER_TARGET,
            });
        }
    }
    Ok(())
}

fn validate_task(t: &SealedTask, seen_ids: &mut BTreeSet<String>) -> Result<(), BenchError> {
    if !is_valid_slug(&t.id) {
        return Err(BenchError::InvalidTaskId(t.id.clone()));
    }
    if !seen_ids.insert(t.id.clone()) {
        return Err(BenchError::DuplicateTaskId(t.id.clone()));
    }
    for (field, val) in [
        ("title", t.title.as_str()),
        ("prompt", t.prompt.as_str()),
        ("contract_signature", t.contract_signature.as_str()),
        (
            "expected_theorem_or_symbol",
            t.expected_theorem_or_symbol.as_str(),
        ),
    ] {
        if !val.chars().any(|c| !c.is_whitespace() && !is_invisible(c)) {
            return Err(BenchError::EmptyField {
                task_id: t.id.clone(),
                field,
            });
        }
    }
    if t.prompt.len() > MAX_PROMPT_BYTES {
        return Err(BenchError::SizeCapExceeded {
            task_id: t.id.clone(),
            field: "prompt",
            len: t.prompt.len(),
            max: MAX_PROMPT_BYTES,
        });
    }
    if t.vectors.is_empty() {
        return Err(BenchError::EmptyField {
            task_id: t.id.clone(),
            field: "vectors",
        });
    }
    if t.vectors.len() > MAX_VECTORS_PER_TASK {
        return Err(BenchError::SizeCapExceeded {
            task_id: t.id.clone(),
            field: "vectors",
            len: t.vectors.len(),
            max: MAX_VECTORS_PER_TASK,
        });
    }
    Ok(())
}
