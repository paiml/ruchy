# Release Caps Ratchet and Nightly Quiet-Host Gate Specification

- **Status**: Specification and self-testing Ruchy verifier (`paiml/ruchy#675`).
- **Target Milestone**: `v5.24.0`
- **Caps Table**: `bench/caps/limits.tsv` (`<machine>\t<measure>\t<limit>`)
- **Verifier**: `scripts/verify-release-caps-ratchet.ruchy` (zero-Python Ruchy + `awk`, self-testing)

---

## 1. Scope

This specification governs the two release-level cap mechanisms tracked by `paiml/ruchy#675`:

1. **Nightly quiet-host wall-clock gate and CI job-time collection.**
2. **The `+1%` release-cut ratchet** that monotonically tightens `bench/caps/limits.tsv` at each release unless an explicit owner ruling is recorded.

Pull-request instruction counts and binary-size checks already block merges immediately (with no multi-night wait period). This specification defines the quiet-host precondition and release-cut ratchet rules without modifying compiler sources or `bench/caps/limits.tsv`.

---

## 2. Quiet-Host Nightly Wall-Clock Gate

Wall-clock timing is sensitive to host contention and is therefore gated by a fail-closed quiet-host check:

1. **Quiet-host threshold**: The host's 1-minute load average MUST be strictly less than `1.0` (`loadavg < 1.0`).
2. **Fail-closed behavior**: If the supplied or sampled 1-minute load average is `>= 1.0`, missing, or non-numeric, the gate MUST fail closed rather than recording noisy wall-clock measurements.
3. **CI job-time collection**: `github\tlongest-ci-job-seconds` is collected from GitHub Actions job records (median of the last ten green runs on `main`) and is subject to the same ratchet and ruling discipline as instruction-count and binary-size limits.
4. **No multi-night wait rule**: Limits take effect immediately upon merge or release cut; no multi-night soak window is required.

---

## 3. `+1%` Release-Cut Ratchet

At each release cut, every measured cap in `bench/caps/limits.tsv` is ratcheted from the release's measured value `m` (a strictly positive integer):

```text
candidate = ceil(m * 1.01)
          = floor((m * 101 + 99) / 100)
          = m + floor((m + 99) / 100)
```

### 3.1 Monotonic Tightening Invariant

For every `<machine>\t<measure>` row in `bench/caps/limits.tsv`:

- **Exact key-set parity**: The measured TSV MUST contain the exact same `<machine>\t<measure>` key set as the prior `limits.tsv` (zero missing keys, zero unexpected extra keys, zero duplicate keys).
- **Tightening or holding (`candidate <= old_limit`)**: Passes automatically. The new release limit is `candidate`.
- **Loosening (`candidate > old_limit`)**: Forbidden by default. The ratchet verifier MUST fail loudly and name every offending `<machine>\t<measure>` key along with `old_limit`, `measured`, and `candidate`.
- **Explicit owner ruling override**: Loosening is permitted only when `--allow-loosen <ruling-ref>` is explicitly passed with a non-empty visible-ASCII ruling reference (and the ruling is documented in `bench/caps/README.md`).

### 3.2 `bench/caps/limits.tsv` Schema

- Line 1 MUST be the exact header comment: `# <machine>\t<measure>\t<limit>; see README.md`.
- Every subsequent line MUST have exactly 3 tab-separated fields: `<machine>`, `<measure>`, `<limit>`.
- `<machine>` and `<measure>` match `^[A-Za-z0-9_.-]+$`.
- `<limit>` is a strictly positive base-10 integer (`^[1-9][0-9]*$`, at most 15 digits for exact integer arithmetic).
- No blank lines, no duplicate `<machine>\t<measure>` keys, and no control characters.
- Anti-vacuity: an empty file or a file with zero data rows is a hard failure.

---

## 4. Verifier CLI Contract

`scripts/verify-release-caps-ratchet.ruchy` is a zero-Python Ruchy + `awk` script supporting three modes:

```sh
# 1. Self-test all failure and success modes against isolated temporary fixtures
ruchy run scripts/verify-release-caps-ratchet.ruchy -- --self-test

# 2. Validate bench/caps/limits.tsv schema, non-emptiness, and key uniqueness
ruchy run scripts/verify-release-caps-ratchet.ruchy -- --check-limits bench/caps/limits.tsv

# 3. Evaluate a release-cut ratchet with optional quiet-host loadavg and owner ruling
ruchy run scripts/verify-release-caps-ratchet.ruchy -- --ratchet OLD_LIMITS.tsv MEASURED.tsv \
  [--loadavg 0.35] [--allow-loosen owner-ruling-YYYY-MM-DD]
```

Exit status is `0` on pass and non-zero on any schema violation, vacuous input, noisy host (`loadavg >= 1.0`), key-set mismatch, or unapproved limit loosening.
