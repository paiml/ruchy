//! GH-458 & `RUCHY-GPU-001` (`PV-RUCHY-ML-003` / `PV-RUCHY-ML-004`):
//! Typed std-only GPU Kernel IR, proof-gated bounds-elision receipts, and
//! deterministic emitter/parity trait contracts ready for v5.22 PTX/WGSL lowering.
//! Zero third-party crates, zero `unsafe`.

use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Scalar element types supported across GPU/SIMD fusion passes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScalarDtype {
    F64,
    F32,
    Bf16,
    Fp8E4M3,
    U32,
    I32,
}

impl ScalarDtype {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::F64 => "f64",
            Self::F32 => "f32",
            Self::Bf16 => "bf16",
            Self::Fp8E4M3 => "fp8_e4m3",
            Self::U32 => "u32",
            Self::I32 => "i32",
        }
    }
}

/// GPU/accelerator memory hierarchy spaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MemSpace {
    Global,
    Shared,
    Register,
}

/// Block/warp/shared-memory tiling specification for a kernel launch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TileSpec {
    pub block_m: u32,
    pub block_n: u32,
    pub block_k: u32,
    pub num_warps: u32,
    pub shared_mem_bytes: u32,
}

impl TileSpec {
    /// Enforce non-zero tile dimensions and warp count.
    pub fn validate(&self) -> Result<(), EmitError> {
        if self.block_m == 0 || self.block_n == 0 || self.block_k == 0 || self.num_warps == 0 {
            return Err(EmitError::InvalidTileSpec {
                detail: format!(
                    "tile dimensions and num_warps must be > 0 (got {}x{}x{}, warps={})",
                    self.block_m, self.block_n, self.block_k, self.num_warps
                ),
            });
        }
        Ok(())
    }
}

/// Shared fusion primitives extending `GH-458` across inference & training kernels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FusionOp {
    RmsNorm { eps_bits: u32 },
    RotaryEmbed { head_dim: u32 },
    QkNorm { eps_bits: u32 },
    SwiGlu,
    CausalGdnStep { chunk_size: u32 },
    OnlineSoftmaxTile { causal: bool, doc_masked: bool },
    NewtonSchulzStep { poly_step: u8 },
    TreeReduceSum,
    TreeReduceMax,
}

impl FusionOp {
    fn write_canonical(&self, out: &mut Vec<u8>) {
        match self {
            Self::RmsNorm { eps_bits } => {
                let _ = std::io::Write::write_fmt(out, format_args!("op:rms_norm:{eps_bits}\n"));
            }
            Self::RotaryEmbed { head_dim } => {
                let _ =
                    std::io::Write::write_fmt(out, format_args!("op:rotary_embed:{head_dim}\n"));
            }
            Self::QkNorm { eps_bits } => {
                let _ = std::io::Write::write_fmt(out, format_args!("op:qk_norm:{eps_bits}\n"));
            }
            Self::SwiGlu => out.extend_from_slice(b"op:swiglu\n"),
            Self::CausalGdnStep { chunk_size } => {
                let _ = std::io::Write::write_fmt(
                    out,
                    format_args!("op:causal_gdn_step:{chunk_size}\n"),
                );
            }
            Self::OnlineSoftmaxTile { causal, doc_masked } => {
                let _ = std::io::Write::write_fmt(
                    out,
                    format_args!(
                        "op:online_softmax_tile:{}:{}\n",
                        u8::from(*causal),
                        u8::from(*doc_masked)
                    ),
                );
            }
            Self::NewtonSchulzStep { poly_step } => {
                let _ = std::io::Write::write_fmt(
                    out,
                    format_args!("op:newton_schulz_step:{poly_step}\n"),
                );
            }
            Self::TreeReduceSum => out.extend_from_slice(b"op:tree_reduce_sum\n"),
            Self::TreeReduceMax => out.extend_from_slice(b"op:tree_reduce_max\n"),
        }
    }
}

/// Proof obligation attached to a kernel IR (e.g., `PV-RUCHY-ML-004` tile bounds).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProofObligationNode {
    pub obligation_id: String,
    pub lean_theorem: String,
    pub enables_bounds_elision: bool,
}

/// Canonical typed kernel IR consumed by PTX (`sm_89`/`sm_121`) and WGSL emitters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KernelIr {
    pub name: String,
    pub dtype: ScalarDtype,
    pub tile: TileSpec,
    pub ops: Vec<FusionOp>,
    pub obligations: Vec<ProofObligationNode>,
    pub attributes: BTreeMap<String, String>,
}

/// Supported GPU lowering targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuTarget {
    /// NVIDIA RTX 4090 (Ada Lovelace).
    PtxSm89,
    /// NVIDIA GB10 Grace Blackwell (CUDA 13).
    PtxSm121,
    /// WebGPU Compute Shader.
    WgslCompute,
}

/// Check strict 64-character lowercase hex SHA-256 format.
pub fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Cryptographic receipt emitted after Lean 4.37.1 exits 0 with zero `sorry` and zero Mathlib.
/// Fields are private so receipts can only be constructed through the validated constructor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProofReceipt {
    obligation_id: String,
    lean_theorem: String,
    ir_sha256_hex: String,
    lean_source_sha256_hex: String,
    lean_exit_zero: bool,
    zero_sorry_verified: bool,
    zero_mathlib_verified: bool,
}

impl ProofReceipt {
    /// Construct a validated `ProofReceipt` matching `Ruchy.ML.PV004.ProofReceipt`.
    /// Restricted to `pub(crate)` so external callers cannot forge receipts without Lean 4.37.1.
    #[allow(dead_code)]
    pub(crate) fn from_lean_verification(
        obligation_id: String,
        lean_theorem: String,
        ir_sha256_hex: String,
        lean_source_sha256_hex: String,
        lean_exit_zero: bool,
        zero_sorry_verified: bool,
        zero_mathlib_verified: bool,
    ) -> Result<Self, EmitError> {
        if obligation_id.trim().is_empty()
            || lean_theorem.trim().is_empty()
            || !lean_exit_zero
            || !zero_sorry_verified
            || !zero_mathlib_verified
            || !is_sha256_hex(&ir_sha256_hex)
            || !is_sha256_hex(&lean_source_sha256_hex)
        {
            return Err(EmitError::UnprovedBoundsElision { obligation_id });
        }
        Ok(Self {
            obligation_id,
            lean_theorem,
            ir_sha256_hex,
            lean_source_sha256_hex,
            lean_exit_zero,
            zero_sorry_verified,
            zero_mathlib_verified,
        })
    }

    pub fn obligation_id(&self) -> &str {
        &self.obligation_id
    }

    pub fn lean_theorem(&self) -> &str {
        &self.lean_theorem
    }

    pub fn ir_sha256_hex(&self) -> &str {
        &self.ir_sha256_hex
    }

    pub fn lean_source_sha256_hex(&self) -> &str {
        &self.lean_source_sha256_hex
    }

    pub fn lean_exit_zero(&self) -> bool {
        self.lean_exit_zero
    }

    pub fn zero_sorry_verified(&self) -> bool {
        self.zero_sorry_verified
    }

    pub fn zero_mathlib_verified(&self) -> bool {
        self.zero_mathlib_verified
    }
}

/// Emitted PTX or WGSL kernel text with provenance flags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmittedKernel {
    pub target: GpuTarget,
    pub entry_point: String,
    pub source_text: String,
    pub bounds_checks_elided: bool,
    pub estimated_regs_per_thread: u32,
}

/// Fail-closed emission errors (`PV-RUCHY-ML-004`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmitError {
    UnprovedBoundsElision { obligation_id: String },
    SharedMemoryBudgetExceeded { requested: u32, limit: u32 },
    InvalidTileSpec { detail: String },
    UnsupportedOpForTarget { target: GpuTarget, detail: String },
}

/// Zero-dependency GPU emitter contract.
pub trait GpuEmitter {
    fn target(&self) -> GpuTarget;

    /// Emits PTX or WGSL directly from `KernelIr`.
    /// If `elide_bounds` is true, every obligation with `enables_bounds_elision`
    /// MUST have a matching verified `ProofReceipt` or emit fails with `UnprovedBoundsElision`.
    fn emit(
        &self,
        ir: &KernelIr,
        receipts: &[ProofReceipt],
        elide_bounds: bool,
    ) -> Result<EmittedKernel, EmitError>;
}

/// 5-way deterministic parity summary (`VM == JIT == WASM == Rust == GPU`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParityMetrics {
    pub vm_vs_jit_max_ulp: u64,
    pub vm_vs_wasm_max_ulp: u64,
    pub vm_vs_rust_max_ulp: u64,
    pub vm_vs_gpu_max_rel_err: f64,
    pub gpu_deterministic_replay: bool,
}

/// Oracle contract verifying 5-way parity for an emitted GPU kernel.
pub trait ParityOracle {
    fn run_5way_parity(
        &self,
        ir: &KernelIr,
        kernel: &EmittedKernel,
        seed: u64,
    ) -> Result<ParityMetrics, String>;
}

impl KernelIr {
    /// Deterministic, length-prefixed canonical serialization for cryptographic `ProofReceipt` binding.
    pub fn canonical_bytes(&self) -> Vec<u8> {
        fn push_lp(out: &mut Vec<u8>, tag: &str, val: &str) {
            out.extend_from_slice(tag.as_bytes());
            out.push(b':');
            out.extend_from_slice(val.len().to_string().as_bytes());
            out.push(b':');
            out.extend_from_slice(val.as_bytes());
            out.push(b'\n');
        }
        let mut out = Vec::new();
        out.extend_from_slice(b"ruchy-kernel-ir/v1\n");
        push_lp(&mut out, "name", &self.name);
        push_lp(&mut out, "dtype", self.dtype.as_str());
        let _ = std::io::Write::write_fmt(
            &mut out,
            format_args!(
                "tile={}x{}x{}:warps={}:smem={}\nops={}\n",
                self.tile.block_m,
                self.tile.block_n,
                self.tile.block_k,
                self.tile.num_warps,
                self.tile.shared_mem_bytes,
                self.ops.len()
            ),
        );
        for op in &self.ops {
            op.write_canonical(&mut out);
        }
        let mut obs: Vec<&ProofObligationNode> = self.obligations.iter().collect();
        obs.sort_by(|a, b| {
            a.obligation_id
                .cmp(&b.obligation_id)
                .then_with(|| a.lean_theorem.cmp(&b.lean_theorem))
                .then_with(|| a.enables_bounds_elision.cmp(&b.enables_bounds_elision))
        });
        let _ = std::io::Write::write_fmt(&mut out, format_args!("obligations={}\n", obs.len()));
        for ob in obs {
            push_lp(&mut out, "ob_id", &ob.obligation_id);
            push_lp(&mut out, "ob_thm", &ob.lean_theorem);
            let _ = std::io::Write::write_fmt(
                &mut out,
                format_args!("ob_elide={}\n", u8::from(ob.enables_bounds_elision)),
            );
        }
        let _ =
            std::io::Write::write_fmt(&mut out, format_args!("attrs={}\n", self.attributes.len()));
        for (k, v) in &self.attributes {
            push_lp(&mut out, "attr_k", k);
            push_lp(&mut out, "attr_v", v);
        }
        out
    }

    /// FIPS SHA-256 hex digest of this `KernelIr`.
    pub fn canonical_sha256_hex(&self) -> String {
        let bytes = self.canonical_bytes();
        let digest = crate::lean::sha256(&bytes);
        let mut hex = String::with_capacity(64);
        for b in digest {
            let _ = write!(hex, "{b:02x}");
        }
        hex
    }

    /// Fail-closed shared-memory budget check.
    pub fn validate_shared_memory(&self, limit_bytes: u32) -> Result<(), EmitError> {
        if self.tile.shared_mem_bytes > limit_bytes {
            return Err(EmitError::SharedMemoryBudgetExceeded {
                requested: self.tile.shared_mem_bytes,
                limit: limit_bytes,
            });
        }
        Ok(())
    }
}

/// Enforce `PV-RUCHY-ML-004` fail-closed: bounds elision is permitted ONLY when
/// every `enables_bounds_elision` obligation has a verified receipt bound to this
/// exact `KernelIr` SHA-256 digest with zero `sorry` and zero Mathlib.
pub fn verify_elision_receipts(ir: &KernelIr, receipts: &[ProofReceipt]) -> Result<(), EmitError> {
    ir.tile.validate()?;
    let expected_hash = ir.canonical_sha256_hex();
    let elision_obs: Vec<&ProofObligationNode> = ir
        .obligations
        .iter()
        .filter(|o| o.enables_bounds_elision)
        .collect();
    if elision_obs.is_empty() {
        return Err(EmitError::UnprovedBoundsElision {
            obligation_id: "<none declared>".to_string(),
        });
    }
    for ob in elision_obs {
        let matched = receipts.iter().any(|r| {
            r.obligation_id == ob.obligation_id
                && r.lean_theorem == ob.lean_theorem
                && r.ir_sha256_hex == expected_hash
                && is_sha256_hex(&r.lean_source_sha256_hex)
                && r.lean_exit_zero
                && r.zero_sorry_verified
                && r.zero_mathlib_verified
        });
        if !matched {
            return Err(EmitError::UnprovedBoundsElision {
                obligation_id: ob.obligation_id.clone(),
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_kernel() -> KernelIr {
        let mut attributes = BTreeMap::new();
        attributes.insert("arch".to_string(), "sm_89".to_string());
        KernelIr {
            name: "fused_rmsnorm_rope_qknorm".to_string(),
            dtype: ScalarDtype::Bf16,
            tile: TileSpec {
                block_m: 64,
                block_n: 64,
                block_k: 32,
                num_warps: 4,
                shared_mem_bytes: 16_384,
            },
            ops: vec![
                FusionOp::RmsNorm {
                    eps_bits: 1e-6f32.to_bits(),
                },
                FusionOp::RotaryEmbed { head_dim: 128 },
                FusionOp::QkNorm {
                    eps_bits: 1e-6f32.to_bits(),
                },
                FusionOp::SwiGlu,
                FusionOp::CausalGdnStep { chunk_size: 64 },
                FusionOp::OnlineSoftmaxTile {
                    causal: true,
                    doc_masked: true,
                },
                FusionOp::NewtonSchulzStep { poly_step: 5 },
                FusionOp::TreeReduceSum,
                FusionOp::TreeReduceMax,
            ],
            obligations: vec![ProofObligationNode {
                obligation_id: "PV-RUCHY-ML-004".to_string(),
                lean_theorem: "Ruchy.ML.PV004.thread_index_in_bounds".to_string(),
                enables_bounds_elision: true,
            }],
            attributes,
        }
    }

    #[test]
    fn pv004_unproved_bounds_elision_fails_closed() {
        let ir = sample_kernel();
        let valid_lean_sha = "a".repeat(64);
        let ir_sha = ir.canonical_sha256_hex();

        assert_eq!(
            verify_elision_receipts(&ir, &[]),
            Err(EmitError::UnprovedBoundsElision {
                obligation_id: "PV-RUCHY-ML-004".to_string()
            })
        );

        // Non-hex / short SHA-256 rejected by constructor
        assert!(ProofReceipt::from_lean_verification(
            "PV-RUCHY-ML-004".to_string(),
            "Ruchy.ML.PV004.thread_index_in_bounds".to_string(),
            ir_sha.clone(),
            "abcd".to_string(),
            true,
            true,
            true,
        )
        .is_err());

        // lean_exit_zero=false or zero_sorry_verified=false rejected by constructor
        assert!(ProofReceipt::from_lean_verification(
            "PV-RUCHY-ML-004".to_string(),
            "Ruchy.ML.PV004.thread_index_in_bounds".to_string(),
            ir_sha.clone(),
            valid_lean_sha.clone(),
            false,
            true,
            true,
        )
        .is_err());
        assert!(ProofReceipt::from_lean_verification(
            "PV-RUCHY-ML-004".to_string(),
            "Ruchy.ML.PV004.thread_index_in_bounds".to_string(),
            ir_sha.clone(),
            valid_lean_sha.clone(),
            true,
            false,
            true,
        )
        .is_err());

        // Wrong IR hash rejected by verify_elision_receipts
        let wrong_ir = ProofReceipt::from_lean_verification(
            "PV-RUCHY-ML-004".to_string(),
            "Ruchy.ML.PV004.thread_index_in_bounds".to_string(),
            "0".repeat(64),
            valid_lean_sha.clone(),
            true,
            true,
            true,
        )
        .expect("syntactically valid receipt");
        assert!(verify_elision_receipts(&ir, &[wrong_ir]).is_err());

        // Wrong lean_theorem rejected by verify_elision_receipts
        let wrong_thm = ProofReceipt::from_lean_verification(
            "PV-RUCHY-ML-004".to_string(),
            "Ruchy.ML.PV004.other_theorem".to_string(),
            ir_sha.clone(),
            valid_lean_sha.clone(),
            true,
            true,
            true,
        )
        .expect("syntactically valid receipt");
        assert!(verify_elision_receipts(&ir, &[wrong_thm]).is_err());

        // Verified receipt succeeds
        let good = ProofReceipt::from_lean_verification(
            "PV-RUCHY-ML-004".to_string(),
            "Ruchy.ML.PV004.thread_index_in_bounds".to_string(),
            ir_sha,
            valid_lean_sha,
            true,
            true,
            true,
        )
        .expect("verified receipt");
        assert_eq!(verify_elision_receipts(&ir, &[good]), Ok(()));
    }

    #[test]
    fn canonical_bytes_and_tile_spec_validation() {
        let mut a = sample_kernel();
        let mut b = sample_kernel();
        a.attributes.clear();
        b.attributes.clear();
        a.attributes.insert("a=b".to_string(), "c".to_string());
        b.attributes.insert("a".to_string(), "b=c".to_string());
        assert_ne!(a.canonical_bytes(), b.canonical_bytes());
        assert_ne!(a.canonical_sha256_hex(), b.canonical_sha256_hex());

        assert!(a.tile.validate().is_ok());
        a.tile.block_k = 0;
        assert!(matches!(
            a.tile.validate(),
            Err(EmitError::InvalidTileSpec { .. })
        ));
        assert!(matches!(
            verify_elision_receipts(&a, &[]),
            Err(EmitError::InvalidTileSpec { .. })
        ));
    }

    #[test]
    fn shared_memory_budget_check_enforced() {
        let ir = sample_kernel();
        assert_eq!(ir.validate_shared_memory(49_152), Ok(()));
        assert_eq!(
            ir.validate_shared_memory(8_192),
            Err(EmitError::SharedMemoryBudgetExceeded {
                requested: 16_384,
                limit: 8_192
            })
        );
    }
}
