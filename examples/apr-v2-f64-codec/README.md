# `apr-v2-f64-codec`

Standalone, zero-dependency, `#![forbid(unsafe_code)]` APR v2 binary IEEE-754
`f64` golden fixture codec for Ruchy (`#771`).

## Wire Layout

All multi-byte integers and IEEE-754 `f64` values are encoded in little-endian
byte order:

| Offset | Size (bytes) | Field | Constraint |
| --- | --- | --- | --- |
| `0` | `4` | `magic` | Exact bytes `b"APR2"` |
| `4` | `2` | `version` | `u16` LE `== 2` |
| `6` | `2` | `flags` | `u16` LE `== 0` |
| `8` | `2` | `name_len` | `u16` LE in `1..=128` |
| `10` | `name_len` | `name` | Valid UTF-8 strict ASCII identifier (`[A-Za-z_][A-Za-z0-9_]*`), no control or Bidi bytes |
| `10 + name_len` | `1` | `rank` | `u8` in `1..=4` |
| `11 + name_len` | `rank * 8` | `shape` | `u64` LE per axis, each dimension `>= 1` |
| `11 + name_len + rank * 8` | `product(shape) * 8` | `values` | IEEE-754 `f64` LE, bit-exact (`to_bits` / `from_bits`) |
| `total - 4` | `4` | `crc32` | IEEE 802.3 CRC32 (`0xEDB88320`) LE over all preceding bytes |

## Pre-Allocation & Cap Guards

`AprF64Tensor::decode` enforces all structural caps and integrity checks before
allocating heap memory for decoded fields:

- Rejects inputs exceeding `MAX_WIRE_BYTES` (`524_463` bytes) immediately.
- Validates `magic`, `version`, `flags`, `name_len`, UTF-8/ASCII identifier
  name, and `rank` (`1..=4`) directly on the input slice.
- Parses `shape` onto a fixed 4-element stack array, rejecting zero dimensions,
  `usize` multiplication overflow, and element products exceeding
  `MAX_ELEMENTS` (`65_536`).
- Rejects truncated inputs and trailing garbage bytes past the 4-byte CRC32
  trailer.
- Verifies the trailing IEEE CRC32 checksum before calling `try_reserve_exact`
  for `name`, `shape`, or `values`.

## Bit-Exact Parity & Golden Verification

`verify_all()` encodes and decodes the golden fixture suite covering ranks
`1..=4` and IEEE-754 bit patterns (`+0.0`, `-0.0`, normals, subnormals,
`f64::MIN_POSITIVE`, `f64::MAX`, `f64::MIN`, `+/-Inf`, canonical `NaN`, and
custom payload `NaN` bit patterns), checks bit-exact `f64::to_bits()` round-trip
equality, and verifies frozen IEEE CRC32 and pure-Rust FIPS 180-4 SHA-256
digests.

## CLI Usage

```bash
cargo test
cargo run -- --verify-all
cargo run -- --print-digests
cargo run -- --help
```

Run the zero-Python structural verifier from the repository root:

```bash
ruchy run scripts/verify-apr-v2-f64-codec.ruchy -- --self-test
ruchy run scripts/verify-apr-v2-f64-codec.ruchy -- --check
```
