# CLAUDE.md — Ruchy 5.0

Ruchy 5.0 is the lean, provable scripting language specified in
`docs/specifications/ruchy-5.0-diet.md` and governed by provable contracts
(`pv validate`, `corpus/*.contract.yaml`, and Lean 4.37.1 obligations in
`lean/prelude_proofs.lean`). Follow a contract-first workflow: every change
must preserve `pv` contracts and `THREAT_MODEL.md` claims.

## Rules

1. **Zero third-party crates** (`allowlist.txt`, verified by `tests/suite/deps.rs`):
   only `ruchy` and the five dependency-free `paiml/aprender` leaf crates
   (`aprender-fft`, `aprender-rand`, `aprender-solve`, `aprender-sparse`,
   `aprender-tensor`). This covers all targets and `dev-dependencies`.
2. **Interpreter is the specification**: JIT (x86-64 and arm64 Linux), WASM,
   and transpiled Rust must match the interpreter's output, exit status, and
   faults (including `MAX_CALL_DEPTH` and `MAX_STACK_REGISTERS`).
3. **No claim weakening**: never weaken a contract, add stronger `requires`,
   omit a check without a Lean 4.37.1 proof, or skip a proof. Keep
   `THREAT_MODEL.md` current whenever a claim changes.
4. **Gates**:
   - `cargo fmt --check`
   - `cargo clippy --all-targets -- -D warnings`
   - `cargo test`
   - Lean proofs: `RUCHY_LEAN=/path/to/lean-4.37.1 cargo test --test vc --test prelude_proofs -- --ignored`
   - WASM: `wasm/build.sh` + `RUCHY_WASM_RUNTIME=... RUCHY_WASMTIME=... cargo test --test wasm -- --ignored`
5. **Deploy cadence (AT MOST once/day)**: never publish or release more than
   once per 24 hours (enforced by `scripts/deploy-cadence-gate.ruchy` and
   `scripts/publish-crates.ruchy`).
