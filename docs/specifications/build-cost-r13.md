# Build Cost (R13) Specification and Self-Testing Verifier

- **Status**: Specification and self-testing verifier (`paiml/ruchy#743`).
- **Target Milestone**: `v5.24.0`
- **Requirement**: `R13` (`docs/specifications/ruchy-5.0-diet.md`; moved from `#436` by owner ruling on `2026-12-24`).
- **Verifier**: `scripts/verify-build-cost-r13.ruchy` (zero-Python `Ruchy 5.22.0 + POSIX awk`, self-testing).
- **Compiler / Caps Impact**: Zero edits to `src/`, `Cargo.toml`, `Cargo.lock`, `allowlist.txt`, or `tests/` (`0%` `build-ruchy` impact).

---

## 1. R13 Build Time and Peak-RSS Targets

Requirement `R13` asks for a clean release build of the `ruchy` binary that is ten times cheaper in wall-clock time and peak memory than building the old tree.

### 1.1 Reference Baseline and Targets (`paiml/ruchy#743`)

Reference command: clean `cargo build --release --locked --bin ruchy`, median of 3 runs, 8 processors of an x86-64 host with concurrent workload, `rustc 1.100.1`:

| Metric | Old tree (`9d999b8d`) | 2026-12-24 (4 code units) | R13 Target (10x reduction) |
|---|---|---|---|
| Wall time | `370 s` | `61 s` | `37 s` (`<= 37.0 s`) |
| Processor time | `605 s` | `149 s` | _(not set)_ |
| Peak memory (RSS) | `1.96 GB` | `1.2 GB` | `0.2 GB` (`<= 204.8 MiB`) |

Additional reference point from `#743`: with `rustc 1.95.0` on a quieter host, the same clean build took `30 s` wall time and `79 s` processor time.

### 1.2 Unit Convention for Peak RSS

`/usr/bin/time -v` reports `Maximum resident set size (kbytes)` in binary KiB (`1024 B`). Dividing by `1024` yields MiB (`1024^2 B`):

- Verifier ceiling (`R13_MAX_RSS_MIB`): `204.8 MiB` (`0.2 GiB = 0.2 * 1024 MiB = 209,715.2 KiB`).
- Strict SI note: `0.2 GB` (`200,000,000 B`) corresponds to `190.73 MiB`. Any build claiming strict SI compliance should also check `rss_mib <= 190.73`.

### 1.3 Open Architectural Question (`#743`)

As recorded in `#743`, a single crate cannot get near the `0.2 GB` peak-memory target during optimized codegen; splitting the compiler into multiple crates might reduce per-invocation peak RSS. Whether the `0.2 GB` memory target remains the right target is an explicit owner decision that precedes any crate-splitting refactor.

---

## 2. Static Build-Cost Invariants Verified on `origin/main`

The following static invariants hold on `origin/main`. Subsections 2.1 (root build dependencies and `allowlist.txt`), 2.2 (`[profile.release]`), and 2.4 (`bench/caps/limits.tsv` `build-ruchy` caps) are enforced by `ruchy run scripts/verify-build-cost-r13.ruchy -- --check`; lockfile-level `[dev-dependencies]` and workspace-member dependency enforcement are additionally verified by `tests/suite/deps.rs`.

### 2.1 Zero Third-Party Build Crates (`Cargo.toml` and `allowlist.txt`)

- Root `Cargo.toml` has empty `[dependencies]` (and no `[build-dependencies]`, `[dependencies.<crate>]`, or `[target.<cfg>.dependencies]` / `[target.<cfg>.build-dependencies]` entries): `cargo build --release --locked --bin ruchy` compiles zero third-party or workspace dependencies (enforced by `--check`).
- Root `Cargo.toml` `[dev-dependencies]` contains only the five dependency-free `paiml/aprender` leaf crates (`aprender-fft`, `aprender-rand`, `aprender-solve`, `aprender-sparse`, `aprender-tensor`, pinned to `=0.83.1`), verified against `Cargo.lock` by `tests/suite/deps.rs`.
- `allowlist.txt` enumerates the 20 permitted `paiml` crates (`ruchy`, 5 `aprender-*` crates, and 14 `ruchy-*` workspace leaf crates) with zero duplicates and zero external third-party crates (enforced by `--check`).

### 2.2 Release Profile Settings (`Cargo.toml` `[profile.release]`)

| Key | Required Value | Build-Cost Rationale |
|---|---|---|
| `strip` | `true` | Strips function symbols (~20% of binary size) while preserving panic file/line metadata. |
| `codegen-units` | `2` | Reduces duplicated monomorphized code relative to the default (`16`), keeps the binary ~3% smaller than `4`, and avoids the single-threaded `+18%` CPU penalty of `1`. |
| `lto` | `"off"` | Avoids the ~25% build CPU-time penalty of cross-unit LTO optimization. |

### 2.3 Workspace Leaf Isolation (`Cargo.toml` `[workspace].members`)

The root workspace declares 15 members: `.` (`ruchy`) and 14 zero-dependency leaf crates under `crates/ruchy-*` (enumerated in root `Cargo.toml` `[workspace].members` and `allowlist.txt`, and audited by `tests/suite/deps.rs`). Because root `[dependencies]` and `[build-dependencies]` are empty (enforced by `--check`), building `--bin ruchy` does not compile any of these leaf crates.

### 2.4 CI `build-ruchy` Instruction-Count Caps (`bench/caps/limits.tsv`)

Every pull request is gated by `valgrind` instruction counts on `rustc` checking `src/lib.rs` (`bench/caps/limits.tsv`):

| Machine | Measure | Limit (`origin/main`) |
|---|---|---|
| `aarch64` | `build-ruchy` | `14656598766` |
| `x86_64` | `build-ruchy` | `15036227250` |

The static verifier asserts that `bench/caps/limits.tsv` has a valid schema, zero duplicate keys, strictly positive finite base-10 integer limits, and at least one `build-ruchy` row (anti-vacuity).

---

## 3. Reproducible Clean-Build Measurement Protocol

To collect an R13 measurement for `cargo build --release --locked --bin ruchy`:

1. **Preconditions**:
   - Ensure the host 1-minute load average is strictly `< 1.0` before each trial.
   - Record `rustc --version`, `cargo --version`, `uname -m`, CPU core count (`nproc`), and pre-run `/proc/loadavg`.
2. **Three Independent Clean Builds**:
   Run three clean builds using isolated target directories (or `cargo clean` before each run):
   ```sh
   for i in 1 2 3; do
     tmp_target="$(mktemp -d)"
     CARGO_TARGET_DIR="$tmp_target" \
       /usr/bin/time -v cargo build --release --locked --bin ruchy \
       2> "build-r13-run-${i}.time"
     rm -rf -- "$tmp_target"
   done
   ```
3. **Metric Extraction (Median of 3)**:
   From each `build-r13-run-${i}.time`:
   - **Wall time (`wall_s`)**: parse `Elapsed (wall clock) time (h:mm:ss or m:ss)` and convert to decimal seconds.
   - **Peak RSS (`rss_mib`)**: parse `Maximum resident set size (kbytes)` and divide by `1024`.
   - **Processor time (informational)**: sum `User time (seconds)` and `System time (seconds)`.
   Take the median of the three `wall_s` values and the median of the three `rss_mib` values.
4. **Fail-Closed Target Gate**:
   ```sh
   ruchy run scripts/verify-build-cost-r13.ruchy -- --check-measurement <median_wall_s> <median_rss_mib>
   ```

---

## 4. Verifier CLI Specification (`scripts/verify-build-cost-r13.ruchy`)

`scripts/verify-build-cost-r13.ruchy` is a zero-Python `Ruchy 5.22.0 + POSIX awk` verifier compatible with both `gawk` and `mawk`.

### 4.1 Modes

```sh
# 1. Validate static build-cost invariants in REPO_ROOT (defaults to '.')
ruchy run scripts/verify-build-cost-r13.ruchy -- --check [--] [REPO_ROOT]

# 2. Fail-closed check of measured release build wall time (s) and peak RSS (MiB)
ruchy run scripts/verify-build-cost-r13.ruchy -- --check-measurement <wall_s> <rss_mib>

# 3. Run exhaustive self-test suite against isolated temporary fixtures
ruchy run scripts/verify-build-cost-r13.ruchy -- --self-test

# 4. Print usage message (exits 2)
ruchy run scripts/verify-build-cost-r13.ruchy -- --help
```

### 4.2 Exit Codes

- `0`: All checks passed.
- `1`: One or more invariant, schema, anti-vacuity, input-validation, or target checks failed.
- `2`: Invalid CLI arguments or usage/help invocation.

### 4.3 Fail-Closed Validation Rules

- **`--check`**: Fails on empty or symlinked `REPO_ROOT`; missing, empty, or symlinked `Cargo.toml`, `allowlist.txt`, or `bench/caps/limits.tsv`; control characters; missing, duplicate, or altered `[profile.release]` (`strip = true`, `codegen-units = 2`, `lto = "off"`); non-empty root `[dependencies]`, `[build-dependencies]`, `[dependencies.<crate>]`, `[build-dependencies.<crate>]`, target-scoped build/runtime dependency tables, or inline/dotted overrides; empty/duplicate/malformed/non-`paiml` entries in `allowlist.txt` or missing `ruchy`; or malformed/non-positive/duplicate rows or zero `build-ruchy` rows in `bench/caps/limits.tsv`.
- **`--check-measurement`**: Rejects missing, empty, multiline, non-numeric, negative, zero, `NaN`, `Inf`, scientific-notation, or over-target (`wall_s > 37.0` or `rss_mib > 204.8`) inputs using exact base-10 decimal comparison (immune to IEEE-754 binary64 boundary rounding).
- **`--self-test`**: Asserts all failure modes above plus dash-prefixed `TMPDIR`, `=`-containing relative paths, and `gawk`/`mawk` compatibility before reporting pass.
