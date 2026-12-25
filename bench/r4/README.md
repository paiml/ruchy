# R4 benchmark set

Programs for requirement R4 of `docs/specifications/ruchy-5.0-diet.md`: the
Rust that `ruchy transpile` writes against hand-written safe Rust. All files
of a program print the same value.

| Program | What |
|---|---|
| `dot-small`, `dot-large` | dot product of 2^15 and 2^20 `f64` in 8 sums |
| `gather-small`, `gather-large` | sum of 2^15 and 2^20 `f64` read through a vector of places |
| `stencil-small`, `stencil-large` | 3-point stencil over 2^15 and 2^20 `f64`, two sweeps a round |
| `parse-small`, `parse-large` | sum of the numbers in a text of 2^19 and 2^22 characters, modulo 2^64 |
| `pipeline-small`, `pipeline-large` | ridge regression, 512 rows of 8 and 65,536 rows of 16: normal equations, Cholesky, solve, loss |
| `fixed-small`, `fixed-large` | the same with the sizes written in the program |

## Files

- `NAME.ruchy` and `NAME.FORM.ruchy` are the Ruchy side. The first is the
  plain program, the others do the same work in another order.
- `NAME.rs` and `NAME.FORM.rs` are the references of **track 1**: only `std`,
  no `unsafe`.
- `track2/` has the references of **track 2** that call aprender's published
  primitives. Of these only `cholesky_f64` and its `solve` fit a program of
  the set, so track 2 differs from track 1 only in `pipeline` and `fixed`.
- `faster/` has versions that are faster than any reference but no reference:
  see below.

On each host the fastest file of each side counts, because the best order of
the work depends on the processor.

## Frozen

Two reviewers who wrote neither side have read every file of the set, so it is
frozen (decision 17 of the specification). `FROZEN.sha256` has the digest of
every Ruchy program and of every reference of both tracks, and
`tests/suite/frozen.rs` fails if one of them changes, goes or is added. A change
needs two such reviews again. `faster/` holds no references and may grow.

## What a reference may do

R4 asks for "the fastest safe version the reviewers can write". This is how
the set reads that:

1. It gives the same result for every input, and does the same arithmetic on
   the same values: none is left out, or replaced by algebra.
2. Every round does all its work, and is over before the next one begins.
   Nothing is kept from an earlier round.
3. The order of steps that do not need each other is free. So are unrolling,
   several rows or pieces at a time, the layout of data, the width of
   integers, work done for nothing, and how checks are made.
4. Sizes are known where the Ruchy program knows them: `fixed` has them in the
   program, `pipeline` gets them when it runs.
5. The method is one that Ruchy can be written in too (owner ruling,
   2026-12-23, asked about `parse`).

The references do not check whole numbers for overflow. The emitted Rust
checks what Lean has not proven to fit.

`parse` counts modulo 2^64 in every form, so all of them give the same for
every text, also for one with a number of 40 digits. The Ruchy files say so
with `wrapping_add` and `wrapping_mul`. That is worth a lot here: with `+` and
`*`, which stop the program when a number does not fit, no form is faster than
the plain one, and that takes 3.2 times as long as the best form on arm64 and
2.8 times on x86-64.

The Ruchy forms use the same methods as the references, so R4 compares what
the two compilers make of the same idea. The plain programs show what a user
gets without that work.

## Faster than the references

`faster/parse-*.lanes16.rs` reads 16 pieces of the text at once with 32-bit
integers, 4 to a vector register. On arm64 it takes about 0.7 of the time of
the best reference; on x86-64, built for any such processor, it is several
times slower than that. Ruchy has no 32-bit integers, so by rule 5 it is no
reference. It shows what R4 does not claim.

## Measure

`RUCHY_LEAN=/path/to/lean cargo test --release --test r4 -- --ignored --nocapture`

There is no verdict where the 1-minute load at the start is 1.0 or more, or
where the run cannot be held to one core. The tables are in `results/`, and
`HISTORY.md` tells how the set and the figures got here.
