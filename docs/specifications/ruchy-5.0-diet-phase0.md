# Ruchy 5.0 diet: Phase 0 measurements

This file records the two Phase 0 spikes of `ruchy-5.0-diet.md` (section 8, items 2 and 8) and the R4 targets set from them. The spike programs were throwaway code and are not in the repository; the method below is enough to repeat them.

## 1. R4 spike: emitted Rust against hand-written safe Rust

**Method.** Three programs, each written twice by hand: once as the Rust the emitter would produce when every bounds and UTF-8 obligation is proved (unchecked indexing where a proof would stand), and once as reference safe Rust. Both in one binary, `opt-level = 3`, Rust 1.97.1, x86-64, pinned to one core. Each figure is the median of 10 samples after 2 warm-ups, with reference and emitted samples interleaved; the table gives the median ratio of 3 full runs. The spike program asserts that every emitted result is bit-identical to its reference. It used aprender 0.80.0, the newest release at the time, with default features off.

**The host was not quiet** (1-minute load 16 to 18 from other work during the recorded runs). Ratios within 5% of 1 are ties.

Ratio is reference time over emitted time; above 1 the emitted code is faster.

| Program | Reference | Ratio |
|---|---|---|
| dot product, 2^20 f64 | safe, 8 lanes with `chunks_exact` | 1.02 |
| dot product, 2^15 f64 | same | 1.15 |
| gather, 2^20 indices | safe, checked indexing | 0.98 |
| gather, 2^15 indices | same | 1.17 |
| 3-point stencil, 2^20 | safe, `windows(3)` | 0.99 |
| 3-point stencil, 2^15 | same | 1.0 (0.90 to 1.11) |
| integer parser, 9.4 MB | `str::split` and `parse` | 2.25 |
| integer parser | safe byte state machine | 1.58 |
| integer parser | safe loop with the structure of the emitted loop | 1.19 (1.16 to 1.36) |
| scale, matrix-vector, dot; 400,000 x 32 f32 | track 1: plain `std`, row-wise, fused | 0.098 |
| same pipeline | track 2: the same aprender calls | 1.02 |

**What it shows.**

1. Against a competent safe reference the emitted code wins only where a check is really removed, and only when the data fits in cache: about 1.15x on the dot product and the gather at 2^15 elements. At 2^20 elements memory speed decides and the two tie.
2. The parser gain depends on the reference. Against idiomatic `split` and `parse` it is 2.25x; against the best safe loop it is 1.19x. Release builds do not check integer overflow by default, so a proof of no overflow is not expected to gain anything there; the spike did not measure that separately.
3. A pipeline that calls aprender as published is 10 times slower than fused plain-`std` loops. On track 2 the two sides make the same calls and tie, so the cost is in the library calls and not in checks. Reading the library source points at the scaler, which reads each column of a row-major matrix through an element getter; the spike did not profile it.

**Consequences for the design.**

1. The emitter does not call the library for prelude numerics on the hot path. It emits fused loops over slices, as the track 1 reference does, and removes the checks it can prove. Without this the 0.97x floor fails on a track 1 pipeline like the one measured. The spike did not build the fused form on the emitted side, so that it reaches the reference is an assumption until Phase 3 measures it.
2. The scaler in the dependency-free aprender core is profiled, and gets a contiguous column path if the reading above is right.
3. The benchmark set runs each numeric kernel at two sizes, one that fits in the L2 cache and one that does not. Both count.
4. Each program's reference is the fastest safe version the reviewers can write, not the most idiomatic one.

## 2. R4 targets

Set once from this spike, as section 4 provides. They replace the working figures of 1.2x and 1.05x.

| Track | Geometric mean over the benchmark set | Floor on any one program |
|---|---|---|
| 1, reference is plain safe `std` Rust | at least 1.05x | 0.97x |
| 2, reference may call the same aprender primitives | at least 1.02x | 0.97x |

Reasons: with the best safe reference the spike measured about 1.0x on kernels larger than the cache, about 1.1x on kernels that fit, and 1.19x on the parser. For a pipeline it measured 0.098x on track 1; the targets assume 1.0x there once the emitter fuses the loops (consequence 1), which is not measured. If that assumption holds, a benchmark set with this mix lands between 1.05x and 1.08x on track 1. If it does not hold, the floor fails and R4 blocks the release. On track 2 the pipeline programs tie by construction, which pulls the mean towards 1.

The targets are lower than the working figures. Decision 17 of the spec provides for setting them once from this spike; any later change needs an owner ruling.

What the measured figures support is that emitted Rust can be a few percent faster than well-written safe Rust where a proof removes a check, and no slower outside the tie band elsewhere. They do not support a claim of a large speed-up over Rust.

## 3. JIT prototype

**Method.** A template JIT with three stencils (checked add, checked multiply, compare-and-branch) for a register IR, run on one loop program against a register-bytecode interpreter running the same IR, in one file with no dependencies. Scalar registers are pinned to machine registers.

| | x86-64 | arm64 |
|---|---|---|
| Speed over the bytecode interpreter | 6.02x | 6.51x |
| Code generation, IR operations per second, one core | 34.3 million | 50.4 million |

R5 asks for 3x over the interpreter and 1,000,000 IR operations per second. Both have room on both targets. Without pinned registers (every operation loading and storing its frame slots) the prototype stayed under 3x, so pinning is part of the design. Pinning is a fixed mapping from scalar registers to machine registers; it is not register allocation across operations.

Still owed for R5: the absolute time per benchmark, which is frozen when the benchmark set exists (Phase 0 item 3).
