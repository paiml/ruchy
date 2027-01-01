# judge-ptx-parity

Standalone zero-dependency reference crate demonstrating the five-target
lowering parity boundary for `paiml/ruchy#770`.

## Five-Target Lowering Parity Boundary

Ruchy lowers numeric kernels across five targets:

- `Rust`
- `Ptx`
- `Asm`
- `Rattle`
- `Lean`

The interpreter is the specification. Every lowered target must match the
interpreter reference output (bit-exact or within the kernel's explicit ULP
contract bound) and preserve fault semantics (`error_flag == 0`).

### Verification Status Boundary

- **`TestedNotProved`**: PTX simulator bit-exactness plus a clean
  `error_flag == 0` fault gate establishes empirical parity only. Until formal
  Lean PTX semantics land, PTX targets remain `TestedNotProved`.
- **`Proved`**: Requires an explicit, non-empty Lean proof obligation ID
  attached to the record. Claiming `Proved` for `Ptx` without an attached Lean
  PTX semantics proof ID is rejected with an explicit error (no claim
  weakening).

## Covered Numeric Kernels

The canonical suite verifies all six kernels across all five lowering targets:

1. `dot` — inner product (bit-exact, 0 ULP)
2. `axpy` — scaled vector addition `alpha * x + y` (bit-exact, 0 ULP)
3. `relu` — rectified linear unit `max(0.0, x)` (bit-exact, 0 ULP)
4. `argmax` — index of maximum element (bit-exact, 0 ULP)
5. `softmax` — numerically stable normalized exponential (contract-bounded, <= 2 ULP)
6. `rmsnorm` — root-mean-square layer normalization (contract-bounded, <= 2 ULP)

## Usage

Run the full five-target parity suite and emit a deterministic JSON scorecard:

```bash
cargo run --manifest-path examples/judge-ptx-parity/Cargo.toml -- --verify-all --json
```

Run the zero-Python structural verifier and its built-in self-test:

```bash
ruchy run scripts/verify-judge-ptx-parity.ruchy -- --self-test
ruchy run scripts/verify-judge-ptx-parity.ruchy -- --check
```
