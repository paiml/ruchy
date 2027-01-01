# What Ruchy may cost

`limits.tsv` holds one limit for each measure and machine: `<machine> <measure> <limit>`. The `caps` job of CI measures every pull request on x86-64 and arm64. It is red, and the pull request cannot be merged, when a measure is over its limit, has none, or was not taken. The time CI takes is measured every night.

| Measure | What is counted |
|---|---|
| `binary-bytes` | the size of the release binary |
| `build-ruchy` | instructions of `rustc` to check `src/lib.rs` |
| `transpile-*` | instructions of `ruchy transpile` on a program of `bench/r4` |
| `rustc-*` | instructions of `rustc -O` on the Rust it wrote |
| `run-*` | instructions of the program that gave |
| `jit-*` | instructions of `ruchy run --engine jit`, small input, a twentieth of the rounds |
| `longest-ci-job-seconds` | seconds of the longest CI job on a machine of GitHub, median of the last ten green runs on `main` |

Instructions are counted by `valgrind` with Rust 1.95.0. A count is not a time: a change can run fewer instructions and be slower. Times are measured on a quiet host by `tests/r3.rs`, `tests/r4.rs` and `tests/r5.rs`.

## Do the counts repeat?

Yes. They were taken 28 times on GitHub's machines (Intel, AMD, Neoverse N2 and V3; valgrind 3.22 and 3.26). The binary's size and the counts of running programs were the same to 0.005%, building Ruchy to 0.012%, `transpile` to 0.16% and `rustc` to 0.24%.

That holds on one image. The limits come from `ubuntu-26.04` and `ubuntu-24.04-arm`, and the job names both. On `ubuntu-24.04`, with an older C library and an older valgrind, `transpile` takes 4 to 6% more instructions on x86-64: a new image needs new measurements of the same commit.

## The limits

- At most 1% over the highest count or size of five CI runs. For `transpile`, `rustc`, `run` and `jit` that is about six times the widest spread between those runs (0.17%).
- 240 seconds for the longest CI job; it was 174. Jobs on our own machines are not counted.

Each release sets the limits to what it measured plus 1%, and never above the old limit: a limit is loosened only by a ruling of the owner. For 5.21.0 that made 39 of them tighter, by up to 33%, and one looser, by the last ruling below.

Loosened so far:

- On 2026-12-24 the owner had four limits set again, on both machines: `run-dot-large`, `rustc-dot-large`, `rustc-parse-large` and `jit-parse-large`. They had been measured on the programs of `bench/r4` before those got their fastest form on both sides (#705) and were frozen. The new ones are 1% over the counts of run 51433550261, with the frozen programs. `dot-large` runs about 70% more instructions than before; in R4 on a loaded arm64 host it had 0.99 times the speed of the Rust it is compared with.
- On 2026-12-24 the owner ruled that `build-ruchy` gets a new limit at the release of 5.21.0, "set to the measured value plus 1%", and that later releases have to stay under it. The code had grown by about 19% since the limit was set, most of it `ruchy replace` and the writer of Rust. The new ones are 1% over the counts of run 51545980577. They hold from the pull request that set them: the owner wants no gate to wait for a number of green nights, but small steps all the time.
- On 2026-12-25 the owner had `rustc-stencil-large` on aarch64 raised by 0.9%, to 1% over the highest count of six CI runs, 759,308,536. That was 99.94% of the old limit, so a small variation could have stopped an unrelated pull request.
- On 2026-12-30 the owner ruled to raise `build-ruchy` by 5% temporary headroom on both machines (`15,448,941,371` on `x86_64` and `15,060,755,631` on `aarch64`) for the `v5.22.0` glue-script built-ins pull requests, and re-tightened it to measured plus 1% (`15,036,227,250` on `x86_64` and `14,656,598,766` on `aarch64`) in the `v5.22.0` release pull request.
- On 2027-01-01 `build-ruchy` was given 5% temporary headroom on both machines (`15,788,038,613` on `x86_64` and `15,389,428,705` on `aarch64`) for the `v5.23.0` scripting-stdlib pull requests (#865, #867), and re-tightened to measured plus 1% (`15,389,126,151` on `x86_64` and `15,001,103,966` on `aarch64`) in the `v5.23.0` release pull request.

```sh
scripts/measure-caps.sh caps.tsv          # needs valgrind and Rust 1.95.0; a few minutes
scripts/check-caps.sh caps.tsv bench/caps/limits.tsv
```
