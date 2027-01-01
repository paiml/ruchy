# Expressibility and Blocker Audit of Dependency-Free `aprender` Leaf Crates

This guide records the measured `ruchy replace` expressibility and blocker
inventory across all five dependency-free `aprender` leaf crates tracked in
`allowlist.txt` (`aprender-fft`, `aprender-rand`, `aprender-solve`,
`aprender-sparse`, and `aprender-tensor`), fulfilling the third checklist item
of issue `#678`:

> *After that, for other projects: profile first, then report which hot paths
> Ruchy can express and what is missing, before any speed is promised.*

> **No-unprofiled-speed-promise policy:** This audit reports static
> expressibility and concrete language/tool blockers only. **No unprofiled
> speed promise is made for any crate or function listed below.** Aside from
> the completed `aprender-fft` pilot (`sin_small` / `cos_small` in `trig.rs`),
> every candidate hot path must be profiled on a quiet host before any
> performance claim or replacement is proposed.

## 1. Audit Scope and Classification Rules

Every production (non-test) Rust `fn` declaration in the `src/` directory of
each crate was inspected (excluding `#[cfg(test)]` modules and dedicated test
files `tests.rs`, `bsr_new_5632_tests.rs`, and `contract_tests.rs`).

Classification follows the exact signature requirements enforced by
`ruchy replace` (`src/replace/source.rs`):

- A function is **`expressible_now`** only if it is a free (top-level) `fn`,
  not `async` or `extern`, has no generic type parameters or lifetimes, returns
  a value (`-> ...`), takes no `self` parameter, and uses only the nine
  supported scalar types (`f64`, `f32`, `i64`, `u64`, `u32`, `u16`, `u8`,
  `usize`, `bool`) or immutable slices (`&[T]`) of those scalars.
- Functions that fail this check are assigned to a single deterministic primary
  blocker bucket in the following priority order so that
  `expressible_now + blocked_mut_slice + blocked_generics + blocked_other == total_fns`:
  1. **`blocked_mut_slice`**: signature takes at least one mutable slice
     parameter (`&mut [T]`).
  2. **`blocked_generics`**: function declares type parameters/lifetimes
     (`fn name<...>`, `where ...`) or is a method inside a generic
     `impl<...>` block.
  3. **`blocked_other`**: all remaining blockers, including non-generic
     `trait`/`impl` methods (`&self`/`&mut self`), allocating `Vec<T>`
     signatures, `Result`/`Option` returns, custom structs (`Complex`,
     `Tensor`, `FftPlan`), tuples, fixed-size arrays (`[u32; 4]`, `[u64; 4]`),
     and unsupported scalar widths (`u128`, `i32`).

## 2. Measured Inventory

The table below matches `bench/caps/aprender-leaves-audit.tsv` verbatim:

| `crate` | `total_fns` | `expressible_now` | `blocked_mut_slice` | `blocked_generics` | `blocked_other` | `pilot_status` |
|---|---:|---:|---:|---:|---:|---|
| `aprender-fft` | 55 | 3 | 28 | 0 | 24 | `shipped_pilot` |
| `aprender-rand` | 29 | 0 | 10 | 0 | 19 | `audited_profile_first` |
| `aprender-solve` | 55 | 6 | 17 | 0 | 32 | `audited_profile_first` |
| `aprender-sparse` | 97 | 1 | 21 | 41 | 34 | `audited_profile_first` |
| `aprender-tensor` | 36 | 0 | 1 | 0 | 35 | `audited_profile_first` |
| **Total** | **272** | **10** | **77** | **41** | **144** | — |

### Secondary Breakdown of `blocked_other` and `unsafe_or_simd`

Breaking down the 144 `blocked_other` functions by concrete Rust feature:

| Crate | `traits_or_impl` | `alloc_or_vec` | `other` (structs / tuples / arrays / `Result`) | `unsafe_or_simd` (overlap with `blocked_mut_slice`) |
|---|---:|---:|---:|---:|
| `aprender-fft` | 18 | 3 | 3 | 0 |
| `aprender-rand` | 15 | 0 | 4 | 0 |
| `aprender-solve` | 18 | 2 | 12 | 0 |
| `aprender-sparse` | 25 | 3 | 6 | 1 (`ops.rs:spmv_csr_avx2`) |
| `aprender-tensor` | 14 | 5 | 16 | 0 |
| **Total** | **90** | **13** | **41** | **1** |

Note: `aprender-sparse/src/ops.rs:spmv_csr_avx2` is an `unsafe fn` guarded by
`#[target_feature(enable = "avx2,fma")]` using `std::arch::x86_64::*`; because
its signature also takes `y: &mut [f32]`, it is counted under
`blocked_mut_slice` in the primary table above and called out separately here.

## 3. Expressible-Now Functions and Pilot Status

Only **10 of 272** production functions (3.7%) currently satisfy the
`ruchy replace` signature contract:

- **`aprender-fft` (3 functions — `shipped_pilot`)**:
  - `trig.rs:sin_small(x: f64) -> f64` — **completed first `ruchy replace` pilot**.
  - `trig.rs:cos_small(x: f64) -> f64` — **completed first `ruchy replace` pilot**.
  - `stockham.rs:bit_reverse(mut i: usize, bits: u32) -> usize` — pure scalar
    bit-reversal loop; profile first before considering replacement.
- **`aprender-rand` (0 functions — `audited_profile_first`)**:
  - No production function currently matches the `ruchy replace` signature.
    The inner PRNG rounds (`philox4x32_round`, `philox4x32_10`,
    `threefry::mix`, `threefry4x64_20`) use fixed-size arrays (`[u32; 4]`,
    `[u64; 4]`) or tuples (`(u64, u64)`), while bulk generation (`fill_uniform`,
    `fill_normal`) requires `&mut [f32]` and `&mut self`.
- **`aprender-solve` (6 functions — `audited_profile_first`)**:
  - `blas3.rs:dot_row_row(a: &[f32], k: usize, i: usize, j: usize) -> f32`
  - `blas3.rs:dot_rows(a: &[f32], b: &[f32], k: usize, i: usize, j: usize) -> f32`
  - `qr.rs:householder_column_norm(qr: &[f32], k: usize, m: usize, n: usize) -> f64`
  - `blas3.rs:f16_to_f32(h: u16) -> f32` (body uses `f32::from_bits` bit-casting)
  - `blas3.rs:f32_to_f16(f: f32) -> u16` (body uses `f32::to_bits` bit-casting)
  - `blas3.rs:gelu(x: f32) -> f32` (body uses `f32::sqrt` and `f32::tanh`)
- **`aprender-sparse` (1 function — `audited_profile_first`)**:
  - `knn.rs:sq_dist(a: &[f32], b: &[f32]) -> f32` — squared Euclidean distance
    over two `&[f32]` slices; profile first before any replacement claim.
- **`aprender-tensor` (0 functions — `audited_profile_first`)**:
  - No production function matches the `ruchy replace` signature. Contractions
    operate on `&Tensor` / `&mut Tensor` with `Result<Tensor, TensorError>`,
    `Vec<usize>`, `&[char]`, and `HashMap<char, usize>`.

## 4. What Is Missing Before Broad Numeric Adoption

Across all five leaf crates, the measured blockers point to three clear
engineering priorities (aligned with `docs/guides/faster-kernels.md` Section 6):

1. **`&mut [T]` output slices (77 functions, 28.3%)**: the single largest
   numeric-kernel blocker across FFT transforms, RNG buffer fills, BLAS3/LU/QR/SVD
   in-place updates, and sparse SpMV/SpMM kernels.
2. **Methods and generic containers (90 non-generic `trait`/`impl` methods + 41
   generic functions/impls = 131 functions, 48.2%)**: `CsrMatrix<T>`,
   `CooMatrix<T>`, `FftPlan`, `Philox4x32`, `Threefry4x64`, and `Tensor` expose
   their hot paths as methods rather than free functions.
3. **Fixed-size arrays, tuples, and composite scalars (`Complex`, `Result`)**:
   required for `aprender-rand` counter blocks (`[u32; 4]`, `[u64; 4]`) and
   `aprender-fft` complex butterflies (`Complex { re: f32, im: f32 }`).

## 5. Verification

`scripts/verify-aprender-leaves-audit.ruchy` is a fail-closed, zero-Python
(Ruchy + POSIX `awk`) verifier for `bench/caps/aprender-leaves-audit.tsv` and
this guide:

```sh
# Validate the checked-in TSV and guide against all structural and arithmetic invariants
ruchy run scripts/verify-aprender-leaves-audit.ruchy -- --check

# Run the built-in failure-mode self-test suite
ruchy run scripts/verify-aprender-leaves-audit.ruchy -- --self-test
```

`--check` verifies the exact 7-column TSV header, presence of all five required
crates with no duplicates or unknown entries, bounded non-negative integer
counts with `total_fns > 0`, the exact sum invariant
`expressible_now + blocked_mut_slice + blocked_generics + blocked_other == total_fns`,
valid `pilot_status` values (`shipped_pilot` with `expressible_now > 0`, or
`audited_profile_first`), clean LF encoding with trailing newline and without
NUL/CRLF/control characters, verbatim agreement between the Section 2 Markdown
table (including the `Total` row) and the TSV, and presence of the policy
blockquote disclaimer at the top of this guide.
