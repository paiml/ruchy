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

/// Cryptographic receipt emitted exclusively by `ruchy prove` after Lean 4.37.1 exit 0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProofReceipt {
    pub obligation_id: String,
    pub ir_sha256_hex: String,
    pub lean_source_sha256_hex: String,
    pub zero_sorry_verified: bool,
    pub zero_mathlib_verified: bool,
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
    /// Deterministic canonical serialization for cryptographic `ProofReceipt` binding.
    pub fn canonical_bytes(&self) -> Vec<u8> {
        let mut s = String::new();
        let _ = writeln!(s, "ruchy-kernel-ir/v1");
        let _ = writeln!(s, "name={}", self.name);
        let _ = writeln!(s, "dtype={}", self.dtype.as_str());
        let _ = writeln!(
            s,
            "tile={}x{}x{}:warps={}:smem={}",
            self.tile.block_m,
            self.tile.block_n,
            self.tile.block_k,
            self.tile.num_warps,
            self.tile.shared_mem_bytes
        );
        for op in &self.ops {
            let _ = writeln!(s, "op={op:?}");
        }
        for ob in &self.obligations {
            let _ = writeln!(
                s,
                "ob={}:{}:{}",
                ob.obligation_id, ob.lean_theorem, ob.enables_bounds_elision
            );
        }
        for (k, v) in &self.attributes {
            let _ = writeln!(s, "attr={k}={v}");
        }
        s.into_bytes()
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
                && r.ir_sha256_hex == expected_hash
                && !r.lean_source_sha256_hex.is_empty()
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
        assert_eq!(
            verify_elision_receipts(&ir, &[]),
            Err(EmitError::UnprovedBoundsElision {
                obligation_id: "PV-RUCHY-ML-004".to_string()
            })
        );

        // Receipt with wrong IR hash must fail
        let bad_hash = ProofReceipt {
            obligation_id: "PV-RUCHY-ML-004".to_string(),
            ir_sha256_hex: "0000".to_string(),
            lean_source_sha256_hex: "abcd".to_string(),
            zero_sorry_verified: true,
            zero_mathlib_verified: true,
        };
        assert!(verify_elision_receipts(&ir, &[bad_hash]).is_err());

        // Receipt with zero_sorry_verified=false must fail
        let bad_sorry = ProofReceipt {
            obligation_id: "PV-RUCHY-ML-004".to_string(),
            ir_sha256_hex: ir.canonical_sha256_hex(),
            lean_source_sha256_hex: "abcd".to_string(),
            zero_sorry_verified: false,
            zero_mathlib_verified: true,
        };
        assert!(verify_elision_receipts(&ir, &[bad_sorry]).is_err());

        // Verified receipt succeeds
        let good = ProofReceipt {
            obligation_id: "PV-RUCHY-ML-004".to_string(),
            ir_sha256_hex: ir.canonical_sha256_hex(),
            lean_source_sha256_hex: "abcd".to_string(),
            zero_sorry_verified: true,
            zero_mathlib_verified: true,
        };
        assert_eq!(verify_elision_receipts(&ir, &[good]), Ok(()));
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
