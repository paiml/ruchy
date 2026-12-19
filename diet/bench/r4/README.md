# R4 benchmark set (not complete, not frozen)

Programs for requirement R4 of `docs/specifications/ruchy-5.0-diet.md`:
the Rust that `ruchy transpile` writes against hand-written safe Rust.
Each `NAME.ruchy` has a reference `NAME.rs` that uses only `std` and no
`unsafe` (track 1). Both print the same value.

| Program | What | Reference |
|---|---|---|
| `dot-small`, `dot-large` | dot product of 2^15 and 2^20 `f64`, 8 sums | `chunks_exact(8)`, 8 sums |
| `stencil-small`, `stencil-large` | 3-point stencil over 2^15 and 2^20 `f64`, two sweeps a round | `windows(3)` |

Still missing, so R4 cannot be judged from this set: the gather kernel
(the language has no way yet to make a vector of indices of a given
length), the parser (no access to the bytes of a `Str` yet), the
pipeline, and track 2. One author wrote both sides of every program
here; R4 asks for references reviewed by two people who wrote neither
side before the set is frozen.

Measure: `RUCHY_LEAN=/path/to/lean cargo test --release --test r4 -- --ignored --nocapture`.

One run by hand on a loaded host, proven checks left out (reference
time over the time of the emitted Rust): `dot-large` 0.99, `dot-small`
0.99, `stencil-large` 1.00, `stencil-small` 0.99; geometric mean 0.995.
Above the floor of 0.97, under the target of 1.05: the measuring test
fails, as it should.
