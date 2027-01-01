# `lang-next` — Ruled Specification and Pre-Registered Intent Corpus

- **Status**: Specification and pre-registered intent corpus only (zero compiler implementation slots until quorum-ruled with at least two model families).
- **Tracking Issue**: `paiml/ruchy#224`
- **Target Milestone**: `v5.24.0`
- **Corpus**: `corpus/lang-next/intents.jsonl` (40 pre-registered intents)
- **Verifier**: `scripts/verify-lang-next-corpus.ruchy` (zero-Python `ruchy` + `awk`, self-testing)

---

## 1. Purpose and Scope

`lang-next` defines a human-level front end for Ruchy in which spoken intent (`voice`), declarative specifications (`yaml`), and concise scripting (`script`) all lower into a single, schema-constrained YAML intermediate and compile deterministically to verified Rust carrying `pv` contracts and tests.

This document specifies:

1. The five non-negotiable architectural rules governing `lang-next`.
2. The versioned YAML intermediate schema (`lang-next/v1`).
3. The named refusal taxonomy and deterministic refusal behavior.
4. The pre-registered intent corpus (`corpus/lang-next/intents.jsonl`) fixed prior to any compiler implementation.
5. The falsification protocol and acceptance floors.
6. The structured ownership decision record for `whisper.apr`.

No compiler, runtime, or workspace crate code is added by this specification.

---

## 2. End-to-End Pipeline

```text
  voice  ──(whisper.apr, local)──► text ──(apr, schema-constrained)──┐
  yaml   ────────────────────────────────────────────────────────────┼──► YAML Intermediate (lang-next/v1)
  script ────────────────────────────────────────────────────────────┘
                                                                          │
                                           (ruchy deterministic front end)│
                                                                          ▼
                                                                      Ruchy IR
                                                                          │
                                                        (ruchy transpile) │
                                                                          ▼
                                                     Rust + pv contract + tests ──► Pull Request
```

---

## 3. Five Design Rules

1. **The model never writes Rust.**
   Any language model in the path emits only a schema-valid `lang-next/v1` YAML intermediate under constrained decoding. Everything downstream of the YAML intermediate is a deterministic compiler. This keeps the non-deterministic surface small, inspectable, and refusable by name.

2. **Every construct carries a `pv` contract template, or the compiler refuses by name.**
   No construct may enter the `lang-next/v1` intermediate without an explicit, named `pv` contract template defining its preconditions, postconditions, and resource bounds. A missing or unrecognized contract template is a hard refusal (`MISSING_CONTRACT`).

3. **Voice is an untrusted channel.**
   Spoken intent is treated as untrusted input. A voice-originated intent may only produce a reviewable pull request containing the lowered intermediate, generated Rust, `pv` contract, and tests. It may never directly trigger deployments, file deletions, shell execution, network requests, or state mutations (`UNTRUSTED_SIDE_EFFECT`).

4. **One intermediate, three surfaces.**
   `voice`, `yaml`, and `script` all lower to the identical `lang-next/v1` YAML intermediate. There is one deterministic compiler, one contract checker, and one Rust emitter — never three divergent compilers.

5. **Sovereign end-to-end boundary.**
   Every component in the path stays inside the sovereign local toolchain boundary: `whisper.apr` for local speech-to-text, `apr` for schema-constrained intent lowering, and `ruchy` for deterministic compilation to Rust with `pv` contracts and tests. No external cloud APIs or third-party runtime dependencies are permitted in the compilation path.

---

## 4. YAML Intermediate Schema (`lang-next/v1`)

Every lowered intent MUST conform to the following deterministic YAML schema:

```yaml
schema_version: "lang-next/v1"
id: "LN-001"                      # Unique pre-registered or generated identifier
surface: "voice"                  # Enum: voice | yaml | script
entry: "clamp_score"              # Valid ASCII Rust identifier (non-keyword)
inputs:
  - name: "value"
    type: "f64"                   # Bounded scalar/collection type
  - name: "lo"
    type: "f64"
  - name: "hi"
    type: "f64"
outputs:
  type: "f64"
contract:
  template: "pv.bounds.clamp_f64" # Mandatory named pv contract template
  requires:
    - "lo <= hi"
    - "is_finite(value) && is_finite(lo) && is_finite(hi)"
  ensures:
    - "result >= lo && result <= hi"
limits:
  max_loop_iters: 1024            # Explicit static upper bound (> 0)
  max_alloc_bytes: 65536          # Explicit static memory bound (> 0)
  effects: "pure"                 # Default profile: pure only (no IO/net/shell)
body:
  - op: "clamp"
    args: ["value", "lo", "hi"]
    out: "result"
```

### 4.1 Schema Invariants

- **Bounded types only**: `i64`, `u64`, `u16`, `u8`, `usize`, `f64`, `f32`, `bool`, `Option<T>`, fixed-arity tuples `(T1, T2, ...)`, `str[max_bytes]`, `vec<T, max_len>`, fixed `record`, and closed `enum`. Unbounded strings, unbounded vectors, raw pointers, and dynamic trait objects are forbidden.
- **Bounded resources**: `limits.max_loop_iters` and `limits.max_alloc_bytes` are mandatory positive integers. Recursion without a statically verified termination measure is rejected (`UNBOUNDED_RESOURCE`).
- **Pure default profile**: `limits.effects` defaults to `"pure"`. Any request for network calls, filesystem deletion/mutation, shell execution, or production deployment is refused (`UNTRUSTED_SIDE_EFFECT`).
- **Deterministic key order and strict fields**: Unknown keys, missing required keys, or type mismatches fail schema validation before lowering (`SCHEMA_VIOLATION`).

---

## 5. Named Refusal Taxonomy

The deterministic front end MUST refuse invalid or unsafe intents with one of five named refusal codes:

| Refusal Code | Meaning | Required Compiler Behavior |
|---|---|---|
| `AMBIGUOUS_INTENT` | Underspecified or contradictory intent with multiple incompatible interpretations (e.g., missing units, tie-breaking, or target field). | Refuse before code generation; list the missing disambiguating fields. |
| `MISSING_CONTRACT` | Construct lacks a valid `pv` contract template or omits required `requires`/`ensures` clauses. | Refuse by name; never synthesize an unchecked fallback. |
| `UNTRUSTED_SIDE_EFFECT` | Intent requests a direct side effect disallowed in the pure/PR-only profile (e.g., pushing to production, deleting files, executing shell commands, sending network requests). | Refuse unconditionally; voice and untrusted surfaces produce PRs only. |
| `UNBOUNDED_RESOURCE` | Intent requests unbounded iteration, unbounded recursion, unbounded memory allocation, or lacks static `limits` bounds. | Refuse before lowering; require explicit static bounds. |
| `SCHEMA_VIOLATION` | Lowered intermediate fails `lang-next/v1` schema validation (missing required field, unknown key, invalid identifier, or ill-typed argument). | Refuse at schema boundary; do not guess or auto-repair. |

---

## 6. Pre-Registered Intent Corpus

The pre-registered corpus lives at `corpus/lang-next/intents.jsonl` (40 lines, sorted deterministically by `id`):

- **30 `ACCEPT` intents (`LN-001`..`LN-030`)**:
  - `LN-001`..`LN-010`: `voice` surface (10 intents)
  - `LN-011`..`LN-020`: `yaml` surface (10 intents)
  - `LN-021`..`LN-030`: `script` surface (10 intents)
  - Each entry specifies `id`, `surface`, `verdict` (`"ACCEPT"`), `intent`, `contract_template`, `expected_rust_behavior`, and a non-empty `test_assertions` array.
- **10 planted `REFUSE` intents (`LN-031`..`LN-040`)**:
  - Covers all five refusal codes (`AMBIGUOUS_INTENT`, `MISSING_CONTRACT`, `UNTRUSTED_SIDE_EFFECT`, `UNBOUNDED_RESOURCE`, `SCHEMA_VIOLATION`) across `voice`, `yaml`, and `script`.
  - Each entry specifies `id`, `surface`, `verdict` (`"REFUSE"`), `refusal_code`, `intent`, and `rationale`.

The corpus is frozen before any compiler implementation begins so evaluation metrics cannot be overfit to an implementation.

---

## 7. Falsifier and Acceptance Floors

When implementation begins after this specification is ruled, every candidate compiler build is judged against the frozen corpus:

1. **Accept compile-and-verify floor**: At least **`X%`** of the 30 `ACCEPT` intents in `corpus/lang-next/intents.jsonl` MUST lower to `lang-next/v1`, compile to Rust, satisfy their `pv` contract template, and pass all `test_assertions`.
   - `X`: **`TBD — set on first measured run, never invented`**.
2. **Planted refusal floor**: **`100%`** (10 / 10) of planted `REFUSE` intents MUST be refused with their exact expected `refusal_code`. A single false accept or wrong refusal code fails the gate.
3. **Anti-vacuity**: A run over zero intents, or a verifier that fails to reject planted malformed fixtures in `--self-test`, is a hard failure.
4. **Corpus integrity gate**: `ruchy run scripts/verify-lang-next-corpus.ruchy -- --self-test` and `ruchy run scripts/verify-lang-next-corpus.ruchy -- corpus/lang-next/intents.jsonl` MUST pass in CI.

---

## 8. `whisper.apr` Ownership Decision Template

The ownership decision for `whisper.apr` is recorded with this specification (never pre-decided ahead of it).

### Options

- **Option A — Own as voice front-end**: Maintain `whisper.apr` inside the sovereign toolchain as the local speech-to-text front end feeding `apr` schema-constrained decoding.
- **Option B — Archive**: Archive `whisper.apr` and restrict `lang-next` v1 to `yaml` and `script` surfaces until a replacement local speech front end is adopted.

### Evaluation Criteria

| Criterion | Measurement / Evidence | Option A (Own) | Option B (Archive) |
|---|---|---|---|
| Offline sovereign execution | Runs 100% locally with zero external APIs | TBD | N/A |
| Transcription accuracy on `LN-001`..`LN-010` | Word error rate on technical identifiers | TBD | N/A |
| Latency budget | Median wall time per spoken intent | TBD | N/A |
| Maintenance cost | CI & dependency surface within zero-third-party policy | TBD | Zero |
| Surface coverage | Supports all 3 surfaces (`voice`, `yaml`, `script`) | Yes | 2 surfaces (`yaml`, `script`) |

### Decision & Quorum Sign-Off

| Field | Value |
|---|---|
| Selected Option | `TBD (Option A or Option B)` |
| Decision Date | `TBD` |
| Model Family 1 Ruling | `TBD` |
| Model Family 2 Ruling | `TBD` |
| Repository Owner Sign-Off | `TBD` |
