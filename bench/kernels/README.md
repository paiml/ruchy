# Kernels

`dot.ruchy` states the order in which a dot product of `f32` is added up:
32 sums side by side, blocks of 4,096 elements, fused multiply-adds.
`dot.rs` is what `ruchy replace --new-order` writes from it; `cargo test`
fails if the two no longer match.

The kernel against the ones in aprender 0.82 (`aprender-compute`), one call
after another. Above 1 it is faster than aprender's.

| Elements | NEON | AVX2 | AVX-512 |
|---|---|---|---|
| 64 | 1.05 | 0.60 | 0.65 |
| 256 | 1.76 | 0.96 | 0.92 |
| 1,024 | 2.03 | 1.00 | 1.06 |
| 4,096 | 2.07 | 0.98 | 1.02 |
| 65,536 | 1.43 | 1.00 | 0.94 |

It is faster on NEON, where aprender has one sum of four lanes. On x86-64
it is slower for short vectors and within a few percent for long ones, so
the command changes nothing there.

- NEON: Cortex-X925. AVX2 and AVX-512: Threadripper 7960X. 2026-12-22.
- **Both hosts were busy.** Old and new run in turns, so the ratios hold
  better than the times do, but this is no verdict from a quiet host.
- To repeat it, copy aprender's function to a file `a.rs` and run
  `ruchy replace --dry-run --new-order --lengths 64,256,1024,4096,65536
  bench/kernels/dot.ruchy:dot a.rs:dot`.
