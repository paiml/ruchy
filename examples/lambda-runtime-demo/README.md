# AWS Lambda Custom Runtime Wire-Protocol Demo (`#133`)

Standalone zero-dependency reference crate demonstrating a strict, deterministic
AWS Lambda custom runtime HTTP/1.1 wire-protocol implementation for Ruchy.

## Architecture

- **Lifecycle State Machine (`RuntimePhase`)**:
  Enforces strict legal transitions across `Uninit`, `Ready`, `Invoking`,
  `Responding`, `Erroring`, and `Fatal`. In particular, `fail_init()` is only
  permitted in `Uninit` and transitions directly to the terminal `Fatal` state;
  it is rejected once the runtime has entered `Ready` or the invocation loop.
- **Strict HTTP/1.1 Wire Framing (`parse_http_response`, `format_http_request`)**:
  Operates over deterministic in-memory wire buffers (`MockRuntimeEndpoint`).
  - Validates ASCII bytes before any `&str[..n]` slice for UTF-8 char-boundary
    safety.
  - Requires a single `Content-Length` header and rejects `1xx`, `204`, `304`,
    `Transfer-Encoding` (including `chunked`), duplicate `Content-Length`,
    mismatched body lengths, and bodies exceeding `MAX_BODY_BYTES` before
    allocating the body buffer.
  - Rejects non-ASCII bytes, C0/DEL/C1/Bidi controls, and CRLF injection in
    header names and values.
- **Request Identity & Deadline Validation (`RequestId::parse`)**:
  Rejects empty IDs, `.`, `..`, `/`, `\`, `?`, `#`, `%`, whitespace, control
  characters, and non-ASCII bytes. Requires `Lambda-Runtime-Deadline-Ms` to be
  a strictly positive base-10 integer (`deadline_ms > 0`).
- **Bounded RFC 8259 JSON Error Payloads (`format_error_payload`)**:
  Escapes quotes, backslashes, C0, DEL, C1, `U+2028` (LS), `U+2029` (PS), and
  Unicode Bidi controls while enforcing `MAX_PAYLOAD_BYTES` incrementally before
  appending each escaped fragment.

## CLI Usage

```bash
cargo run -- --verify-all
cargo run -- --trace
cargo run -- --help
```

- `--verify-all` (default when no flag is provided): executes the full
  lifecycle happy path and adversarial protocol checks.
- `--trace`: executes the deterministic lifecycle demo (`init -> next ->
  response -> next -> invocation_error`, plus `init -> fail_init`) and prints
  each recorded protocol transition.
- `--help` / `-h`: prints usage and exits with status `0`.
- Unknown or extra arguments exit with status `2`.

## Verification

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo run -- --verify-all
ruchy run scripts/verify-lambda-runtime-demo.ruchy -- --self-test
ruchy run scripts/verify-lambda-runtime-demo.ruchy -- --check
```
