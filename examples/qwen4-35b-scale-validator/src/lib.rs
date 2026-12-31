//! Deterministic Qwen4-35B-A3B (`35B` total / `3B` active MoE) pre-registration
//! and resource-budget validator (Refs #773, #767).
//!
//! Provides exact checked-integer (`u64`/`u128`) byte accounting for quantized
//! weights (`INT4`, `NF4`, `BF16`, `FP16`), LoRA adapters, KV cache,
//! activations, optimizer states, and runtime overhead; fail-closed memory-cap,
//! free-disk-floor, and active-parameter-ratio checks; 5-target CoT mixture
//! validation (`rust`, `ptx`, `asm`, `rattle`, `lean`); sealed-split
//! anti-contamination checks; and canonical RFC 8259 JSON receipts with
//! pure-Rust FIPS 180-4 SHA-256 digests.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use std::collections::BTreeSet;
use std::fmt;

/// Maximum byte length permitted for a canonical JSON pre-registration receipt.
pub const MAX_RECEIPT_BYTES: usize = 65_536;

/// Maximum UTF-8 byte length permitted for plan and model identifiers.
pub const MAX_ID_LEN: usize = 128;

/// Required total basis points for the 5-target CoT dataset mixture (100.00%).
pub const BASIS_POINTS_TOTAL: u32 = 10_000;

/// Default memory cap in bytes (40 GiB).
pub const DEFAULT_MEMORY_CAP_BYTES: u64 = 40 * 1024 * 1024 * 1024;

/// Default minimum free-disk floor in bytes (95 GiB).
pub const DEFAULT_MIN_FREE_DISK_BYTES: u64 = 95 * 1024 * 1024 * 1024;

/// Canonical 5-target CoT dataset names in fixed order.
pub const TARGET_NAMES: [&str; 5] = ["rust", "ptx", "asm", "rattle", "lean"];

/// Minimum allowed quantization group size for sub-byte formats (`INT4`/`NF4`).
pub const MIN_QUANT_GROUP_SIZE: u64 = 16;

/// Maximum allowed quantization group size for sub-byte formats (`INT4`/`NF4`).
pub const MAX_QUANT_GROUP_SIZE: u64 = 4096;

/// Fixed NF4 16-entry FP32 codebook size in bytes.
const NF4_CODEBOOK_BYTES: u128 = 64;

/// Domain separation prefix for the canonical receipt SHA-256 digest.
const RECEIPT_DOMAIN_PREFIX: &[u8] = b"ruchy.qwen4-35b-scale-validator.v1\0";

/// Domain separation prefix for sorted split digest commitments.
const SPLIT_DOMAIN_PREFIX: &[u8] = b"ruchy.qwen4-35b-scale-validator.split.v1\0";

/// Weight storage quantization format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeightQuantization {
    /// 4-bit integer weights with 16-bit per-group scales.
    Int4,
    /// 4-bit NormalFloat weights with 16-bit per-group scales and 64-byte codebook.
    Nf4,
    /// 16-bit bfloat16 weights (2 bytes per parameter).
    Bf16,
    /// 16-bit IEEE 754 float16 weights (2 bytes per parameter).
    Fp16,
}

impl WeightQuantization {
    /// Returns the canonical lowercase identifier for JSON receipts.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Int4 => "int4",
            Self::Nf4 => "nf4",
            Self::Bf16 => "bf16",
            Self::Fp16 => "fp16",
        }
    }

    /// Returns `true` for 4-bit group-quantized formats (`Int4`, `Nf4`).
    #[must_use]
    pub const fn is_sub_byte(self) -> bool {
        matches!(self, Self::Int4 | Self::Nf4)
    }
}

/// Model architecture and quantization geometry for a sparse MoE transformer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelGeometry {
    /// Total parameter count across all experts and shared layers.
    pub total_params: u64,
    /// Active parameter count per token forward pass.
    pub active_params: u64,
    /// Number of transformer layers.
    pub num_layers: u64,
    /// Transformer hidden dimension (`d_model`).
    pub hidden_dim: u64,
    /// Number of key/value attention heads per layer (GQA/MQA).
    pub num_kv_heads: u64,
    /// Dimension of each attention head.
    pub head_dim: u64,
    /// Total routed experts per MoE layer.
    pub num_experts: u64,
    /// Active routed experts selected per token.
    pub active_experts: u64,
    /// Weight quantization format.
    pub quantization: WeightQuantization,
    /// Group size for `Int4`/`Nf4` scales (`0` for `Bf16`/`Fp16`).
    pub quant_group_size: u64,
}

/// Fine-tuning, KV-cache, activation, and optimizer memory parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrainingConfig {
    /// LoRA adapter rank (`r`).
    pub lora_rank: u64,
    /// Number of linear projections adapted with LoRA per layer.
    pub lora_adapted_projections_per_layer: u64,
    /// Bytes per trainable LoRA parameter (`2` or `4`).
    pub lora_param_bytes: u64,
    /// Optimizer state bytes per trainable LoRA parameter (e.g., `8` for FP32 AdamW).
    pub optimizer_state_bytes_per_trainable_param: u64,
    /// Micro-batch size in sequences.
    pub micro_batch_size: u64,
    /// Maximum sequence length in tokens.
    pub seq_len: u64,
    /// Bytes per KV cache element (`1`, `2`, or `4`).
    pub kv_cache_bytes_per_elem: u64,
    /// Number of layers whose activations are held simultaneously.
    pub activation_checkpoint_layers: u64,
    /// Bytes per activation element (`2` or `4`).
    pub activation_bytes_per_elem: u64,
    /// Multiplier for intermediate activation buffers per layer.
    pub activation_expansion_factor: u64,
    /// Fixed runtime workspace and driver context overhead in bytes.
    pub runtime_overhead_bytes: u64,
}

/// Fail-closed hardware and MoE ratio envelope constraints.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceEnvelope {
    /// Hard upper bound on total accounted memory in bytes.
    pub memory_cap_bytes: u64,
    /// Observed free disk space on the target volume in bytes.
    pub available_free_disk_bytes: u64,
    /// Required minimum free disk space floor in bytes.
    pub min_free_disk_bytes: u64,
    /// Minimum permitted `active_params / total_params` ratio in basis points.
    pub active_param_min_bps: u32,
    /// Maximum permitted `active_params / total_params` ratio in basis points.
    pub active_param_max_bps: u32,
}

/// 5-target CoT dataset mixture expressed in basis points (must sum to `10_000`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetMixture {
    /// Basis-point share for the `rust` target.
    pub rust_bps: u32,
    /// Basis-point share for the `ptx` target.
    pub ptx_bps: u32,
    /// Basis-point share for the `asm` target.
    pub asm_bps: u32,
    /// Basis-point share for the `rattle` target.
    pub rattle_bps: u32,
    /// Basis-point share for the `lean` target.
    pub lean_bps: u32,
}

impl TargetMixture {
    /// Returns the 5 target shares in canonical order (`rust`, `ptx`, `asm`, `rattle`, `lean`).
    #[must_use]
    pub const fn shares(&self) -> [(&'static str, u32); 5] {
        [
            ("rust", self.rust_bps),
            ("ptx", self.ptx_bps),
            ("asm", self.asm_bps),
            ("rattle", self.rattle_bps),
            ("lean", self.lean_bps),
        ]
    }
}

/// Complete Qwen4-35B-A3B pre-registration plan submitted for validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreRegistrationPlan {
    /// Unique identifier for this pre-registration run.
    pub plan_id: String,
    /// Model identifier (e.g., `"qwen4-35b-a3b"`).
    pub model_id: String,
    /// Model architecture and quantization geometry.
    pub geometry: ModelGeometry,
    /// LoRA, KV cache, activation, and optimizer settings.
    pub training: TrainingConfig,
    /// Hard memory, disk, and active-parameter ratio bounds.
    pub envelope: ResourceEnvelope,
    /// 5-target CoT dataset mixture in basis points.
    pub mixture: TargetMixture,
    /// SHA-256 hex digests of training examples.
    pub train_digests: Vec<String>,
    /// SHA-256 hex digests of sealed evaluation examples.
    pub sealed_eval_digests: Vec<String>,
}

/// Exact checked-integer memory breakdown in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryBreakdown {
    /// Base model weight storage including quantization scales/codebook.
    pub weight_bytes: u64,
    /// Total trainable LoRA adapter parameters.
    pub lora_trainable_params: u64,
    /// LoRA adapter storage in bytes.
    pub lora_adapter_bytes: u64,
    /// Optimizer state storage for trainable LoRA parameters in bytes.
    pub optimizer_state_bytes: u64,
    /// KV cache memory for the configured batch and sequence length.
    pub kv_cache_bytes: u64,
    /// Retained activation memory across checkpointed layers.
    pub activation_bytes: u64,
    /// Fixed runtime and driver overhead in bytes.
    pub runtime_overhead_bytes: u64,
    /// Exact checked sum of all memory components in bytes.
    pub total_bytes: u64,
}

/// Validated pre-registration receipt with canonical RFC 8259 JSON and SHA-256 digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationReceipt {
    plan_id: String,
    model_id: String,
    quantization: WeightQuantization,
    memory: MemoryBreakdown,
    memory_cap_bytes: u64,
    memory_headroom_bytes: u64,
    available_free_disk_bytes: u64,
    min_free_disk_bytes: u64,
    disk_headroom_bytes: u64,
    active_param_bps: u32,
    mixture: TargetMixture,
    train_digest_count: usize,
    sealed_eval_digest_count: usize,
    train_split_sha256: String,
    sealed_eval_split_sha256: String,
    canonical_json: String,
    sha256_hex: String,
}

impl ValidationReceipt {
    /// Returns the validated plan identifier.
    #[must_use]
    pub fn plan_id(&self) -> &str {
        &self.plan_id
    }

    /// Returns the validated model identifier.
    #[must_use]
    pub fn model_id(&self) -> &str {
        &self.model_id
    }

    /// Returns the weight quantization format.
    #[must_use]
    pub const fn quantization(&self) -> WeightQuantization {
        self.quantization
    }

    /// Returns the exact memory breakdown in bytes.
    #[must_use]
    pub const fn memory(&self) -> &MemoryBreakdown {
        &self.memory
    }

    /// Returns the configured memory cap in bytes.
    #[must_use]
    pub const fn memory_cap_bytes(&self) -> u64 {
        self.memory_cap_bytes
    }

    /// Returns the remaining memory headroom below the cap in bytes.
    #[must_use]
    pub const fn memory_headroom_bytes(&self) -> u64 {
        self.memory_headroom_bytes
    }

    /// Returns the observed available free disk space in bytes.
    #[must_use]
    pub const fn available_free_disk_bytes(&self) -> u64 {
        self.available_free_disk_bytes
    }

    /// Returns the required minimum free disk floor in bytes.
    #[must_use]
    pub const fn min_free_disk_bytes(&self) -> u64 {
        self.min_free_disk_bytes
    }

    /// Returns the remaining free-disk headroom above the floor in bytes.
    #[must_use]
    pub const fn disk_headroom_bytes(&self) -> u64 {
        self.disk_headroom_bytes
    }

    /// Returns the floored `active_params / total_params` ratio in basis points.
    #[must_use]
    pub const fn active_param_bps(&self) -> u32 {
        self.active_param_bps
    }

    /// Returns the validated 5-target CoT mixture.
    #[must_use]
    pub const fn mixture(&self) -> &TargetMixture {
        &self.mixture
    }

    /// Returns the number of unique training split digests.
    #[must_use]
    pub const fn train_digest_count(&self) -> usize {
        self.train_digest_count
    }

    /// Returns the number of unique sealed evaluation split digests.
    #[must_use]
    pub const fn sealed_eval_digest_count(&self) -> usize {
        self.sealed_eval_digest_count
    }

    /// Returns the domain-separated SHA-256 commitment over sorted training digests.
    #[must_use]
    pub fn train_split_sha256(&self) -> &str {
        &self.train_split_sha256
    }

    /// Returns the domain-separated SHA-256 commitment over sorted sealed eval digests.
    #[must_use]
    pub fn sealed_eval_split_sha256(&self) -> &str {
        &self.sealed_eval_split_sha256
    }

    /// Returns the domain-separated FIPS 180-4 SHA-256 hex digest of the canonical receipt.
    #[must_use]
    pub fn sha256_hex(&self) -> &str {
        &self.sha256_hex
    }

    /// Renders the canonical RFC 8259 JSON receipt bounded by `MAX_RECEIPT_BYTES`.
    pub fn render_json(&self) -> Result<String, ValidationError> {
        self.render_json_bounded(MAX_RECEIPT_BYTES)
    }

    /// Renders the canonical RFC 8259 JSON receipt bounded by `max_bytes`.
    pub fn render_json_bounded(&self, max_bytes: usize) -> Result<String, ValidationError> {
        let mut buf = BoundedBuf::new(max_bytes);
        buf.push_str(&self.canonical_json)?;
        Ok(buf.into_string())
    }
}

/// Fail-closed validation errors returned by the scale validator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidationError {
    /// An identifier was empty, too long, or had leading/trailing whitespace.
    InvalidIdentifier {
        /// Name of the offending field.
        field: &'static str,
        /// Human-readable reason for rejection.
        reason: &'static str,
    },
    /// A geometric, training, or envelope parameter was zero or out of bounds.
    InvalidParameter {
        /// Name of the offending parameter.
        field: &'static str,
        /// Human-readable reason for rejection.
        reason: &'static str,
    },
    /// Checked integer arithmetic overflowed `u64` or `u128`.
    ArithmeticOverflow {
        /// Component whose byte calculation overflowed.
        field: &'static str,
    },
    /// Accounted memory exceeded the configured memory cap.
    MemoryCapExceeded {
        /// Total required memory in bytes.
        required_bytes: u64,
        /// Configured hard memory cap in bytes.
        cap_bytes: u64,
    },
    /// Available free disk space fell below the required floor.
    InsufficientFreeDisk {
        /// Observed free disk space in bytes.
        available_bytes: u64,
        /// Required minimum free disk space in bytes.
        floor_bytes: u64,
    },
    /// `active_params / total_params` fell outside `[min_bps, max_bps]`.
    ActiveParamRatioOutOfRange {
        /// Active parameter count.
        active_params: u64,
        /// Total parameter count.
        total_params: u64,
        /// Minimum allowed ratio in basis points.
        min_bps: u32,
        /// Maximum allowed ratio in basis points.
        max_bps: u32,
    },
    /// One of the 5 CoT targets had a zero basis-point share.
    ZeroTargetShare {
        /// Name of the zero-share target.
        target: &'static str,
    },
    /// The 5-target CoT basis-point shares did not sum to `10_000`.
    MixtureSumMismatch {
        /// Actual sum in basis points (or `u32::MAX` on overflow).
        sum_bps: u32,
    },
    /// Either the training or sealed evaluation digest list was empty.
    EmptySplit {
        /// Name of the empty split (`"train_digests"` or `"sealed_eval_digests"`).
        split: &'static str,
    },
    /// A split digest was not a valid 64-character lowercase hex SHA-256 string.
    InvalidDigest {
        /// Split containing the invalid digest.
        split: &'static str,
        /// Zero-based index of the invalid digest.
        index: usize,
    },
    /// A digest appeared more than once within the same split.
    DuplicateSplitDigest {
        /// Split containing the duplicate digest.
        split: &'static str,
        /// The duplicated digest.
        digest: String,
    },
    /// A training digest matched a sealed evaluation digest (data contamination).
    SealedSplitContamination {
        /// The overlapping SHA-256 hex digest.
        digest: String,
    },
    /// Rendered canonical JSON exceeded the byte budget before append.
    ReceiptTooLarge {
        /// Configured byte limit.
        limit: usize,
    },
    /// A frozen golden verification check failed.
    VerificationFailed(&'static str),
}

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidIdentifier { field, reason } => {
                write!(f, "invalid identifier `{field}`: {reason}")
            }
            Self::InvalidParameter { field, reason } => {
                write!(f, "invalid parameter `{field}`: {reason}")
            }
            Self::ArithmeticOverflow { field } => {
                write!(f, "checked integer overflow while computing `{field}`")
            }
            Self::MemoryCapExceeded {
                required_bytes,
                cap_bytes,
            } => write!(
                f,
                "memory cap exceeded: required {required_bytes} bytes > cap {cap_bytes} bytes"
            ),
            Self::InsufficientFreeDisk {
                available_bytes,
                floor_bytes,
            } => write!(
                f,
                "insufficient free disk: available {available_bytes} bytes < floor {floor_bytes} bytes"
            ),
            Self::ActiveParamRatioOutOfRange {
                active_params,
                total_params,
                min_bps,
                max_bps,
            } => write!(
                f,
                "active/total parameter ratio {active_params}/{total_params} outside [{min_bps}, {max_bps}] bps"
            ),
            Self::ZeroTargetShare { target } => {
                write!(f, "CoT mixture target `{target}` must be non-zero")
            }
            Self::MixtureSumMismatch { sum_bps } => {
                write!(
                    f,
                    "CoT mixture basis points sum to {sum_bps}, expected {BASIS_POINTS_TOTAL}"
                )
            }
            Self::EmptySplit { split } => {
                write!(f, "split `{split}` must not be empty")
            }
            Self::InvalidDigest { split, index } => {
                write!(
                    f,
                    "invalid 64-char lowercase hex SHA-256 digest in `{split}` at index {index}"
                )
            }
            Self::DuplicateSplitDigest { split, digest } => {
                write!(f, "duplicate digest `{digest}` in `{split}`")
            }
            Self::SealedSplitContamination { digest } => {
                write!(
                    f,
                    "sealed-split contamination: training digest `{digest}` appears in sealed_eval_digests"
                )
            }
            Self::ReceiptTooLarge { limit } => {
                write!(f, "canonical JSON receipt exceeds byte budget ({limit})")
            }
            Self::VerificationFailed(msg) => write!(f, "verification failed: {msg}"),
        }
    }
}

impl std::error::Error for ValidationError {}

/// Bounded string builder that caps initial allocation and checks capacity
/// before every append using saturating arithmetic.
struct BoundedBuf {
    inner: String,
    limit: usize,
}

impl BoundedBuf {
    fn new(limit: usize) -> Self {
        Self {
            inner: String::with_capacity(limit.min(4096)),
            limit,
        }
    }

    fn push_str(&mut self, s: &str) -> Result<(), ValidationError> {
        let remaining = self.limit.saturating_sub(self.inner.len());
        if s.len() > remaining {
            return Err(ValidationError::ReceiptTooLarge { limit: self.limit });
        }
        self.inner.push_str(s);
        Ok(())
    }

    fn push_char(&mut self, ch: char) -> Result<(), ValidationError> {
        let mut tmp = [0u8; 4];
        self.push_str(ch.encode_utf8(&mut tmp))
    }

    fn into_string(self) -> String {
        self.inner
    }
}

/// Returns `true` for C0, DEL, C1, LS (`U+2028`), PS (`U+2029`), and Unicode
/// Bidi override/isolate control characters that must be `\uXXXX`-escaped in JSON.
const fn is_neutralized_json_control(ch: char) -> bool {
    let cp = ch as u32;
    matches!(
        cp,
        0x00..=0x1F
            | 0x7F
            | 0x80..=0x9F
            | 0x061C
            | 0x200E..=0x200F
            | 0x2028..=0x202E
            | 0x2066..=0x2069
    )
}

/// Appends a quoted RFC 8259 JSON string with C0/DEL/C1/LS/PS/Bidi neutralization.
fn push_escaped_json_string(buf: &mut BoundedBuf, s: &str) -> Result<(), ValidationError> {
    buf.push_char('"')?;
    for ch in s.chars() {
        match ch {
            '"' => buf.push_str("\\\"")?,
            '\\' => buf.push_str("\\\\")?,
            '\u{0008}' => buf.push_str("\\b")?,
            '\u{000C}' => buf.push_str("\\f")?,
            '\n' => buf.push_str("\\n")?,
            '\r' => buf.push_str("\\r")?,
            '\t' => buf.push_str("\\t")?,
            c if is_neutralized_json_control(c) => {
                let code = c as u32;
                let esc = format!("\\u{code:04x}");
                buf.push_str(&esc)?;
            }
            c => buf.push_char(c)?,
        }
    }
    buf.push_char('"')
}

/// Pure-Rust FIPS 180-4 SHA-256 streaming hasher.
struct Sha256 {
    state: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_len: u64,
}

impl Sha256 {
    const INIT: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];

    const K: [u32; 64] = [
        0x428a_2f98,
        0x7137_4491,
        0xb5c0_fbcf,
        0xe9b5_dba5,
        0x3956_c25b,
        0x59f1_11f1,
        0x923f_82a4,
        0xab1c_5ed5,
        0xd807_aa98,
        0x1283_5b01,
        0x2431_85be,
        0x550c_7dc3,
        0x72be_5d74,
        0x80de_b1fe,
        0x9bdc_06a7,
        0xc19b_f174,
        0xe49b_69c1,
        0xefbe_4786,
        0x0fc1_9dc6,
        0x240c_a1cc,
        0x2de9_2c6f,
        0x4a74_84aa,
        0x5cb0_a9dc,
        0x76f9_88da,
        0x983e_5152,
        0xa831_c66d,
        0xb003_27c8,
        0xbf59_7fc7,
        0xc6e0_0bf3,
        0xd5a7_9147,
        0x06ca_6351,
        0x1429_2967,
        0x27b7_0a85,
        0x2e1b_2138,
        0x4d2c_6dfc,
        0x5338_0d13,
        0x650a_7354,
        0x766a_0abb,
        0x81c2_c92e,
        0x9272_2c85,
        0xa2bf_e8a1,
        0xa81a_664b,
        0xc24b_8b70,
        0xc76c_51a3,
        0xd192_e819,
        0xd699_0624,
        0xf40e_3585,
        0x106a_a070,
        0x19a4_c116,
        0x1e37_6c08,
        0x2748_774c,
        0x34b0_bcb5,
        0x391c_0cb3,
        0x4ed8_aa4a,
        0x5b9c_ca4f,
        0x682e_6ff3,
        0x748f_82ee,
        0x78a5_636f,
        0x84c8_7814,
        0x8cc7_0208,
        0x90be_fffa,
        0xa450_6ceb,
        0xbef9_a3f7,
        0xc671_78f2,
    ];

    fn new() -> Self {
        Self {
            state: Self::INIT,
            buf: [0u8; 64],
            buf_len: 0,
            total_len: 0,
        }
    }

    fn compress(state: &mut [u32; 8], block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for (i, word) in w.iter_mut().take(16).enumerate() {
            let off = i * 4;
            *word =
                u32::from_be_bytes([block[off], block[off + 1], block[off + 2], block[off + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
        for (&k_i, &w_i) in Self::K.iter().zip(w.iter()) {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(k_i)
                .wrapping_add(w_i);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(h);
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                Self::compress(&mut self.state, &block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            Self::compress(&mut self.state, &block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn finalize(mut self) -> [u8; 32] {
        let bit_len = (self.total_len as u128).wrapping_mul(8) as u64;
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            for b in &mut self.buf[self.buf_len..64] {
                *b = 0;
            }
            let block = self.buf;
            Self::compress(&mut self.state, &block);
            self.buf = [0u8; 64];
            self.buf_len = 0;
        } else {
            for b in &mut self.buf[self.buf_len..56] {
                *b = 0;
            }
        }
        self.buf[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let block = self.buf;
        Self::compress(&mut self.state, &block);

        let mut out = [0u8; 32];
        for (i, word) in self.state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }
}

/// Computes the lowercase hexadecimal FIPS 180-4 SHA-256 digest of `data`.
#[must_use]
pub fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    encode_hex_32(&hasher.finalize())
}

fn encode_hex_32(bytes: &[u8; 32]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn checked_mul_u128(a: u128, b: u128, field: &'static str) -> Result<u128, ValidationError> {
    a.checked_mul(b)
        .ok_or(ValidationError::ArithmeticOverflow { field })
}

fn checked_add_u128(a: u128, b: u128, field: &'static str) -> Result<u128, ValidationError> {
    a.checked_add(b)
        .ok_or(ValidationError::ArithmeticOverflow { field })
}

fn checked_ceil_div_u128(
    num: u128,
    den: u128,
    field: &'static str,
) -> Result<u128, ValidationError> {
    if den == 0 {
        return Err(ValidationError::InvalidParameter {
            field,
            reason: "divisor must be non-zero",
        });
    }
    let adjusted = checked_add_u128(num, den - 1, field)?;
    Ok(adjusted / den)
}

fn to_u64(val: u128, field: &'static str) -> Result<u64, ValidationError> {
    u64::try_from(val).map_err(|_| ValidationError::ArithmeticOverflow { field })
}

fn validate_identifier(field: &'static str, value: &str) -> Result<(), ValidationError> {
    if value.is_empty() {
        return Err(ValidationError::InvalidIdentifier {
            field,
            reason: "must not be empty",
        });
    }
    if value.len() > MAX_ID_LEN {
        return Err(ValidationError::InvalidIdentifier {
            field,
            reason: "exceeds MAX_ID_LEN",
        });
    }
    if value.trim() != value {
        return Err(ValidationError::InvalidIdentifier {
            field,
            reason: "must not have leading or trailing whitespace",
        });
    }
    Ok(())
}

fn is_valid_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn require_nonzero(field: &'static str, val: u64) -> Result<(), ValidationError> {
    if val == 0 {
        return Err(ValidationError::InvalidParameter {
            field,
            reason: "must be greater than zero",
        });
    }
    Ok(())
}

fn require_in_range(
    field: &'static str,
    val: u64,
    min: u64,
    max: u64,
    reason: &'static str,
) -> Result<(), ValidationError> {
    if val < min || val > max {
        return Err(ValidationError::InvalidParameter { field, reason });
    }
    Ok(())
}

fn validate_geometry(g: &ModelGeometry) -> Result<(), ValidationError> {
    require_nonzero("total_params", g.total_params)?;
    require_in_range(
        "active_params",
        g.active_params,
        1,
        g.total_params,
        "must be in 1..=total_params",
    )?;
    require_nonzero("num_layers", g.num_layers)?;
    require_nonzero("hidden_dim", g.hidden_dim)?;
    require_nonzero("num_kv_heads", g.num_kv_heads)?;
    require_nonzero("head_dim", g.head_dim)?;
    require_nonzero("num_experts", g.num_experts)?;
    require_in_range(
        "active_experts",
        g.active_experts,
        1,
        g.num_experts,
        "must be in 1..=num_experts",
    )?;
    if g.quantization.is_sub_byte() {
        require_in_range(
            "quant_group_size",
            g.quant_group_size,
            MIN_QUANT_GROUP_SIZE,
            MAX_QUANT_GROUP_SIZE,
            "must be in 16..=4096 for INT4/NF4 quantization",
        )?;
    } else if g.quant_group_size != 0 {
        return Err(ValidationError::InvalidParameter {
            field: "quant_group_size",
            reason: "must be 0 for BF16/FP16 quantization",
        });
    }
    Ok(())
}

fn validate_training(g: &ModelGeometry, t: &TrainingConfig) -> Result<(), ValidationError> {
    require_in_range(
        "lora_rank",
        t.lora_rank,
        1,
        g.hidden_dim,
        "must be in 1..=hidden_dim",
    )?;
    require_nonzero(
        "lora_adapted_projections_per_layer",
        t.lora_adapted_projections_per_layer,
    )?;
    if !matches!(t.lora_param_bytes, 2 | 4) {
        return Err(ValidationError::InvalidParameter {
            field: "lora_param_bytes",
            reason: "must be 2 (BF16/FP16) or 4 (FP32)",
        });
    }
    require_nonzero(
        "optimizer_state_bytes_per_trainable_param",
        t.optimizer_state_bytes_per_trainable_param,
    )?;
    require_nonzero("micro_batch_size", t.micro_batch_size)?;
    require_nonzero("seq_len", t.seq_len)?;
    if !matches!(t.kv_cache_bytes_per_elem, 1 | 2 | 4) {
        return Err(ValidationError::InvalidParameter {
            field: "kv_cache_bytes_per_elem",
            reason: "must be 1, 2, or 4",
        });
    }
    require_in_range(
        "activation_checkpoint_layers",
        t.activation_checkpoint_layers,
        1,
        g.num_layers,
        "must be in 1..=num_layers",
    )?;
    if !matches!(t.activation_bytes_per_elem, 2 | 4) {
        return Err(ValidationError::InvalidParameter {
            field: "activation_bytes_per_elem",
            reason: "must be 2 (BF16/FP16) or 4 (FP32)",
        });
    }
    require_nonzero("activation_expansion_factor", t.activation_expansion_factor)?;
    Ok(())
}

fn compute_weight_bytes(geometry: &ModelGeometry) -> Result<u64, ValidationError> {
    let total_params = u128::from(geometry.total_params);
    let weight_u128 = match geometry.quantization {
        WeightQuantization::Int4 => {
            let packed = checked_ceil_div_u128(
                checked_mul_u128(total_params, 4, "weight_bytes")?,
                8,
                "weight_bytes",
            )?;
            let groups = checked_ceil_div_u128(
                total_params,
                u128::from(geometry.quant_group_size),
                "weight_bytes",
            )?;
            let scales = checked_mul_u128(groups, 2, "weight_bytes")?;
            checked_add_u128(packed, scales, "weight_bytes")?
        }
        WeightQuantization::Nf4 => {
            let packed = checked_ceil_div_u128(
                checked_mul_u128(total_params, 4, "weight_bytes")?,
                8,
                "weight_bytes",
            )?;
            let groups = checked_ceil_div_u128(
                total_params,
                u128::from(geometry.quant_group_size),
                "weight_bytes",
            )?;
            let scales = checked_mul_u128(groups, 2, "weight_bytes")?;
            let with_scales = checked_add_u128(packed, scales, "weight_bytes")?;
            checked_add_u128(with_scales, NF4_CODEBOOK_BYTES, "weight_bytes")?
        }
        WeightQuantization::Bf16 | WeightQuantization::Fp16 => {
            checked_mul_u128(total_params, 2, "weight_bytes")?
        }
    };
    to_u64(weight_u128, "weight_bytes")
}

fn compute_lora_and_optimizer(
    geometry: &ModelGeometry,
    training: &TrainingConfig,
) -> Result<(u64, u64, u64), ValidationError> {
    let mut lora_params =
        checked_mul_u128(2, u128::from(geometry.num_layers), "lora_trainable_params")?;
    lora_params = checked_mul_u128(
        lora_params,
        u128::from(training.lora_adapted_projections_per_layer),
        "lora_trainable_params",
    )?;
    lora_params = checked_mul_u128(
        lora_params,
        u128::from(geometry.hidden_dim),
        "lora_trainable_params",
    )?;
    lora_params = checked_mul_u128(
        lora_params,
        u128::from(training.lora_rank),
        "lora_trainable_params",
    )?;
    let lora_trainable_params = to_u64(lora_params, "lora_trainable_params")?;
    let lora_adapter_bytes = to_u64(
        checked_mul_u128(
            lora_params,
            u128::from(training.lora_param_bytes),
            "lora_adapter_bytes",
        )?,
        "lora_adapter_bytes",
    )?;
    let optimizer_state_bytes = to_u64(
        checked_mul_u128(
            lora_params,
            u128::from(training.optimizer_state_bytes_per_trainable_param),
            "optimizer_state_bytes",
        )?,
        "optimizer_state_bytes",
    )?;
    Ok((
        lora_trainable_params,
        lora_adapter_bytes,
        optimizer_state_bytes,
    ))
}

fn compute_kv_cache_bytes(
    geometry: &ModelGeometry,
    training: &TrainingConfig,
) -> Result<u64, ValidationError> {
    let mut kv = checked_mul_u128(2, u128::from(geometry.num_layers), "kv_cache_bytes")?;
    kv = checked_mul_u128(kv, u128::from(training.micro_batch_size), "kv_cache_bytes")?;
    kv = checked_mul_u128(kv, u128::from(training.seq_len), "kv_cache_bytes")?;
    kv = checked_mul_u128(kv, u128::from(geometry.num_kv_heads), "kv_cache_bytes")?;
    kv = checked_mul_u128(kv, u128::from(geometry.head_dim), "kv_cache_bytes")?;
    kv = checked_mul_u128(
        kv,
        u128::from(training.kv_cache_bytes_per_elem),
        "kv_cache_bytes",
    )?;
    to_u64(kv, "kv_cache_bytes")
}

fn compute_activation_bytes(
    geometry: &ModelGeometry,
    training: &TrainingConfig,
) -> Result<u64, ValidationError> {
    let mut act = checked_mul_u128(
        u128::from(training.activation_checkpoint_layers),
        u128::from(training.micro_batch_size),
        "activation_bytes",
    )?;
    act = checked_mul_u128(act, u128::from(training.seq_len), "activation_bytes")?;
    act = checked_mul_u128(act, u128::from(geometry.hidden_dim), "activation_bytes")?;
    act = checked_mul_u128(
        act,
        u128::from(training.activation_bytes_per_elem),
        "activation_bytes",
    )?;
    act = checked_mul_u128(
        act,
        u128::from(training.activation_expansion_factor),
        "activation_bytes",
    )?;
    to_u64(act, "activation_bytes")
}

/// Computes the exact checked-integer memory breakdown in bytes for `geometry` and `training`.
pub fn compute_memory_breakdown(
    geometry: &ModelGeometry,
    training: &TrainingConfig,
) -> Result<MemoryBreakdown, ValidationError> {
    validate_geometry(geometry)?;
    validate_training(geometry, training)?;

    let weight_bytes = compute_weight_bytes(geometry)?;
    let (lora_trainable_params, lora_adapter_bytes, optimizer_state_bytes) =
        compute_lora_and_optimizer(geometry, training)?;
    let kv_cache_bytes = compute_kv_cache_bytes(geometry, training)?;
    let activation_bytes = compute_activation_bytes(geometry, training)?;

    let mut total = checked_add_u128(
        u128::from(weight_bytes),
        u128::from(lora_adapter_bytes),
        "total_bytes",
    )?;
    total = checked_add_u128(total, u128::from(optimizer_state_bytes), "total_bytes")?;
    total = checked_add_u128(total, u128::from(kv_cache_bytes), "total_bytes")?;
    total = checked_add_u128(total, u128::from(activation_bytes), "total_bytes")?;
    total = checked_add_u128(
        total,
        u128::from(training.runtime_overhead_bytes),
        "total_bytes",
    )?;
    let total_bytes = to_u64(total, "total_bytes")?;

    Ok(MemoryBreakdown {
        weight_bytes,
        lora_trainable_params,
        lora_adapter_bytes,
        optimizer_state_bytes,
        kv_cache_bytes,
        activation_bytes,
        runtime_overhead_bytes: training.runtime_overhead_bytes,
        total_bytes,
    })
}

/// Validates the 5-target CoT mixture: each target non-zero, sum strictly `10_000` bps.
pub fn validate_target_mixture(mixture: &TargetMixture) -> Result<(), ValidationError> {
    let mut sum: u32 = 0;
    for (target, bps) in mixture.shares() {
        if bps == 0 {
            return Err(ValidationError::ZeroTargetShare { target });
        }
        sum = sum
            .checked_add(bps)
            .ok_or(ValidationError::MixtureSumMismatch { sum_bps: u32::MAX })?;
    }
    if sum != BASIS_POINTS_TOTAL {
        return Err(ValidationError::MixtureSumMismatch { sum_bps: sum });
    }
    Ok(())
}

fn validate_and_hash_split(
    split: &'static str,
    digests: &[String],
) -> Result<(BTreeSet<String>, String), ValidationError> {
    if digests.is_empty() {
        return Err(ValidationError::EmptySplit { split });
    }
    let mut set = BTreeSet::new();
    for (index, digest) in digests.iter().enumerate() {
        if !is_valid_sha256_hex(digest) {
            return Err(ValidationError::InvalidDigest { split, index });
        }
        if !set.insert(digest.clone()) {
            return Err(ValidationError::DuplicateSplitDigest {
                split,
                digest: digest.clone(),
            });
        }
    }
    let mut hasher = Sha256::new();
    hasher.update(SPLIT_DOMAIN_PREFIX);
    hasher.update(split.as_bytes());
    hasher.update(&[0u8]);
    hasher.update(&(set.len() as u64).to_be_bytes());
    for d in &set {
        hasher.update(d.as_bytes());
        hasher.update(b"\n");
    }
    Ok((set, encode_hex_32(&hasher.finalize())))
}

/// Validates a full Qwen4-35B-A3B pre-registration plan and produces a canonical
/// RFC 8259 JSON receipt with a domain-separated FIPS 180-4 SHA-256 digest.
pub fn validate_plan(plan: &PreRegistrationPlan) -> Result<ValidationReceipt, ValidationError> {
    validate_plan_bounded(plan, MAX_RECEIPT_BYTES)
}

fn check_envelope_and_ratio(
    geometry: &ModelGeometry,
    memory: &MemoryBreakdown,
    env: &ResourceEnvelope,
) -> Result<u32, ValidationError> {
    if memory.total_bytes > env.memory_cap_bytes {
        return Err(ValidationError::MemoryCapExceeded {
            required_bytes: memory.total_bytes,
            cap_bytes: env.memory_cap_bytes,
        });
    }
    if env.available_free_disk_bytes < env.min_free_disk_bytes {
        return Err(ValidationError::InsufficientFreeDisk {
            available_bytes: env.available_free_disk_bytes,
            floor_bytes: env.min_free_disk_bytes,
        });
    }
    let active_scaled = checked_mul_u128(
        u128::from(geometry.active_params),
        u128::from(BASIS_POINTS_TOTAL),
        "active_param_ratio",
    )?;
    let min_bound = checked_mul_u128(
        u128::from(geometry.total_params),
        u128::from(env.active_param_min_bps),
        "active_param_ratio",
    )?;
    let max_bound = checked_mul_u128(
        u128::from(geometry.total_params),
        u128::from(env.active_param_max_bps),
        "active_param_ratio",
    )?;
    if active_scaled < min_bound || active_scaled > max_bound {
        return Err(ValidationError::ActiveParamRatioOutOfRange {
            active_params: geometry.active_params,
            total_params: geometry.total_params,
            min_bps: env.active_param_min_bps,
            max_bps: env.active_param_max_bps,
        });
    }
    u32::try_from(active_scaled / u128::from(geometry.total_params)).map_err(|_| {
        ValidationError::ArithmeticOverflow {
            field: "active_param_bps",
        }
    })
}

struct ReceiptRenderParams<'a> {
    plan: &'a PreRegistrationPlan,
    memory: &'a MemoryBreakdown,
    active_param_bps: u32,
    memory_headroom_bytes: u64,
    disk_headroom_bytes: u64,
    train_count: usize,
    sealed_count: usize,
    train_split_sha256: &'a str,
    sealed_eval_split_sha256: &'a str,
    max_receipt_bytes: usize,
}

fn render_canonical_receipt_json(p: &ReceiptRenderParams<'_>) -> Result<String, ValidationError> {
    let plan = p.plan;
    let memory = p.memory;
    let env = &plan.envelope;
    let mut buf = BoundedBuf::new(p.max_receipt_bytes);
    buf.push_str("{\"schema\":\"ruchy.qwen4-35b-scale-validator.v1\",\"plan_id\":")?;
    push_escaped_json_string(&mut buf, &plan.plan_id)?;
    buf.push_str(",\"model_id\":")?;
    push_escaped_json_string(&mut buf, &plan.model_id)?;
    buf.push_str(",\"quantization\":")?;
    push_escaped_json_string(&mut buf, plan.geometry.quantization.as_str())?;
    buf.push_str(&format!(
        ",\"geometry\":{{\"total_params\":{},\"active_params\":{},\"active_param_bps\":{},\"num_layers\":{},\"hidden_dim\":{},\"num_kv_heads\":{},\"head_dim\":{},\"num_experts\":{},\"active_experts\":{},\"quant_group_size\":{}}}",
        plan.geometry.total_params,
        plan.geometry.active_params,
        p.active_param_bps,
        plan.geometry.num_layers,
        plan.geometry.hidden_dim,
        plan.geometry.num_kv_heads,
        plan.geometry.head_dim,
        plan.geometry.num_experts,
        plan.geometry.active_experts,
        plan.geometry.quant_group_size,
    ))?;
    buf.push_str(&format!(
        ",\"memory_bytes\":{{\"weight_bytes\":{},\"lora_trainable_params\":{},\"lora_adapter_bytes\":{},\"optimizer_state_bytes\":{},\"kv_cache_bytes\":{},\"activation_bytes\":{},\"runtime_overhead_bytes\":{},\"total_bytes\":{},\"memory_cap_bytes\":{},\"memory_headroom_bytes\":{}}}",
        memory.weight_bytes,
        memory.lora_trainable_params,
        memory.lora_adapter_bytes,
        memory.optimizer_state_bytes,
        memory.kv_cache_bytes,
        memory.activation_bytes,
        memory.runtime_overhead_bytes,
        memory.total_bytes,
        env.memory_cap_bytes,
        p.memory_headroom_bytes,
    ))?;
    buf.push_str(&format!(
        ",\"disk_bytes\":{{\"available_free_disk_bytes\":{},\"min_free_disk_bytes\":{},\"disk_headroom_bytes\":{}}}",
        env.available_free_disk_bytes,
        env.min_free_disk_bytes,
        p.disk_headroom_bytes,
    ))?;
    buf.push_str(&format!(
        ",\"cot_mixture_bps\":{{\"rust\":{},\"ptx\":{},\"asm\":{},\"rattle\":{},\"lean\":{},\"total\":{}}}",
        plan.mixture.rust_bps,
        plan.mixture.ptx_bps,
        plan.mixture.asm_bps,
        plan.mixture.rattle_bps,
        plan.mixture.lean_bps,
        BASIS_POINTS_TOTAL,
    ))?;
    buf.push_str(&format!(
        ",\"sealed_split\":{{\"train_count\":{},\"sealed_eval_count\":{},\"overlap_count\":0,\"train_split_sha256\":\"{}\",\"sealed_eval_split_sha256\":\"{}\"}}}}",
        p.train_count,
        p.sealed_count,
        p.train_split_sha256,
        p.sealed_eval_split_sha256,
    ))?;
    Ok(buf.into_string())
}

/// Validates a pre-registration plan with an explicit JSON receipt byte budget.
pub fn validate_plan_bounded(
    plan: &PreRegistrationPlan,
    max_receipt_bytes: usize,
) -> Result<ValidationReceipt, ValidationError> {
    validate_identifier("plan_id", &plan.plan_id)?;
    validate_identifier("model_id", &plan.model_id)?;

    let env = &plan.envelope;
    require_nonzero("memory_cap_bytes", env.memory_cap_bytes)?;
    require_nonzero("min_free_disk_bytes", env.min_free_disk_bytes)?;
    if env.active_param_min_bps == 0
        || env.active_param_max_bps > BASIS_POINTS_TOTAL
        || env.active_param_min_bps > env.active_param_max_bps
    {
        return Err(ValidationError::InvalidParameter {
            field: "active_param_bps_range",
            reason: "must satisfy 1 <= min_bps <= max_bps <= 10000",
        });
    }

    let memory = compute_memory_breakdown(&plan.geometry, &plan.training)?;
    let active_param_bps = check_envelope_and_ratio(&plan.geometry, &memory, env)?;
    validate_target_mixture(&plan.mixture)?;

    let (train_set, train_split_sha256) =
        validate_and_hash_split("train_digests", &plan.train_digests)?;
    let (sealed_set, sealed_eval_split_sha256) =
        validate_and_hash_split("sealed_eval_digests", &plan.sealed_eval_digests)?;

    if let Some(overlap) = train_set.intersection(&sealed_set).next() {
        return Err(ValidationError::SealedSplitContamination {
            digest: overlap.clone(),
        });
    }

    let memory_headroom_bytes = env.memory_cap_bytes - memory.total_bytes;
    let disk_headroom_bytes = env.available_free_disk_bytes - env.min_free_disk_bytes;
    let canonical_json = render_canonical_receipt_json(&ReceiptRenderParams {
        plan,
        memory: &memory,
        active_param_bps,
        memory_headroom_bytes,
        disk_headroom_bytes,
        train_count: train_set.len(),
        sealed_count: sealed_set.len(),
        train_split_sha256: &train_split_sha256,
        sealed_eval_split_sha256: &sealed_eval_split_sha256,
        max_receipt_bytes,
    })?;

    let mut hasher = Sha256::new();
    hasher.update(RECEIPT_DOMAIN_PREFIX);
    hasher.update(canonical_json.as_bytes());
    let sha256_hex = encode_hex_32(&hasher.finalize());

    Ok(ValidationReceipt {
        plan_id: plan.plan_id.clone(),
        model_id: plan.model_id.clone(),
        quantization: plan.geometry.quantization,
        memory,
        memory_cap_bytes: env.memory_cap_bytes,
        memory_headroom_bytes,
        available_free_disk_bytes: env.available_free_disk_bytes,
        min_free_disk_bytes: env.min_free_disk_bytes,
        disk_headroom_bytes,
        active_param_bps,
        mixture: plan.mixture,
        train_digest_count: train_set.len(),
        sealed_eval_digest_count: sealed_set.len(),
        train_split_sha256,
        sealed_eval_split_sha256,
        canonical_json,
        sha256_hex,
    })
}

fn deterministic_split_digests(prefix: &str, count: usize) -> Vec<String> {
    (0..count)
        .map(|i| sha256_hex(format!("{prefix}:{i:04}").as_bytes()))
        .collect()
}

/// Returns the frozen golden Qwen4-35B-A3B pre-registration scenarios.
#[must_use]
pub fn golden_scenarios() -> Vec<PreRegistrationPlan> {
    let base_train = deterministic_split_digests("qwen4-35b-cot-train", 8);
    let base_sealed = deterministic_split_digests("qwen4-35b-sealed-eval", 4);

    let int4_40g = PreRegistrationPlan {
        plan_id: "qwen4-35b-a3b-int4-qlora-40g".to_string(),
        model_id: "qwen4-35b-a3b".to_string(),
        geometry: ModelGeometry {
            total_params: 35_000_000_000,
            active_params: 3_000_000_000,
            num_layers: 48,
            hidden_dim: 4096,
            num_kv_heads: 8,
            head_dim: 128,
            num_experts: 128,
            active_experts: 8,
            quantization: WeightQuantization::Int4,
            quant_group_size: 128,
        },
        training: TrainingConfig {
            lora_rank: 32,
            lora_adapted_projections_per_layer: 4,
            lora_param_bytes: 2,
            optimizer_state_bytes_per_trainable_param: 8,
            micro_batch_size: 1,
            seq_len: 4096,
            kv_cache_bytes_per_elem: 2,
            activation_checkpoint_layers: 4,
            activation_bytes_per_elem: 2,
            activation_expansion_factor: 4,
            runtime_overhead_bytes: 2 * 1024 * 1024 * 1024,
        },
        envelope: ResourceEnvelope {
            memory_cap_bytes: DEFAULT_MEMORY_CAP_BYTES,
            available_free_disk_bytes: 140 * 1024 * 1024 * 1024,
            min_free_disk_bytes: DEFAULT_MIN_FREE_DISK_BYTES,
            active_param_min_bps: 500,
            active_param_max_bps: 2000,
        },
        mixture: TargetMixture {
            rust_bps: 2500,
            ptx_bps: 2000,
            asm_bps: 1500,
            rattle_bps: 2000,
            lean_bps: 2000,
        },
        train_digests: base_train.clone(),
        sealed_eval_digests: base_sealed.clone(),
    };

    let nf4_40g = PreRegistrationPlan {
        plan_id: "qwen4-35b-a3b-nf4-qlora-40g".to_string(),
        model_id: "qwen4-35b-a3b".to_string(),
        geometry: ModelGeometry {
            total_params: 35_000_000_000,
            active_params: 3_000_000_000,
            num_layers: 48,
            hidden_dim: 4096,
            num_kv_heads: 8,
            head_dim: 128,
            num_experts: 128,
            active_experts: 8,
            quantization: WeightQuantization::Nf4,
            quant_group_size: 64,
        },
        training: TrainingConfig {
            lora_rank: 64,
            lora_adapted_projections_per_layer: 7,
            lora_param_bytes: 2,
            optimizer_state_bytes_per_trainable_param: 8,
            micro_batch_size: 2,
            seq_len: 8192,
            kv_cache_bytes_per_elem: 2,
            activation_checkpoint_layers: 2,
            activation_bytes_per_elem: 2,
            activation_expansion_factor: 4,
            runtime_overhead_bytes: 2 * 1024 * 1024 * 1024,
        },
        envelope: ResourceEnvelope {
            memory_cap_bytes: DEFAULT_MEMORY_CAP_BYTES,
            available_free_disk_bytes: 120 * 1024 * 1024 * 1024,
            min_free_disk_bytes: DEFAULT_MIN_FREE_DISK_BYTES,
            active_param_min_bps: 500,
            active_param_max_bps: 2000,
        },
        mixture: TargetMixture {
            rust_bps: 3000,
            ptx_bps: 2500,
            asm_bps: 1500,
            rattle_bps: 1500,
            lean_bps: 1500,
        },
        train_digests: base_train.clone(),
        sealed_eval_digests: base_sealed.clone(),
    };

    let bf16_96g = PreRegistrationPlan {
        plan_id: "qwen4-35b-a3b-bf16-lora-96g".to_string(),
        model_id: "qwen4-35b-a3b".to_string(),
        geometry: ModelGeometry {
            total_params: 35_000_000_000,
            active_params: 3_000_000_000,
            num_layers: 48,
            hidden_dim: 4096,
            num_kv_heads: 8,
            head_dim: 128,
            num_experts: 128,
            active_experts: 8,
            quantization: WeightQuantization::Bf16,
            quant_group_size: 0,
        },
        training: TrainingConfig {
            lora_rank: 32,
            lora_adapted_projections_per_layer: 4,
            lora_param_bytes: 2,
            optimizer_state_bytes_per_trainable_param: 8,
            micro_batch_size: 1,
            seq_len: 4096,
            kv_cache_bytes_per_elem: 2,
            activation_checkpoint_layers: 4,
            activation_bytes_per_elem: 2,
            activation_expansion_factor: 4,
            runtime_overhead_bytes: 2 * 1024 * 1024 * 1024,
        },
        envelope: ResourceEnvelope {
            memory_cap_bytes: 96 * 1024 * 1024 * 1024,
            available_free_disk_bytes: 200 * 1024 * 1024 * 1024,
            min_free_disk_bytes: DEFAULT_MIN_FREE_DISK_BYTES,
            active_param_min_bps: 500,
            active_param_max_bps: 2000,
        },
        mixture: TargetMixture {
            rust_bps: 2000,
            ptx_bps: 2000,
            asm_bps: 2000,
            rattle_bps: 2000,
            lean_bps: 2000,
        },
        train_digests: base_train,
        sealed_eval_digests: base_sealed,
    };

    vec![int4_40g, nf4_40g, bf16_96g]
}

/// Frozen expected `(plan_id, total_bytes, sha256_hex)` tuples for `golden_scenarios()`.
pub const GOLDEN_DIGESTS: [(&str, u64, &str); 3] = [
    (
        "qwen4-35b-a3b-int4-qlora-40g",
        22_039_852_408,
        "5c9ced4efea17be2df642556150e74fb9d0d347982a818829ba519ed01a7a80f",
    ),
    (
        "qwen4-35b-a3b-nf4-qlora-40g",
        26_797_808_688,
        "4a55e692eb3c73b66b0f653770433430d45fb1e37bad46f1d6e215544e400ecb",
    ),
    (
        "qwen4-35b-a3b-bf16-lora-96g",
        73_992_977_408,
        "937db4f49f74b05c8ef287bcf59067629853b1c44351bc8d6731ca1f623a5136",
    ),
];

/// Validates all frozen golden scenarios and internal fail-closed invariants.
pub fn verify_all() -> Result<Vec<ValidationReceipt>, ValidationError> {
    let scenarios = golden_scenarios();
    if scenarios.len() != GOLDEN_DIGESTS.len() {
        return Err(ValidationError::VerificationFailed(
            "golden scenario count mismatch",
        ));
    }

    let mut receipts = Vec::with_capacity(scenarios.len());
    for (plan, (expected_id, expected_bytes, expected_sha)) in
        scenarios.iter().zip(GOLDEN_DIGESTS.iter())
    {
        let receipt = validate_plan(plan)?;
        if receipt.plan_id() != *expected_id {
            return Err(ValidationError::VerificationFailed(
                "golden plan_id mismatch",
            ));
        }
        if receipt.memory().total_bytes != *expected_bytes {
            return Err(ValidationError::VerificationFailed(
                "golden total_bytes mismatch",
            ));
        }
        if receipt.sha256_hex() != *expected_sha {
            return Err(ValidationError::VerificationFailed(
                "golden sha256 digest mismatch",
            ));
        }
        receipts.push(receipt);
    }

    // Fail-closed self-check: BF16 35B weights must fail against a 40 GiB cap.
    let mut over_cap = scenarios[2].clone();
    over_cap.envelope.memory_cap_bytes = DEFAULT_MEMORY_CAP_BYTES;
    if !matches!(
        validate_plan(&over_cap),
        Err(ValidationError::MemoryCapExceeded { .. })
    ) {
        return Err(ValidationError::VerificationFailed(
            "BF16 35B must fail against 40 GiB cap",
        ));
    }

    // Fail-closed self-check: contaminated sealed split must fail.
    let mut contaminated = scenarios[0].clone();
    let leaked = contaminated.sealed_eval_digests[0].clone();
    contaminated.train_digests.push(leaked);
    if !matches!(
        validate_plan(&contaminated),
        Err(ValidationError::SealedSplitContamination { .. })
    ) {
        return Err(ValidationError::VerificationFailed(
            "sealed-split contamination must fail",
        ));
    }

    Ok(receipts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_plan() -> PreRegistrationPlan {
        golden_scenarios().remove(0)
    }

    #[test]
    fn sha256_matches_fips_180_4_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn int4_accounting_is_exact() {
        let plan = sample_plan();
        let mem = compute_memory_breakdown(&plan.geometry, &plan.training).expect("valid");
        assert_eq!(mem.weight_bytes, 18_046_875_000);
        assert_eq!(mem.lora_trainable_params, 50_331_648);
        assert_eq!(mem.lora_adapter_bytes, 100_663_296);
        assert_eq!(mem.optimizer_state_bytes, 402_653_184);
        assert_eq!(mem.kv_cache_bytes, 805_306_368);
        assert_eq!(mem.activation_bytes, 536_870_912);
        assert_eq!(mem.runtime_overhead_bytes, 2_147_483_648);
        assert_eq!(mem.total_bytes, 22_039_852_408);
    }

    #[test]
    fn nf4_and_fp16_accounting_are_exact() {
        let mut plan = sample_plan();
        plan.geometry.quantization = WeightQuantization::Nf4;
        plan.geometry.quant_group_size = 64;
        let nf4 = compute_memory_breakdown(&plan.geometry, &plan.training).expect("valid nf4");
        assert_eq!(nf4.weight_bytes, 18_593_750_064);

        plan.geometry.quantization = WeightQuantization::Fp16;
        plan.geometry.quant_group_size = 0;
        let fp16 = compute_memory_breakdown(&plan.geometry, &plan.training).expect("valid fp16");
        assert_eq!(fp16.weight_bytes, 70_000_000_000);
    }

    #[test]
    fn rejects_memory_cap_exceeded() {
        let mut plan = sample_plan();
        plan.envelope.memory_cap_bytes = 20_000_000_000;
        let err = validate_plan(&plan).unwrap_err();
        assert!(matches!(
            err,
            ValidationError::MemoryCapExceeded {
                required_bytes: 22_039_852_408,
                cap_bytes: 20_000_000_000,
            }
        ));
    }

    #[test]
    fn rejects_insufficient_free_disk() {
        let mut plan = sample_plan();
        plan.envelope.available_free_disk_bytes = DEFAULT_MIN_FREE_DISK_BYTES - 1;
        let err = validate_plan(&plan).unwrap_err();
        assert!(matches!(err, ValidationError::InsufficientFreeDisk { .. }));
    }

    #[test]
    fn accepts_exact_boundary_memory_and_disk() {
        let mut plan = sample_plan();
        plan.envelope.memory_cap_bytes = 22_039_852_408;
        plan.envelope.available_free_disk_bytes = DEFAULT_MIN_FREE_DISK_BYTES;
        let receipt = validate_plan(&plan).expect("exact boundaries pass");
        assert_eq!(receipt.memory_headroom_bytes(), 0);
        assert_eq!(receipt.disk_headroom_bytes(), 0);
    }

    #[test]
    fn rejects_arithmetic_overflow() {
        let mut plan = sample_plan();
        plan.geometry.total_params = u64::MAX;
        plan.geometry.quantization = WeightQuantization::Bf16;
        plan.geometry.quant_group_size = 0;
        let err = compute_memory_breakdown(&plan.geometry, &plan.training).unwrap_err();
        assert_eq!(
            err,
            ValidationError::ArithmeticOverflow {
                field: "weight_bytes"
            }
        );
    }

    #[test]
    fn rejects_zero_and_invalid_dimensions() {
        let mut p1 = sample_plan();
        p1.geometry.num_layers = 0;
        assert!(matches!(
            validate_plan(&p1),
            Err(ValidationError::InvalidParameter {
                field: "num_layers",
                ..
            })
        ));

        let mut p2 = sample_plan();
        p2.geometry.active_experts = p2.geometry.num_experts + 1;
        assert!(matches!(
            validate_plan(&p2),
            Err(ValidationError::InvalidParameter {
                field: "active_experts",
                ..
            })
        ));

        let mut p3 = sample_plan();
        p3.geometry.quant_group_size = 8;
        assert!(matches!(
            validate_plan(&p3),
            Err(ValidationError::InvalidParameter {
                field: "quant_group_size",
                ..
            })
        ));

        let mut p4 = sample_plan();
        p4.geometry.quantization = WeightQuantization::Bf16;
        p4.geometry.quant_group_size = 128;
        assert!(matches!(
            validate_plan(&p4),
            Err(ValidationError::InvalidParameter {
                field: "quant_group_size",
                ..
            })
        ));
    }

    #[test]
    fn rejects_out_of_range_active_param_ratio() {
        let mut plan = sample_plan();
        plan.geometry.active_params = 1_000_000_000; // 285 bps < 500 bps
        assert!(matches!(
            validate_plan(&plan),
            Err(ValidationError::ActiveParamRatioOutOfRange { .. })
        ));

        let mut plan_hi = sample_plan();
        plan_hi.geometry.active_params = 10_000_000_000; // 2857 bps > 2000 bps
        assert!(matches!(
            validate_plan(&plan_hi),
            Err(ValidationError::ActiveParamRatioOutOfRange { .. })
        ));
    }

    #[test]
    fn rejects_invalid_cot_mixture_sum_and_zero_target() {
        let mut zero_lean = sample_plan();
        zero_lean.mixture.lean_bps = 0;
        zero_lean.mixture.rust_bps = 4500;
        assert_eq!(
            validate_plan(&zero_lean).unwrap_err(),
            ValidationError::ZeroTargetShare { target: "lean" }
        );

        let mut bad_sum = sample_plan();
        bad_sum.mixture.ptx_bps = 2001;
        assert_eq!(
            validate_plan(&bad_sum).unwrap_err(),
            ValidationError::MixtureSumMismatch { sum_bps: 10_001 }
        );
    }

    #[test]
    fn rejects_sealed_split_contamination() {
        let mut plan = sample_plan();
        let leaked = plan.sealed_eval_digests[2].clone();
        plan.train_digests.push(leaked.clone());
        assert_eq!(
            validate_plan(&plan).unwrap_err(),
            ValidationError::SealedSplitContamination { digest: leaked }
        );
    }

    #[test]
    fn rejects_empty_invalid_and_duplicate_split_digests() {
        let mut empty = sample_plan();
        empty.sealed_eval_digests.clear();
        assert_eq!(
            validate_plan(&empty).unwrap_err(),
            ValidationError::EmptySplit {
                split: "sealed_eval_digests"
            }
        );

        let mut bad_hex = sample_plan();
        bad_hex.train_digests[0] = "ABCD".repeat(16);
        assert_eq!(
            validate_plan(&bad_hex).unwrap_err(),
            ValidationError::InvalidDigest {
                split: "train_digests",
                index: 0
            }
        );

        let mut dup = sample_plan();
        let first = dup.train_digests[0].clone();
        dup.train_digests.push(first.clone());
        assert_eq!(
            validate_plan(&dup).unwrap_err(),
            ValidationError::DuplicateSplitDigest {
                split: "train_digests",
                digest: first
            }
        );
    }

    #[test]
    fn receipt_digest_is_independent_of_split_input_order() {
        let plan_a = sample_plan();
        let mut plan_b = sample_plan();
        plan_b.train_digests.reverse();
        plan_b.sealed_eval_digests.reverse();

        let rec_a = validate_plan(&plan_a).expect("valid a");
        let rec_b = validate_plan(&plan_b).expect("valid b");
        assert_eq!(rec_a.sha256_hex(), rec_b.sha256_hex());
        assert_eq!(
            rec_a.render_json().expect("json a"),
            rec_b.render_json().expect("json b")
        );
    }

    #[test]
    fn json_neutralizes_c0_del_c1_ls_ps_and_bidi_controls() {
        let mut plan = sample_plan();
        plan.plan_id = "id-\u{0000}\u{001f}\u{007f}\u{0085}\u{2028}\u{2029}\u{202e}\u{2066}\"\\-ok"
            .to_string();
        let receipt = validate_plan(&plan).expect("valid escaped id");
        let json = receipt.render_json().expect("json");
        assert!(json.contains("\\u0000"));
        assert!(json.contains("\\u001f"));
        assert!(json.contains("\\u007f"));
        assert!(json.contains("\\u0085"));
        assert!(json.contains("\\u2028"));
        assert!(json.contains("\\u2029"));
        assert!(json.contains("\\u202e"));
        assert!(json.contains("\\u2066"));
        assert!(json.contains("\\\"\\\\-ok"));
        assert!(!json.contains('\u{2028}'));
        assert!(!json.contains('\u{202e}'));
    }

    #[test]
    fn rejects_receipt_exceeding_byte_budget() {
        let plan = sample_plan();
        let err = validate_plan_bounded(&plan, 128).unwrap_err();
        assert_eq!(err, ValidationError::ReceiptTooLarge { limit: 128 });
    }

    #[test]
    fn rejects_invalid_identifiers() {
        let mut empty = sample_plan();
        empty.plan_id.clear();
        assert!(matches!(
            validate_plan(&empty),
            Err(ValidationError::InvalidIdentifier {
                field: "plan_id",
                ..
            })
        ));

        let mut padded = sample_plan();
        padded.model_id = " qwen4-35b-a3b".to_string();
        assert!(matches!(
            validate_plan(&padded),
            Err(ValidationError::InvalidIdentifier {
                field: "model_id",
                ..
            })
        ));

        let mut too_long = sample_plan();
        too_long.plan_id = "a".repeat(MAX_ID_LEN + 1);
        assert!(matches!(
            validate_plan(&too_long),
            Err(ValidationError::InvalidIdentifier {
                field: "plan_id",
                ..
            })
        ));
    }

    #[test]
    fn golden_scenarios_verify_all_passes() {
        let receipts = verify_all().expect("golden scenarios must verify");
        assert_eq!(receipts.len(), 3);
        for r in &receipts {
            let json = r.render_json().expect("render");
            assert!(json.len() <= MAX_RECEIPT_BYTES);
            assert!(json.starts_with('{') && json.ends_with('}'));
        }
    }
}
