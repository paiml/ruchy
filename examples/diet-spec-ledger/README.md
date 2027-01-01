# diet-spec-ledger

Standalone, zero-dependency, `#![forbid(unsafe_code)]` Rust crate implementing a
deterministic R1–R13 compliance ledger for the Ruchy 5.0 diet specification
(`docs/specifications/ruchy-5.0-diet.md`).

## Overview

- **Requirement Coverage (`R1`–`R13`)**: Validates that all 13 specification
  requirements are present with no duplicates and in canonical order (`R1`..`R13`)
  regardless of input ordering.
- **Exact Checked-Integer Comparisons**: Evaluates absolute caps/targets and
  rational basis-point (`bps`, 10,000 = 1.0000x) thresholds using checked `u128`
  cross-multiplication, avoiding floating-point NaN, infinity, and signed-zero
  hazards.
- **Fail-Closed Waiver Validation**: A `Waived` requirement must carry a
  non-empty `release_tag` matching the evaluated release, a non-empty rationale,
  and `single_release_only == true`. Expired, cross-release, non-single-release,
  or unjustified waivers are rejected as `Fail`.
- **Verdict Lattice**:
  - Per-requirement: `Pass`, `Waived`, `Fail`, `NotMeasured`.
  - Release-level:
    - `Approved`: all 13 requirements accounted for, `0` `Fail`, `0`
      `NotMeasured`, `0` `Waived`.
    - `ApprovedWithWaiver`: all 13 requirements accounted for, `0` `Fail`, `0`
      `NotMeasured`, and `>= 1` valid single-release `Waived`.
    - `Rejected`: any `Fail` or `NotMeasured` requirement.
- **Canonical Receipt & Digest**: Validates all strings against C0, DEL, C1,
  Line/Paragraph Separators (`U+2028`/`U+2029`), and Bidi controls; enforces a
  strict `MAX_RECEIPT_BYTES` (`65_536`) bound before every append; emits
  canonical RFC 8259 JSON; and computes a domain-separated pure-Rust FIPS 180-4
  SHA-256 digest.

## Usage

```bash
cargo test
cargo run -- --verify-all
cargo run -- --print-digests
```

## Verification

```bash
ruchy run scripts/verify-diet-spec-ledger.ruchy -- --self-test
ruchy run scripts/verify-diet-spec-ledger.ruchy -- --check
```
