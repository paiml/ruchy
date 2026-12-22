# R4 benchmark set (whole, not frozen)

Programs for requirement R4 of `docs/specifications/ruchy-5.0-diet.md`:
the Rust that `ruchy transpile` writes against hand-written Rust. All
versions of a program print the same value.

| Program | What | Reference |
|---|---|---|
| `dot-small`, `dot-large` | dot product of 2^15 and 2^20 `f64`, 8 sums | `chunks_exact(8)`, 8 sums |
| `stencil-small`, `stencil-large` | 3-point stencil over 2^15 and 2^20 `f64`, two sweeps a round | `windows(3)` |
| `gather-small`, `gather-large` | sum of 2^15 and 2^20 `f64` read through a vector of indices of type `Fin n` | checked indexing, `u64` indices; `.u32`: `u32` indices |
| `parse-small`, `parse-large` | sum of the decimal fields of a text of character codes | `split` and `fold` over bytes; `.bytes`: one loop over the bytes |
| `pipeline-small`, `pipeline-large` | ridge regression, 512 rows of 8 and 65,536 rows of 16: normal equations (the lower triangle, which is all `cholesky` reads), Cholesky, solve, loss | slices and `chunks_exact` |
| `fixed-small`, `fixed-large` | the same with the sizes written in the program | arrays; `.slices`: as in the pipeline |

- **Track 1**: `NAME.rs` and every `NAME.OTHER.rs` use only `std` and
  no `unsafe`.
- **Track 2**: the references in `track2/` may also call aprender's
  published primitives. Of these only `cholesky_f64` and its `solve`
  fit a program of the set, so track 2 differs from track 1 only in
  `pipeline` and `fixed`; elsewhere it uses the track 1 references.

Where a program has more than one reference, the fastest counts.

The text of the parser is a vector of `Nat`, 8 bytes a character, where
its references read bytes: Ruchy has no access to the bytes of a `Str`.

One author wrote both sides of every program here. R4 asks for
references reviewed by two people who wrote neither side before the set
is frozen.

Measure: `RUCHY_LEAN=/path/to/lean cargo test --release --test r4 -- --ignored --nocapture`.
There is no verdict where the 1-minute load at the start is 1.0 or more,
or where the run cannot be held to one core.

The sections below are the measurements in the order they were made.
Each says what was true of the set and the emitter at that time.

One run by hand on a loaded host, proven checks left out (reference
time over the time of the emitted Rust): `dot-large` 0.99, `dot-small`
0.99, `stencil-large` 1.00, `stencil-small` 0.99; geometric mean 0.995.
Above the floor of 0.97, under the target of 1.05: the measuring test
fails, as it should.

Two later runs of the measuring test over all six programs, on the
same loaded host:

| Program | Run 1 | Run 2 |
|---|---|---|
| `dot-large` | 1.01 | 0.98 |
| `dot-small` | 0.99 | 0.94 |
| `gather-large` | 1.02 | 1.15 |
| `gather-small` | 1.00 | 1.00 |
| `stencil-large` | 1.02 | 0.99 |
| `stencil-small` | 0.99 | 0.93 |
| geometric mean | 1.005 | 0.995 |

One program moves by as much as 0.13 between the two runs
(`gather-large`), and three move by 0.05 or more. In run 1 no program
is further than 0.02 from its reference; in run 2 the furthest is 0.15.
On this loaded host the set does not show more than a tie. An earlier
figure of 0.73 for `gather-large`, timed by hand and written in the
spec, is contradicted by both runs and is withdrawn. The target of 1.05 is not reached in
either run, and run 2 has two programs under the floor, so R4 is not
met. A verdict needs a quiet host. In those two runs the index of the
gather into its data was not proven, so both sides checked it.

The gather was then written with an index vector of type
`Vec (Fin n) m`, from which Lean proves that index: the emitted kernel
has no check (the check is left out only when `RUCHY_LEAN` is set, as
for every proven check), and the two calls of `fin` that fill the index
vector are checked. An element is a `u64` on both sides. The means are
of the ratios before rounding. Two
runs of the measuring test after that, same host, load average 21 to 27:

| Program | Run 3 | Run 4 |
|---|---|---|
| `dot-large` | 1.04 | 1.01 |
| `dot-small` | 1.02 | 0.95 |
| `gather-large` | 0.97 | 0.97 |
| `gather-small` | 1.01 | 1.03 |
| `stencil-large` | 1.01 | 1.03 |
| `stencil-small` | 1.01 | 1.01 |
| geometric mean | 1.008 | 1.001 |

Leaving the check out of the gather did not make it measurably faster
than the checked reference: the four gather figures are within 0.03 of
1.00, inside what the other programs move by between runs. The target
of 1.05 is not reached, and run 4 has one program under the floor. R4
is not met. Two other safe references were tried
for the first four kernels, `as_chunks::<8>()` for the dot product and
three zipped slices for the stencil; neither was faster. A reference
for the gather with `u32` indices was suggested in review and has not
been measured.

## Owner ruling of 2026-12-19

The track 1 geometric-mean target is 0.996, by the owner's ruling
(decision 25 of the spec); it was 1.05 in every paragraph above, which
are left as they were written. The floor of 0.97 on any one program
stands. A run on the day of the ruling, on the same loaded host: `dot-large` 0.97,
`dot-small` 1.01, `gather-large` 0.97, `gather-small` 0.99,
`stencil-large` 1.11, `stencil-small` 0.94; geometric mean 0.996, one
program under the floor. Figures on this host move by more than the
distance to the floor between runs, so R4 still wants its verdict from
a quiet host, and the set is still not the whole benchmark set.

## One core, and zeroed pages (2026-12-22)

The arm64 host has cores of 2.8 and 3.9 GHz, and a run took as long as
the core it landed on: two runs there without pinning had geometric
means of 1.003 and 0.961, with worst programs of 0.77 and 0.69. The
harness now runs both sides on one core, the last of the fastest, where
Linux gives the core speeds and `taskset` exists. It gives no verdict
when the 1-minute load at the start is 1.0 or more.

Pinned, `dot-large` was at 0.96 in two runs, under the floor. The hot
loops of the two sides are the same instructions; the time was in
`zeros`, which reserved memory and then wrote the zeros, where the
reference has `vec![0.0; n]` and takes pages the system has zeroed. The
emitted `zeros` now does the same for large vectors, after a trial
allocation shows there is room, so that too large a vector is still a
fault. Two runs after that, pinned, proven checks left out:

| Program | Run 1 | Run 2 |
|---|---|---|
| `dot-large` | 0.99 | 1.00 |
| `dot-small` | 1.00 | 1.00 |
| `gather-large` | 0.99 | 0.99 |
| `gather-small` | 1.00 | 1.00 |
| `stencil-large` | 0.98 | 0.98 |
| `stencil-small` | 1.05 | 1.04 |
| geometric mean | 1.004 | 1.003 |

Every program is over the floor and the mean is over the target of
0.996. This is not the verdict: the load at the start was 1.05 and
1.28, there is no run on a quiet x86-64 host, and the set is not whole.

## The whole set on a quiet arm64 host (2026-12-22)

`results/2026-12-22-arm64.tsv`: load 0.95 at the start, one core, proven
checks left out. Neither track is met.

- Track 1: geometric mean 1.001, over the target of 0.996, but four
  programs are under the floor of 0.97: `stencil-small` 0.92,
  `fixed-large` 0.94, `gather-large` 0.96, `stencil-large` 0.97 (0.968).
- Track 2: geometric mean 0.983, under the target of 1.02, with
  `fixed-small` at 0.91 as well.

What is known of the causes: In `fixed-large` the time depends on where
`malloc` puts the 2 KiB matrix: the same reference takes 0.106 s for this
loop if it starts 0 or 32 bytes into a cache line, and 0.127 s if it
starts 16 or 48 bytes in. In the stencil, LLVM keeps the elements of one
turn for the next, and moving them between registers costs more than
loading them again. In the large gather the reference has 4-byte
indices and the emitted Rust 8-byte ones. In the parser, the reference
that loops over the bytes is half as fast as `split` and `fold` on the
small text (0.254 s and 0.121 s, in a run on a busy host), so a win over it
alone would have said little.

## Both means are met, the floor is not (2026-12-22)

Two changes since the last section. The programs and references of
`pipeline` and `fixed` now fill only the lower triangle of the normal
equations, on both sides, as `cholesky` reads no more. The emitter takes
all rows of a matrix at once, writes stencils on slices, and reaches a
proven element from the start of its row.

`results/2026-12-22-arm64-rows.tsv`: load 0.44 at the start, one core,
proven checks left out.

- Track 1: geometric mean 1.027, over the target of 0.996.
- Track 2: geometric mean 1.026, over the target of 1.02.
- The floor of 0.97 is not met by two programs on either track, so
  **R4 is not met**: `fixed-large` 0.83 and `gather-large` 0.96. Every
  other program is at 0.996 or more.

What is known of the two:

- `fixed-large`: the reference has its 16 by 16 matrix on the stack, and
  the emitted Rust has it on the heap, where `malloc` starts it 16 bytes
  into a cache line. With an allocator that starts it on a line, tried by
  hand, the ratio is 1.004. Such an allocator needs `unsafe`, which the
  Rust Ruchy writes without `RUCHY_LEAN` does not have, so it is not in
  the emitter.
- `gather-large`: the fastest reference has 4-byte indices, and the
  emitted Rust has 8-byte ones, so it reads twice the bytes. Indices of 4
  bytes would need a fault for a vector too long for them, which the
  interpreter does not have.

There is still no run on a quiet x86-64 host, and the set is not frozen.

## Eight rows at a time, and 4-byte indices (2026-12-22)

The owner ruled that the floor stays and that both programs must meet it.

**`fixed-large`.** A matrix on the stack turned out not to be a
dependable fix: variants of the reference that differ only in how they
are written ran at 0.75 to 1.0 of its speed. What counts is how LLVM
pairs up the additions after it unrolls the triangle of 16 by 16. So the
emitter now takes eight rows at a time inside the innermost loop
(`src/rust/jam.rs`), where each element of the matrix is loaded once for
eight sums, in the same order.

That pays from 16 columns on. Below, LLVM unrolls the whole triangle and
does better by itself. Time without blocks over time with them, for
`fixed-small` with other numbers of columns, medians of the CPU time of 9
runs on the arm64 host and of 7 on a busy x86-64 host:

| Columns | arm64 | x86-64 |
|---|---|---|
| 4 | 0.98 | 0.83 |
| 6 | 0.61 | 0.71 |
| 8 | 0.67 | 0.64 |
| 9 | 0.81 | 0.67 |
| 10 | 0.73 | 0.67 |
| 12 | 0.88 | 0.69 |
| 14 | 0.73 | 0.73 |
| 16 | 1.22 | 1.46 |
| 20 | 1.89 | 1.47 |
| 24 | 1.70 | 1.43 |
| 32 | 1.70 | 1.39 |
| 48 | 1.56 | 1.37 |

**`gather-large`.** The indices are `u32` where the program shows that
all of them fit (`src/rust/narrow.rs`), which needs no new fault.
