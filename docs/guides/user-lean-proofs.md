# Authoring and Verifying Lean 4.37.1 Proof Obligations

Ruchy verifies its prelude, compiler, and assembly proof obligations in
Lean `4.37.1` with zero `Mathlib`, zero `sorry` / `sorryAx`, zero `admit`, and
zero custom `axiom` declarations. Prelude and compiler proofs
(`lean/prelude_proofs.lean` and `lean/Ruchy/*.lean`) depend only on Lean's
built-in `Init` library; assembly conformance proofs (`lean/asm/`) additionally
use pinned ISA models checked through their dedicated `check.sh` scripts.

## 1. Pinned Lean Toolchain (`lean/lean.pin`)

All local proof checks and CI runs use the exact Lean release pinned in
`lean/lean.pin`:

| Field | Value |
| --- | --- |
| `name` | `lean` |
| `version` | `4.37.1` |
| `x86_64-linux` | `dd354d8f12414de3ca9c53290c70c38f4272bd6d6c9b659da24fd3438873bea1` (`lean-4.37.1-linux.tar.zst`) |
| `aarch64-linux` | `58a922df91f3ffb084639f0cacc2cf370716c520a41d26c2a4da7e22fc31078f` (`lean-4.37.1-linux_aarch64.tar.zst`) |

Install the pinned toolchain into a local directory with SHA-256 verification:

```bash
scripts/fetch-lean.sh /path/to/lean-4.37.1
```

`scripts/fetch-lean.sh` verifies the archive checksum against `lean/lean.pin`
and unpacks only `Init` (excluding `Lean`, `Std`, `Lake`, and static
archives), placing the binary at `/path/to/lean-4.37.1/bin/lean`. Because only
`Init` is unpacked, any accidental external import in `Init`-only proofs fails
at check time.

## 2. Repository Proof Layout

The `lean/` tree currently contains 62 `.lean` files with zero `sorry`, zero
`sorryAx`, zero `admit`, zero custom `axiom` declarations, and zero `Mathlib`
imports:

- `lean/prelude_proofs.lean` (`Init`-only): shipped prelude arithmetic, bounds,
  and index-safety theorems, audited at the bottom of the file with
  `#print axioms <theorem>`.
- `lean/Ruchy/*.lean` (`Init`-only): compiler IR semantics, rewrite, and recipe
  proofs.
- `lean/asm/**/*.lean`: assembly conformance and equivalence proofs for
  `x86_64` (pinned `Kraken` ISA model, checked via `lean/asm/x86_64/check.sh`)
  and `arm64` (pinned `LNSym` ISA model, checked via `lean/asm/arm64/check.sh`).

## 3. Authoring Rules for New Proof Obligations

Every `.lean` file added to or updated under `lean/` must satisfy:

1. **Zero `Mathlib`**: never import `Mathlib` or any `Mathlib.*` module.
   Prelude (`lean/prelude_proofs.lean`) and compiler (`lean/Ruchy/*.lean`)
   proofs must remain strictly Lean `4.37.1` `Init`-only; assembly proofs under
   `lean/asm/` may import only their pinned ISA model (`Kraken` or `LNSym`).
2. **Complete proofs only**: no `sorry`, no `sorryAx` (bare or `«sorryAx»`),
   no `admit`, and no custom `axiom` declarations (including attributed or
   modified forms such as `@[simp] axiom`, `private axiom`, `public axiom`,
   `meta axiom`, or `noncomputable axiom`).
3. **Standard axioms only**: end new prelude theorem files with
   `#print axioms <theorem>` so Lean's kernel reports only standard axioms.
4. **No claim weakening**: never drop a conclusion, add stronger preconditions
   to make a proof pass, or skip a verification gate.
5. **Clean source encoding and tree hygiene**: UTF-8 with LF (`\n`) line
   endings, no CRLF, no NUL bytes, no ASCII control characters, and no symlinks
   under `lean/`.

## 4. Running Lean Kernel Verification

With the pinned toolchain installed via `scripts/fetch-lean.sh`:

```bash
RUCHY_LEAN=/path/to/lean-4.37.1/bin/lean \
  cargo test --test vc --test prelude_proofs -- --ignored
```

To check an individual `Init`-only `.lean` file directly with the pinned
binary:

```bash
/path/to/lean-4.37.1/bin/lean lean/prelude_proofs.lean
```

For assembly conformance proofs under `lean/asm/`, use the target-specific
check scripts (`lean/asm/x86_64/check.sh` and `lean/asm/arm64/check.sh`).

## 5. Static Obligation Gate (`scripts/verify-lean-proof-obligations.ruchy`)

`scripts/verify-lean-proof-obligations.ruchy` is a zero-Python, pure Ruchy + POSIX
AWK static verifier that enforces `lean/lean.pin` integrity and scans every
`.lean` file under `lean/` before invoking the Lean binary.

### What the Static Gate Guarantees

1. **Toolchain pin validation (`lean/lean.pin`)**:
   - Exact `name lean` and `version 4.37.1` directives (no duplicates, no
     unrecognized directives).
   - Valid 64-character lowercase hex SHA-256 checksums and exact per-target
     archive filenames (`lean-4.37.1-linux.tar.zst` for `x86_64-linux`,
     `lean-4.37.1-linux_aarch64.tar.zst` for `aarch64-linux`).
   - Rejects empty files, symlinks, invalid UTF-8, NUL bytes, CRLF, and ASCII
     control characters.
2. **Character-level Lean 4 lexical scan across all `.lean` files**:
   - Tracks line comments (`--`), nested block comments (`/- ... -/`) and
     3-character doc-comment openers (`/-!`, `/--`), numeric literals
     (`0x`/`0b`/`0o` radix and decimal/scientific literals with `_`
     separators), string literals (`"..."` with escapes), raw string literals
     (`r"..."` and `r#"..."#` with literal backslashes), `Init` interpolated
     string literals (`s!`, `f!`, and `throwError` followed by `"..."` with
     optional whitespace/newlines/comments and brace-depth tracking—disallowing
     strings, raw strings, char literals, comments, guillemets, nested braces,
     and newlines inside `throwError` interpolations and without
     misclassifying plain strings like `panic!"..."`, dot-prefixed identifiers
     like `.r` / `"a".r` / `0.r` / `⟨a⟩.r` / `Foo.s!`, or backtick name
     literals like `` `r `` / `` ``s! ``), finite character literals (`'...'`)
     vs. consecutive quotes (`''`, `'''`) and ASCII (`?`, `!`, `'`) / UTF-8
     decoded Lean `4.37.1` identifier characters (`x'`, `a?'`, `α'`, `x₁'`),
     Unicode operators/delimiters (`↦`, `⟨`, `⟩`, `‹`, `›`, `·`, `¬`, etc.),
     and guillemet identifiers (`«...»`).
   - Rejects any identifier token equal to `sorry`, `sorryAx`, `admit`,
     `axiom`, `interpolatedStr`, `dbg_trace`, `println!`, `m!`, `syntax`,
     `notation`, `prefix`, `infix`, `infixl`, `infixr`, `postfix`,
     `builtin_syntax`, `builtin_notation`, `builtin_prefix`, `builtin_infix`,
     `builtin_infixl`, `builtin_infixr`, `builtin_postfix`, `builtin_macro`,
     `builtin_elab`, `throwErrorAt`, `throwNamedError`, `throwNamedErrorAt`,
     `logInfo`, `logInfoAt`, `logWarning`, `logWarningAt`, `logNamedWarning`,
     `logNamedWarningAt`, `logError`, `logErrorAt`, `logNamedError`,
     `logNamedErrorAt`, or `trace` outside comments, strings, and
     guillemets—as well as guillemet forms for `sorryAx` and the
     syntax/metaprogramming/logging tokens—and restricts string atoms in
     `macro`/`elab` headers (including after `(name := ...)` /
     `(priority := ...)`) to single-line safe ASCII identifier words
     (`^[A-Za-z_][A-Za-z0-9_]*$`), catching bare, multi-line, attributed,
     visibility-modified, and guillemet-adjacent forms (`axiom«foo»`).
   - Rejects `import Mathlib` and `import Mathlib.*` across whitespace,
     newlines, comments, import modifiers (`all`, `public`, `meta`), and
     guillemet forms (`import «Mathlib»`).
   - Rejects unterminated comments, strings, raw/interpolated strings,
     character literals, or guillemet identifiers, as well as invalid UTF-8
     byte sequences, NUL bytes, CRLF, and ASCII control characters.
3. **Tree integrity and anti-vacuity**: fails closed if `lean/` is missing,
   contains zero `.lean` files, contains any symlink, or encounters a
   directory-traversal error during `find`.
4. **Scope boundary**: this static verifier is a fast lexical pre-check and
   does not substitute for Lean `4.37.1` kernel verification and `#print axioms`
   auditing—in particular, files that use `macro` or `elab` can construct
   arbitrary syntax programmatically and must always be verified by the pinned
   Lean kernel.

### CLI Usage

Verify the current repository (defaults to `.`):

```bash
ruchy run scripts/verify-lean-proof-obligations.ruchy -- --check
```

Verify an explicit repository root:

```bash
ruchy run scripts/verify-lean-proof-obligations.ruchy -- --check /path/to/ruchy
```

Run the built-in self-test suite (124 positive and negative assertions):

```bash
ruchy run scripts/verify-lean-proof-obligations.ruchy -- --self-test
```

Verify portability across `awk`, `gawk`, and `mawk`:

```bash
for engine in awk gawk mawk; do
  AWK_BIN="$engine" ruchy run scripts/verify-lean-proof-obligations.ruchy -- --self-test
  AWK_BIN="$engine" ruchy run scripts/verify-lean-proof-obligations.ruchy -- --check
done
```
