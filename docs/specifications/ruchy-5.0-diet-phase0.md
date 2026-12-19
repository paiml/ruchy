---
title: Ruchy 5.0 Diet Phase 0
version: "5.0.0"
status: historical
epic: 432
---

# Ruchy 5.0 diet: Phase 0 measurements

This file records the two Phase 0 spikes of `ruchy-5.0-diet.md` (section 9, Phase 0 items 2 and 8) and the R4 targets set from them. The spike programs were throwaway code and are not in the repository; the method below is enough to repeat them.

## 1. R4 spike: emitted Rust against hand-written safe Rust

**Method.** Five programs in three groups (three numeric kernels, one parser, one pipeline), each written by hand as the Rust the emitter would produce when every bounds and UTF-8 obligation is proved (unchecked indexing where a proof would stand), and as one or more reference versions in safe Rust. All in one binary, `opt-level = 3`, Rust 1.97.1, x86-64, pinned to one core. Each figure is the median of 10 samples after 2 warm-ups, with reference and emitted samples interleaved; the table gives the median ratio of 3 full runs. The spike program compares every emitted result with its reference bit for bit and stops on a difference.

Phase 0 item 2 asks for one numeric kernel, one parser and one pipeline, each with a reference on both tracks. The spike departs from that in two ways. It has three kernels instead of one. And only the pipeline has a separate track 2 reference: the emitted kernels and parser call no aprender primitive (the published dot product is f32 only, and a SIMD one would change the order of summation), so there is no "same primitive" for a track 2 reference to call, and their track 1 rows are used for both tracks. A track 2 reference that found a useful primitive could be faster than these.

It is also not the R4 protocol: R4 builds the two sides separately with `rustc -O`, and its references are reviewed by two people who wrote neither side. Here one author wrote both sides, and the pipeline ran at one size only. It used aprender 0.80.0, the newest release at the time, with default features off.

**The host was not quiet** (1-minute load 16 to 18 from other work during the recorded runs). Ratios within 5% of 1 are ties. The host's cache sizes were not recorded; "fits in cache" below is shorthand for the 2^15 size and "larger than the cache" for the 2^20 size, not a measured property.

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

1. Against these safe references the emitted code is ahead at 2^15 elements on the dot product (1.15x) and the gather (1.17x), and ties on the stencil. At 2^20 elements the medians of all three are within 3% of 1 (runs: dot 0.99 to 1.05, gather 0.89 to 0.98, stencil 0.97 to 1.00). A likely reading, not measured, is that at the larger size memory speed decides, and that at the smaller size the gain comes from the removed bounds checks.
2. The parser gain depends on the reference. Against idiomatic `split` and `parse` it is 2.25x; against the best safe loop it is 1.19x. Release builds do not check integer overflow by default, so a proof of no overflow is not expected to gain anything there; the spike did not measure that separately.
3. A pipeline that calls aprender as published is 10 times slower than fused plain-`std` loops. On track 2 the two sides make the same calls and tie, which suggests the cost is in the library calls and not in checks. Reading the library source points at the scaler, which reads each column of a row-major matrix through an element getter; the spike did not profile it.

**Consequences for the design.**

1. The emitter does not call the library for prelude numerics on the hot path. It emits fused loops over slices, as the track 1 reference does, and removes the checks it can prove. Without this the 0.97x floor fails on a track 1 pipeline like the one measured. The spike did not build the fused form on the emitted side, so that it reaches the reference is an assumption until Phase 3 measures it.
2. The scaler in the dependency-free aprender core is profiled, and gets a contiguous column path if the reading above is right.
3. The benchmark set runs each numeric kernel at two sizes, one that fits in the L2 cache and one that does not. Both count.
4. Each program's reference is the fastest safe version the reviewers can write, not the most idiomatic one. The spike's references have not had that review, so the reviewed ones may be faster than these.

## 2. R4 targets

Set once from this spike, as section 4 provides. They replace the working figures of 1.2x and 1.05x.

| Track | Geometric mean over the benchmark set | Floor on any one program |
|---|---|---|
| 1, reference is plain safe `std` Rust | at least 0.996x (owner ruling of 2026-12-19; set here as 1.05x) | 0.97x |
| 2, reference may call the same aprender primitives | at least 1.02x | 0.97x |

Reasons: with the best safe reference the spike measured about 1.0x on kernels larger than the cache, about 1.1x on kernels that fit, and 1.19x on the parser. For a pipeline it measured 0.098x on track 1; the targets assume 1.0x there once the emitter fuses the loops (consequence 1), which is not measured. If it does not hold, the floor fails and R4 blocks the release.

The calculation, with the eight rows of the table weighted equally (six kernel rows, the parser against the best safe loop, the pipeline):

- Track 1, pipeline taken as 1.0: geometric mean of 1.02, 1.15, 0.98, 1.17, 0.99, 1.0, 1.19, 1.0 is 1.06.
- Track 2, the same seven kernel and parser rows (see the departure above) and the pipeline as measured at 1.02: 1.06.

The track 1 target of 1.05x is that figure with almost no margin. The track 2 target of 1.02x is lower on an expectation, not a measurement: the benchmark set is expected to hold more programs that call aprender than this spike did, and on track 2 both sides of such a program make the same calls. The one such program measured gave 1.02x.

The targets are lower than the working figures. Decision 17 of the spec provides for setting them once from this spike, and the owner ruled on 2026-12-18 that the implementer sets them from the spike's results without a further sign-off. Any later change needs an owner ruling. The benchmark references still get their two reviews before the set is frozen; faster reviewed references make the targets harder to meet, not easier.

What the measured figures support: on the kernels and the parser, emitted Rust was 15% to 19% faster than these safe references in three of seven rows and within the tie band in the other four, a geometric mean of about 1.07 over the seven. On the pipeline as measured it was ten times slower on track 1. They do not support a claim of a large speed-up over Rust.

## 3. JIT prototype

**Method.** A template JIT with three stencils (checked add, checked multiply, compare-and-branch) for a register IR, run on one loop program against a register-bytecode interpreter running the same IR, in one file with no dependencies. Scalar registers are pinned to machine registers.

| | x86-64 | arm64 |
|---|---|---|
| Speed over the bytecode interpreter | 6.02x | 6.51x |
| Code generation, IR operations per second, one core | 34.3 million | 50.4 million |

R5 asks for 3x over the interpreter and 1,000,000 IR operations per second. The prototype is well inside both on both targets; it is one program, not the geometric mean over the benchmark set that R5 measures. Without pinned registers (every operation loading and storing its frame slots) the prototype stayed under 3x, so pinning is part of the design. Pinning is a fixed mapping from scalar registers to machine registers; it is not register allocation across operations.

Still owed for R5: the absolute time per benchmark. R5 freezes it from the prototype, and that needs the benchmark set (Phase 0 item 3), which does not exist yet.
