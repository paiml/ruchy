# How the R4 figures came about

The measurements of this set in the order they were made. Each section says
what was true of the set and the emitter at that time. What holds now is in
`README.md`.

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

## 2026-12-23: a reviewer beats three references

An outside reviewer was asked to write faster safe Rust than the references,
and did for three programs. Both sides of the set now have these methods.

- **`parse`**, 9 to 10% faster: the pieces add to one sum or two, not to one
  each, which leaves registers for more pieces. References have 9 and 10
  pieces on arm64 now, the Ruchy side 13, and both have 3 on x86-64.
- **`pipeline-large`**, 10 to 11%: tiles of 4 x 4 and 4 x 8 sums over blocks of
  64 rows, as `fixed-large` had them already.
- **`stencil-small`**, 4%, and 8% after some trials: the sweep is a call that
  the compiler does not write into `main`. The Ruchy form with a call copied
  the vector it writes on every call. The emitter now sees that nothing reads
  the old one again and gives it away (`src/rust/last.rs`).

The reviewer found as well that the forms of `parse` in pieces go on where the
plain program stopped, at a number of more than 64 bits. All forms count modulo
2^64 since.

## 2026-12-23: frozen

The set as #705 left it is frozen: 70 files, by the digests in
`FROZEN.sha256`. Its two reviewers wrote neither side.

## 2026-12-24: the frozen set on a quiet arm64 host

`results/2026-12-24-arm64.tsv`: track 1 is met, 1.008 against 0.996, the
slowest program at 0.998 against 0.97. Track 2 is not, 1.008 against 1.02. The
two tracks give the same figure: the fastest reference of a program is the same
on both, but for `fixed-large`, where the two are equally fast. So the
primitives of `aprender` give a reference nothing here that safe Rust with only
`std` does not have, nor do they give the Ruchy side more.

## 5.21.0

The Rust that 5.21.0 writes for the 26 programs of the frozen set, with proofs
and without, is byte for byte the Rust written at 2926bc7f0, and the programs,
the references and `tests/r4.rs` did not change either. So the figures of
2026-12-24 above are those of 5.21.0, and it was not timed again.
