# `aprender` Hot-Kernel Parity and Benchmark Harness

Standalone, zero-dependency Rust package implementing the seven prioritized
`aprender` hot-kernel targets tracked in issue `#774`, together with whole-slice
parity verification and a counterbalanced AB/BA timing harness.

## Prioritized Hot-Kernel Targets

| # | Kernel | Signature | Notes |
|---|--------|-----------|-------|
| 1 | `dot` | `dot(a: &[f32], b: &[f32]) -> Result<f32, KernelError>` | Length-checked inner product |
| 2 | `argmax` | `argmax(x: &[f32]) -> Result<Option<usize>, KernelError>` | Deterministic NaN error & earliest-index tie-breaking |
| 3 | `cosine` | `cosine(a: &[f32], b: &[f32]) -> Result<f32, KernelError>` | Length-checked cosine similarity; zero-norm returns `0.0` |
| 4 | `axpy` | `axpy(alpha: f32, x: &[f32], y: &mut [f32]) -> Result<(), KernelError>` | In-place `y[i] += alpha * x[i]`, length-checked before mutation |
| 5 | `softmax` | `softmax(x: &mut [f32]) -> Result<(), KernelError>` | Numerically stable max-subtracted exp + normalize; validated before mutation |
| 6 | `rmsnorm` | `rmsnorm(x: &[f32], weight: &[f32], eps: f32, out: &mut [f32]) -> Result<(), KernelError>` | RMS normalization; lengths and `eps` validated before mutation |
| 7 | `q4k_dot` | `q4k_dot(q4_nibbles: &[u8], scales: &[f32], x: &[f32]) -> Result<f32, KernelError>` | 32-element block 4-bit quantized dot product with explicit dimension checks |

## Adoption Blockers Addressed

1. **Whole-slice `&mut [f32]` output and error-immutability verification**:
   `axpy`, `softmax`, and `rmsnorm` validate all dimensions and preconditions
   before mutating any element. The parity harness verifies both whole-slice
   output equivalence and bit-exact immutability of destination slices when an
   error is returned.
2. **Safe-fallback FMA gating (`fma_safe`)**:
   Candidate kernels route fused multiply-add operations through `fma_safe`,
   which emits `mul_add` only when hardware FMA is enabled (`fma` on x86/x86_64
   or `neon` on arm64) and falls back to `a * b + c` otherwise, avoiding slow
   scalar `libm::fmaf` calls.
3. **Short-slice (`<= 31`) dispatch fast path**:
   All six variable-length candidate kernels (`dot`, `argmax`, `cosine`,
   `axpy`, `softmax`, `rmsnorm`) branch directly to a low-overhead scalar fast
   path for slices of length `<= 31` (`SHORT_SLICE_THRESHOLD`), avoiding
   unrolled loop setup overhead on small inputs. `q4k_dot` operates on
   32-element quantized blocks (`0` returns `0.0`; non-multiples of 32 return
   `InvalidBlockDimension`).

## Verification and Benchmarking

Run unit tests and parity checks:

```bash
cargo test
cargo run -- --verify-only
```

Run the counterbalanced AB/BA timing harness (interleaved AB and BA pairs with
warmup, median nanoseconds, and speedup ratios):

```bash
cargo run --release -- --bench
```

Run the repository zero-Python structural verifier:

```bash
ruchy run scripts/verify-aprender-hot-kernels.ruchy -- --self-test
ruchy run scripts/verify-aprender-hot-kernels.ruchy -- --check
```
