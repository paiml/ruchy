# Ruchy 5.0 diet: Phase 0 measurements

This file records the two Phase 0 spikes of `ruchy-5.0-diet.md` (section 8, items 2 and 8) and the R4 targets set from them. The spike programs were throwaway code and are not in the repository; the method below is enough to repeat them.

## 1. R4 spike: emitted Rust against hand-written safe Rust

**Method.** Three programs, each written twice by hand: once as the Rust the emitter would produce when every bounds and UTF-8 obligation is proved (unchecked indexing where a proof would stand), and once as reference safe Rust. Both in one binary, `opt-level = 3`, Rust 1.97.1, x86-64, pinned to one core. Each figure is the median of 10 samples after 2 warm-ups, with reference and emitted samples interleaved; the table gives the median ratio of 3 full runs. Every emitted result was checked bit-identical to its reference. aprender 0.80.0 with default features off.

**The host was not quiet** (1-minute load 13 to 18 from other work). Ratios within 5% of 1 are ties.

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
2. The parser gain depends on the reference. Against idiomatic `split` and `parse` it is 2.25x; against the best safe loop it is 1.19x. Release builds do not check integer overflow, so a proof of no overflow gives nothing.
3. A pipeline that calls aprender as published is 10 times slower than fused plain-`std` loops. The cost is inside the library (the scaler reads each column through a strided getter), not in checks. On track 2 the two sides make the same calls and tie.

**Consequences for the design.**

1. The emitter does not call the library for prelude numerics on the hot path. It emits fused loops over slices, as the track 1 reference does, and removes the checks it can prove. Without this the 0.97x floor fails on every track 1 pipeline.
2. The dependency-free aprender core gets a contiguous column path for the scaler.
3. The benchmark set runs each numeric kernel at two sizes, one that fits in the L2 cache and one that does not. Both count.
4. Each program's reference is the fastest safe version the reviewers can write, not the most idiomatic one.

## 2. R4 targets

Set once from this spike, as section 4 provides. They replace the working figures of 1.2x and 1.05x.

| Track | Geometric mean over the benchmark set | Floor on any one program |
|---|---|---|
| 1, reference is plain safe `std` Rust | at least 1.05x | 0.97x |
| 2, reference may call the same aprender primitives | at least 1.02x | 0.97x |

Reasons: with the best safe reference the spike gives about 1.0x on kernels larger than the cache, about 1.1x on kernels that fit, 1.19x on the parser and 1.0x on a pipeline once consequence 1 holds. A benchmark set with that mix lands between 1.05x and 1.08x on track 1. On track 2 the pipeline programs tie by construction, which pulls the mean towards 1.

These figures say that emitted Rust is a few percent faster than well-written safe Rust and never slower, and that the proofs are what pay for it. They do not support a claim of a large speed-up over Rust.

## 3. JIT prototype

**Method.** A template JIT for a register IR with one loop program (integer arithmetic, compare and branch), against a register-bytecode interpreter running the same IR, in one file with no dependencies. Scalar registers are pinned to machine registers.

| | x86-64 | arm64 |
|---|---|---|
| Speed over the bytecode interpreter | 6.02x | 6.51x |
| Code generation, IR operations per second, one core | 34.3 million | 50.4 million |

R5 asks for 3x over the interpreter and 1,000,000 IR operations per second. Both have room on both targets. Without pinned registers (every operation loading and storing its frame slots) the prototype stayed under 3x, so pinning is part of the design.
