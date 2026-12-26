# Kernels

`dot.ruchy` states the order in which a dot product of `f32` is added up:
32 sums side by side, blocks of 4,096 elements, groups of 64 blocks, fused
multiply-adds. Everything here gives the same bits as that definition.

| File | What it is |
|---|---|
| `dot.rs` | for the CPU, by `ruchy replace --new-order` |
| `dot_gpu.ruchy`, `dot_gpu.rs` | two kernels for an NVIDIA GPU, by `ruchy replace --ptx` |
| `fold.rs` | what the CPU does before and after the kernels, by hand |
| `cases.ruchy`, `cases.rs` | small kernels that test the writer |
| `dot.ptx`, `cases.ptx` | the PTX text the kernels give |

`cargo test` fails if a `.rs` file no longer matches its definition. It also
runs the PTX texts in a simulator beside the interpreter. `bench/gpu` builds
the texts and runs them on a GPU; it is a crate of its own, because it needs
`aprender-gpu`, and Ruchy does not depend on it.

## On a GPU

The generated kernels against `cublasSdot_v2` of cuBLAS 12: microseconds for
one call with the vectors on the GPU and the result on the CPU, median.
Ruchy's time includes reading the flag that a kernel sets on a fault.
Above 1 the generated ones are faster.

| Elements | Ruchy | cuBLAS | Ratio |
|---|---|---|---|
| 4,096 | 8.7 | 10.8 | 1.24 |
| 16,384 | 9.8 | 10.6 | 1.09 |
| 65,536 | 10.7 | 11.0 | 1.03 |
| 262,144 | 11.7 | 19.3 | 1.66 |
| 1,048,576 | 13.9 | 19.0 | 1.37 |
| 4,194,304 | 17.3 | 19.4 | 1.12 |
| 16,777,216 | 153.6 | 151.9 | 0.99 |
| 67,108,864 | 592.6 | 584.9 | 0.99 |

- RTX 4090, driver 580.119.02, 2026-12-22. **Another program used the GPU too
  (10% of it just before this run)**, so this is no verdict from a quiet host.
- **These are the times of the kernels of 5.21.0.** The writer has changed
  since: shifts for divisions by powers of two, one address for each slice in
  a loop, and no second read of an element. The kernels of now have not run
  on a GPU.
- From 16 million elements on, both are as fast as the GPU's memory.
- The same run compared the bits: 72 dot products with `dot.rs`, and 122,880
  results of the small kernels with the simulator. None differed. NaNs count
  as equal: NVIDIA does not say which NaN a kernel gives.
- To repeat it: `cargo run --release -- time` in `bench/gpu`.

## On a CPU

`dot.rs` against the functions in aprender 0.82 (`aprender-compute`), one
call after another. Above 1 it is faster than aprender's.

| Elements | NEON | AVX2 | AVX-512 |
|---|---|---|---|
| 64 | 1.28 | 0.74 | 0.24 |
| 256 | 1.94 | 0.83 | 0.25 |
| 1,024 | 2.01 | 0.99 | 0.27 |
| 4,096 | 2.06 | 1.01 | 0.34 |
| 65,536 | 1.36 | 1.01 | 0.27 |

It is faster on NEON, where aprender has one sum of four lanes. On x86-64
it is not, so the command changes nothing there.

With AVX-512, LLVM cuts the 32 sums into pieces that suit the additions
after the loop, and moves numbers between them at every turn. The style
`lanes` stops that with a function of its own for the loop, and `held` by
passing the sums through `core::hint::black_box` after it. With `held` the
ratio to aprender's AVX-512 function is 0.58 at 64 elements, 0.76 at 256,
0.89 at 1,024 and 0.98 at 4,096 on a busy Intel Xeon at 2.80 GHz, 2026-12-25;
with `lanes` it is 0.46, 0.65, 0.92 and 0.98. So it is a tie at best, and
`dot.rs` has not been written again. `docs/guides/faster-kernels.md` has more.

- NEON: Cortex-X925. AVX2 and AVX-512: Threadripper 7960X. 2026-12-22.
- **Both hosts were busy.** Old and new run in turns, so the ratios hold
  better than the times do, but this is no verdict from a quiet host.
- To repeat it, copy aprender's function to a file `a.rs` and run
  `ruchy replace --dry-run --new-order --lengths 64,256,1024,4096,65536
  bench/kernels/dot.ruchy:dot a.rs:dot`.
