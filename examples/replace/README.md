# Faster functions in a crate that is not Ruchy

`meter` says how loud a piece of sound is. Two of its functions took the
time, `peak` and `energy`. Their bodies in [`src/level.rs`](src/level.rs)
were written by `ruchy replace` from [`meter.ruchy`](meter.ruchy). The loops
they were are still in [`src/before.rs`](src/before.rs), to compare with.

The crate has no dependency. To build it you do not need Ruchy.

## See what it gains

```sh
cargo run --release
```

On an x86-64 server that other programs used too (Xeon W-3245, 2026-12-22),
so not a verdict:

| Function | Samples | Before (ns) | Now (ns) | Times faster |
|---|---|---|---|---|
| `peak` | 64 | 35 | 18 | 1.9 |
| `peak` | 1,024 | 413 | 192 | 2.2 |
| `peak` | 16,384 | 6,465 | 2,884 | 2.2 |
| `energy` | 64 | 67 | 22 | 3.0 |
| `energy` | 1,024 | 1,320 | 111 | 11.9 |
| `energy` | 16,384 | 21,385 | 2,470 | 8.7 |

- `peak` gives the same bits as before.
- `energy` does **not**: it adds the squares up in another order, which is
  why it can be faster. `ruchy replace` does that only with `--new-order`.
  It then prints the most that a result moved among 4,000 inputs of ordinary
  size, here less than 0.0005% of it. That is not a limit: for 441,000
  samples that are all 0.7, the two results differ by 0.4%, and the new one
  is nearer to the exact sum.

## Do it in your own crate

1. Put the slow function in a file that uses nothing else of your crate, and
   write in Ruchy what it has to give, as `peak` in `meter.ruchy`.
2. Let Ruchy write the body, time it and compare it. It changes the file only
   if the new body is faster and gives the same result as the old one for
   every input it tries. With `--new-order` it has to give what the
   definition gives instead:

   ```sh
   ruchy replace meter.ruchy:peak src/level.rs:peak
   ruchy replace --new-order meter.ruchy:energy src/level.rs:energy
   ```

   With `--dry-run` it changes nothing, and with `--report page.html` it
   writes a page with everything it measured. On x86-64, `--avx2` also tries
   each body compiled for AVX2, for a processor that has it. That takes one
   `unsafe`, for the call.
3. Have your CI run this. It fails if the body and its definition no longer
   match, and measures nothing:

   ```sh
   ruchy replace --check src/level.rs
   ```

The first try at `energy`, with 32 sums side by side, was slower than the
loop for 32 samples, so nothing was changed. With 16 it is faster at every
length tried.
