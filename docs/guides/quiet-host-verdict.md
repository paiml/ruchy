# Quiet-Host Benchmark Verdict Runbook (R3, R4, R5)

This guide documents how to run quiet-host verdicts for requirements **R3**,
**R4**, and **R5** of `docs/specifications/ruchy-5.0-diet.md` on Linux
`x86_64` and `aarch64` hosts.

> **WARNING: Never claim or record a verdict from a loaded host.**
> If the 1-minute load average at the start of a run is `1.0` or higher, or if
> a single-core suite (`R4` or `R5`) cannot be held to one core with `taskset`,
> the run prints numbers for inspection only and **produces no verdict**.

## Quiet-Host Requirements

Before running any benchmark suite:

1. **1-minute load average `< 1.0`**: confirm `/proc/loadavg` reports a
   1-minute load strictly below `1.0` with no concurrent builds, tests, or
   background CPU-heavy jobs.
2. **CPU pinning (`taskset`)**:
   - **R4** builds across all cores and internally selects and pins the fastest
     core via `taskset` per benchmark binary. Do **not** wrap the `R4` command
     in an outer `taskset -c N`, because `tests/r4.rs` queries
     `std::thread::available_parallelism()` and restricts its core scan to
     `0..cores` (which forces `cpu0` when wrapped in a 1-core `taskset`).
   - **R5** (both `--test r5` and `the_rate_of_code_generation`) must be
     wrapped in an outer `taskset -c N` to hold the entire run to one core `N`.
   - **R3** runs across all cores without `taskset`, because `cargo build` is
     allowed to use every core.
3. **Frozen benchmark sets intact**: `bench/r4/FROZEN.sha256`,
   `bench/r5/FROZEN.sha256`, `bench/r5/absolute.tsv`, and
   `bench/r4/results/*.tsv` must pass integrity and schema checks (also
   enforced in Rust by `tests/suite/frozen.rs`).

## 1. Pre-Flight Verification

Run the zero-Python verifier from the repository root to check both the frozen
benchmark sets and the host quietness gate in one command:

```sh
ruchy run scripts/verify-r3-r4-r5-frozen.ruchy -- --check --check-quiet-host
```

If either check fails, stop and resolve the issue before measuring. To verify
the script's own failure modes:

```sh
ruchy run scripts/verify-r3-r4-r5-frozen.ruchy -- --self-test
```

## 2. Running R4 (Transpiled Rust vs. Safe Rust References)

`R4` requires Lean 4.37.1 (`RUCHY_LEAN`) so proven bounds checks are omitted in
the emitted Rust. Run without an outer `taskset` so `tests/r4.rs` can compile
on all cores and pin each timed benchmark to the fastest core internally:

```sh
RUCHY_LEAN=/path/to/lean cargo test --release --test r4 -- --ignored --nocapture
```

See `bench/r4/README.md` for track 1 / track 2 definitions, reference rules,
and recorded result tables in `bench/r4/results/`.

## 3. Running R5 (JIT Speedup, Startup Latency, and Codegen Rate)

Pin both `R5` commands to one core `N` and run the benchmark binary with
`--test-threads=1`:

```sh
taskset -c N cargo test --release --test r5 -- --ignored --nocapture --test-threads=1
taskset -c N cargo test --release --lib the_rate_of_code_generation -- --ignored --nocapture
```

`R5` checks three criteria (see `bench/r5/README.md`):

- **Machine code**: geometric mean at least `3x` the interpreter over the 12
  frozen programs (median of 5 runs), and each program within its per-arch
  limit in `bench/r5/absolute.tsv`.
- **First result**: median of 50 process starts to first byte under `10 ms`.
- **Code generation**: at least `1,000,000` IR operations per second on one
  core.

## 4. Running R3 (Edit-to-Result Latency vs. `cargo`)

Run `R3` on all cores (do not wrap with `taskset`):

```sh
cargo test --release --test r3 -- --ignored --nocapture
```

`R3` edits a constant in `main` 10 times per program and compares the median
edit-to-result time of `ruchy run` against `cargo build --release` (both clean
and incremental) plus executing the reference binary.

## Architecture Notes (`x86_64` vs. `aarch64`)

- **`aarch64`**: `bench/r5/absolute.tsv` contains frozen per-program limits
  for `aarch64`, so `R3`, `R4`, and `R5` can all produce full verdicts on a
  quiet `aarch64` host.
- **`x86_64`**: `bench/r5/absolute.tsv` does not yet contain `x86_64` limits
  because no quiet `x86_64` baseline has been frozen and reviewed. On `x86_64`,
  `R5` prints measured timings alongside a `measured + 10%` column and fails
  the absolute-limit check until `x86_64` limits are recorded and signed off
  under the two-reviewer freeze policy (`bench/r5/README.md`).
