# Faster kernels from Ruchy

How Ruchy can write, and learn to write, faster Rust, vector code and PTX.
Each point has the problem, the evidence, the change, and what would show it
wrong. "Done" is in the change that added this page; "proposed" is not
written yet. Lines marked "5.21.0" are those of commit 67de947.

## What the numbers are

- **Machine X:** virtual machine, 4 cores of an Intel Xeon at 2.80 GHz with
  AVX-512, rustc 1.97.0, 2026-12-25. Other programs ran on it. Old and new run
  in turns, so a ratio is worth more than a time, and a difference of a few
  percent is worth nothing.
- **ptxas:** NVIDIA's `ptxas` 12.9.86 for `sm_89` (for `sm_80` the counts of
  the new kernels are the same). It shows what a GPU would execute, not how
  long it takes.
- **Not measured at all:** anything on a GPU, anything on arm64, and anything
  on a quiet host. The one arm64 and the one GPU table are in
  `bench/kernels/README.md`, from 2026-12-22 and 5.21.0.

Where Ruchy stood in that table, against the dot products written by hand in
aprender 0.82 (above 1, Ruchy is faster): 1.28 to 2.06 on NEON, 0.74 to 1.01
with AVX2, 0.24 to 0.34 with AVX-512.

## Rust and vector code

### 1. Fused steps need FMA (done)

- **Problem.** `--avx2` enabled only `avx2` (`src/replace/avx2.rs:13`, 5.21.0).
  A `mul_add` without the feature `fma` is a call of a library function, one
  number at a time.
- **Evidence.** Machine X, `ruchy replace --dry-run --avx2 --new-order
  --lengths 64,256,1024,4096,65536 bench/kernels/dot.ruchy:dot a.rs:dot`,
  where `a.rs` has the plain loop `s += x * y`. The body for AVX2, one call
  after another:

  | Elements | 5.21.0 | Now |
  |---|---|---|
  | 64 | 201 ns | 28 ns |
  | 1,024 | 2,762 ns | 164 ns |
  | 65,536 | 183,180 ns | 26,451 ns |

  The two versions ran 90 minutes apart, not in turns. The plain loop took
  50 and 77 ns for 64 elements in the two runs, so the host was slower in the
  second.
- **Change.** A body with `mul_add` gets `avx2,fma`, and both are asked for
  before the call. No other body gets `fma`.
- **Wrong if** `fused_steps_are_compiled_for_fma` finds a result with other
  bits, or a processor with AVX2 and without FMA enters the function.

### 2. The body for other processors decides, too (proposed)

- **Problem.** Point 1 is still not kept in that run: "every safe body is
  slower than the function as it is" (`src/replace/trial.rs:164`). The safe
  part must give the same bits, so it has fused steps as well, and on a plain
  x86-64 each is a call.
- **Evidence.** Machine X, `ruchy transpile` of `o[i] := fma_f32 c x[i] y[i]`
  and of `o[i] := y[i] + c * x[i]`, 1,000 elements, median of 25: 3,792 ns and
  473 ns built for `x86-64`, 213 and 212 ns built for `native`.
- **Change.** Say it when a definition has `fma_f32` and the target has no
  FMA: `a + b * c` costs an eighth there and has one meaning on every
  processor. If the fused order is wanted, offer a flag that keeps the fast
  part and accepts a slower safe part, and prints how much slower.
- **Wrong if** the two definitions are equally fast on a processor without FMA.

### 3. A check at every turn keeps vectors away (done for sums)

- **Problem.** `s := s + a[i] * b[i]` over bytes is a `u64` with a check at
  every turn (`src/rust/plain.rs:740`, 5.21.0). LLVM uses no vectors for it.
- **Evidence.** Machine X, `ruchy replace --dry-run --avx2 --lengths
  31,64,1000,16384`, against a plain Rust loop without checks, each call
  needing the last. "Before" is the one style 5.21.0 had for it.

  | Elements | Before | `blocks` | `blocks` for AVX2 |
  |---|---|---|---|
  | 31 | 0.77 | 0.95 | 0.98 |
  | 64 | 0.68 | 1.28 | 1.48 |
  | 1,000 | 0.60 | 1.93 | 3.79 |
  | 16,384 | 0.59 | 2.01 | 4.52 |

- **Change.** The style `blocks` (`src/rust/plain/blocks.rs`) adds a block up
  in a `u32` that cannot overflow and asks once for each block. A count uses a
  `u8` and blocks of 255. `block_sum_fits` and `block_sum_grows` in
  `lean/prelude_proofs.lean` are the reason. A loop of another shape is left
  alone: signed terms, a sum that something reads, `u32` elements.
- **Not kept in that run.** 31 elements were a little slower, so the body for
  AVX2 was given up for all lengths. `replace` now tries once more from the
  next length on (`longer` in `src/replace/trial.rs`). That is tested, but
  this run was not repeated with it.
- **Wrong if** `a_sum_by_blocks_is_the_sum` finds a number or a panic that the
  loop does not have, or Lean refuses one of the two theorems.
- **Next (proposed).** The same for `Int` over `i8` and `i16`, which a
  quantized dot product needs. The sum of a block fits `i32` in the same way,
  but a signed sum can leave the `i64` in the middle and come back, so one
  check for each block is not enough: first show that the bound on all terms
  and the longest slice rules it out, or keep the check at every turn.

### 4. LLVM cuts wide sums into short vectors (done)

- **Problem.** The additions after a loop over 32 sums make LLVM choose
  vectors that suit them, for the loop as well.
- **Evidence.** Machine X, against aprender's AVX-512 dot, one call after
  another; the same command with `--lengths 64,256,1024,4096,65536` and
  aprender's function in `a.rs`:

  | Elements | `chunks` | `lanes` | `held` |
  |---|---|---|---|
  | 64 | 0.33 | 0.46 | 0.58 |
  | 256 | 0.35 | 0.65 | 0.76 |
  | 1,024 | 0.39 | 0.92 | 0.89 |
  | 4,096 | 0.37 | 0.98 | 0.98 |
  | 65,536 | 0.83 | 0.99 | 0.96 |

- **Change.** `held` passes the sums through `core::hint::black_box` after the
  loop. `lanes`, a function of its own for the loop, was there before. `held`
  adds something only for short slices; from 1,024 on the two are equal within
  the noise. Neither beats aprender on this machine.
- **Wrong if** `lanes` is as fast as `held` at 64 and 256 on a quiet host.
  Then `held` should go: each style makes every `replace` take longer.
- **Next (proposed).** `--avx512` beside `--avx2`. The feature is stable from
  Rust 1.89. In the experiment behind `blocks`, a count of a byte in 16,384
  took 710 ns for AVX2 and 284 ns for AVX-512 with `u32` blocks, but 434 and
  437 ns with `u8` blocks: so time it for each kernel, do not assume it.

### 5. A vector is copied and then written over (proposed)

- **Problem.** `let mut o := y`, then a loop that writes every `o[i]`, copies
  `y` first.
- **Evidence.** Machine X, `o[i] := y[i] + c * x[i]`, built for `native`,
  median of 25, against `x.iter().zip(y).map(..).collect()`: 212 and 123 ns
  for 1,000 elements, 7,395 and 3,917 ns for 16,384. That the copy is the
  whole difference is a guess.
- **Change.** If the loop is over all of `o`, writes `o[i]` on every way and
  reads `o` nowhere else, build `o` with `collect`.
- **Wrong if** the times stay as they are after the copy is gone.

### 6. What `ruchy replace` cannot take yet (proposed)

- **Problem.** It takes a function that returns one number. One that writes
  into `&mut [f32]` "returns nothing" (`src/replace/source.rs:370`). Most
  kernels of a numeric library do that: axpy, softmax, a row of a matrix.
- **Evidence.** aprender tried `replace` on two hot functions of the shape it
  takes: the place of the greatest value, and a cosine distance. Generated
  code was about as fast as the new code by hand (4.9 times the old speed for
  65,536 values, 2.9 times for 1,024 values), but the code by hand was
  shorter, and aprender took that. For the first, short lists were slower and
  `replace` kept nothing.
- **Change.** First `&mut [T]` as an output, with the rule that the whole slice
  is compared, also after a panic. Then print the shortest style that is
  within the noise of the fastest, not only the fastest.
- **Wrong if** a library that is offered both still writes these by hand.

## PTX

### 7. `ptxas` leaves the arithmetic to us (done)

- **Problem.** LLVM turns `x / 64` into a shift before it writes PTX. Ruchy
  writes PTX itself, and `ptxas` does not do it. It also works out each address
  of an unrolled loop from the index, since it cannot know that the index does
  not wrap, and reads an element again after a branch
  (`src/replace/ptx.rs:402`, `:621` and `:491`, 5.21.0).
- **Evidence.** Instructions that `ptxas` makes, counted with `nvdisasm`, and
  registers. A "division" is a sequence with a reciprocal, "addresses" are
  `IMAD.WIDE`.

  | Kernel | | Instructions | Divisions | Addresses | Registers |
  |---|---|---|---|---|---|
  | `dot_lane` | 5.21.0 | 139 | 1 | 19 | 36 |
  | | now | 98 | 0 | 5 | 29 |
  | `dot_group` | 5.21.0 | 145 | 1 | 11 | 24 |
  | | now | 107 | 0 | 4 | 20 |

  In the simulator, 32 threads of `largest` over 4,096 elements execute
  1,241,760 instructions of PTX and not 2,090,016, and read 130,576 numbers and
  not 261,184. The text of `largest` and `rows` is longer than it was (109 and
  198 instructions of the GPU, before 40 and 133), because their loops are now
  unrolled.
- **Change.** The writer makes shifts and masks, one address for each slice
  with constant distances, and remembers elements that were read on every way
  to a place. A loop with an `if` in it is unrolled if it has at most 32
  operations. The reads of eight turns come first: a thread that faults in one
  of them may have read elements of later turns, all inside the slice.
- **Wrong if** `bench/gpu` finds a kernel with other bits, or a kernel that is
  slower than that of 5.21.0. Both need a GPU and are open. `largest` and
  `rows` are the ones to doubt.
- **aprender has the same divisions.** Its builder writes `div.u32` and
  `rem.u32` by 16 and 64 in quantized kernels. With shifts put in their place
  in the text, `ptxas` makes 263 → 236 instructions of
  `fused_gate_up_q4k_gemv`, 332 → 293 of `fused_rmsnorm_nf4_gemv`, 360 → 315
  of `nf4_gemm_transpose` and 279 → 255 of `nf4_gemm_fused`. The fix belongs in
  the builder of `aprender-gpu`, so that both have it.

### 8. A cost that needs no GPU (done)

- **Problem.** CI has no GPU, so nothing stopped a kernel from getting dearer.
- **Change.** `Kernel::cost` in `src/replace/simulate.rs` counts instructions,
  divisions, address products, reads, second reads, and pieces of 128 bytes
  that 32 threads read together. `what_the_kernels_cost` holds four kernels to
  limits.
- **What it does not know.** Latency, occupancy, and what `ptxas` does with the
  text. It ranks two texts of one kernel. It does not predict time.
- **Next (proposed).** Run `ptxas` in a job where it can be installed, and hold
  its instruction and register counts as well. Sixteen turns in a row took 40
  registers in a trial, and eight took 36 in 5.21.0: try 16 on a GPU.
- **Wrong if** two texts that differ clearly in cost run in the other order on
  a GPU.

## Learning

### 9. The search was stuck in the inner loop (done)

- **Problem.** `judge --search` kept the best number of turns of the inner
  loop, and tried the outer loop only on top of it (`src/search.rs:102`,
  5.21.0). Steps that no rewrite can make were dropped without a word.
- **Evidence.** Machine X, 61 programs of `bench/learn`, all points of the
  search timed 12 times (`rustc -O3`, `target-cpu=native`), six rounds to
  choose and six to judge. For 46 programs there was something to choose. The
  old order of steps loses to the best point in one: `nearest`, 1.59 times the
  plain speed and not 3.38. Mean over the 46 (geometric): 2.36 and 2.40.
- **Change.** Each outer loop is tried on top of what was found and in place
  of it. Refused steps are told and recorded with the reason, so a record
  shows which rewrite is missing. The new order was not timed on the 61
  programs.
- **Wrong if** a search over `nearest` still ends at the inner loop.

### 10. A timing must not flatter (done, and proposed)

- **Problem.** With an even number of pairs the median was the upper of the
  middle two (`src/clock.rs:184`, 5.21.0). `a` against `b` and `b` against `a`
  could both look faster.
- **Evidence.** By arithmetic, and a test:
  `the_median_is_the_same_from_both_sides`. Among the 46 programs, two choices
  that looked 1.09 and 1.10 times as fast in the rounds that chose them were
  0.92 and 0.93 in the other rounds. The search does time its choice once more
  before it says `faster`, which is right and must stay.
- **Change.** Done: the mean of the middle two. Proposed: the step from one
  try to the next asks for 1.05 on the best of four tries, whatever the noise.
  Ask that the low end of the interval is above 1 instead, and time the best
  two again when they are close.
- **Wrong if** a program timed against itself is called faster more than once
  in 20 times.

### 11. The policy forgot, and cannot see much (done, and proposed)

- **Problem 1, done.** A policy file held the weights and not the sums they
  follow from (`src/policy.rs:176`, 5.21.0), and training goes through the
  file. A new observation weighed as much as all before it. In a test with 200
  noisy observations of a line, the weights that go through the file as before
  end 0.184 from the true value, and with the sums 0.006
  (`p3_a_policy_read_back_learns_as_one_that_stayed_in_memory`).
- **Problem 2, proposed.** The features are the number of operations, of
  functions, of loops by depth, and the share of built-ins
  (`src/policy.rs:276`, 5.21.0). They say nothing of stride, reduction, element
  type or machine.
- **Evidence.** Machine X, 32 programs where the choice is one loop with 1, 2,
  4, 8 or 16 turns. Each is chosen from the 31 others. A ridge regression on
  these four features picks 16 every time, as one on a constant does:

  | How the turns are chosen | Times faster (geometric mean) | Worst |
  |---|---|---|
  | always 16 | 1.96 | 0.23 |
  | ridge on the four features | 1.96 | 0.23 |
  | time the two that others like | 2.21 | 0.92 |
  | time all four | 2.46 | 0.92 |

  This tests the features and the method with a small program of our own, not
  the command `ruchy policy`.
- **Change.** Use what is learned to order the tries, never to skip the timing.
  Features to add: does a turn use what the last one wrote, is there a sum, the
  stride of each slice in the inner loop, the element type, vector width, and
  the size against the caches. Key each result by the shape of the kernel and
  the processor; `--record` writes `cpu` and `vector_bits` now.
- **Wrong if** a policy with these features, trained on some kernels, is no
  better on others than "always 16". Show that before anything uses it.

### 12. Rewrites worth adding (proposed)

- **Blocks and packing for matrix products.** Machine X, `f32`, square, the
  same order of additions, by hand in Rust, median of 9, times faster than the
  plain loops. "Turns" is what a recipe can reach: 4 rows and 32 columns at
  once (the search stops at 16).

  | n | Turns | With packing |
  |---|---|---|
  | 64 | 19.4 | 8.7 |
  | 200 | 10.8 | 8.7 |
  | 512 | 16.1 | 21.0 |
  | 1,000 | 8.4 | 15.4 |

  At 1,000 the ranges were wide (2.6 to 10.0, and 11.1 to 23.8). So packing is
  for large sizes only, and the code has to choose by size.
- **A sum in k parts.** For floats this is another result. It must be a step
  that names the order, as `--new-order` does, and never one the search takes
  by itself.
- **Wrong if** Lean cannot show the same result for a step. Then it is no
  recipe.

### 13. Kernels of aprender as a test (proposed)

aprender has a list of its kernels (`crates/aprender-serve/kernel-registry.json`:
operation, type, layout, source file and function). To make pairs from it:

1. For each row take the scalar reference and write it as a Ruchy definition.
   A person has to check it: `replace` compares it with the Rust.
2. Store the definition, the fast function by hand, the lengths that are used,
   and the times with processor and compiler.
3. Hold out whole operations, not rows. Two sizes of one operation in both
   halves would only test memory.
4. The score is the time of the learned choice over the time by hand, on the
   operations that were held out.

**Wrong if** the score on held-out operations is no better than that of timing
the four numbers of turns.

## In which order

1. Run `bench/gpu` on a GPU, and `replace` on arm64 and on a quiet x86-64
   host. Until then points 4 and 7 are half done.
2. Shifts in the builder of `aprender-gpu` (point 7).
3. `&mut [T]` outputs (point 6). Without them most kernels are out of reach.
4. Signed sums by blocks, and `--avx512` (points 3 and 4).
5. No copy before a loop that writes everything (point 5).
6. The export from aprender (point 13), then features (point 11), then
   packing (point 12).
