# TDG Hotspot Ratchet and Submodule Decomposition Specification

- **Status**: Baseline ratchet and decomposition specification (`paiml/ruchy#625`).
- **Target Milestone**: `v5.24.0`
- **Ratchet Table**: `bench/caps/tdg-hotspots.tsv`
- **Verifier**: `scripts/verify-tdg-hotspots.ruchy` (zero-Python Ruchy + POSIX `awk`, self-testing)

---

## 1. Scope

This specification establishes a deterministic, zero-Python structural complexity ratchet for large Rust source modules in `src/` (`paiml/ruchy#625`) and defines concrete, behavior-preserving submodule extraction boundaries for the three highest-priority hotspots:

1. `src/parse.rs` (1,709 total lines, 97 functions, 273 branch points)
2. `src/vm.rs` (1,339 total lines, 60 functions, 170 branch points)
3. `src/mcp.rs` (1,305 total lines, 55 functions, 152 branch points)

All 33 `src/*.rs` modules with at least 400 total lines are pinned in `bench/caps/tdg-hotspots.tsv` at their exact measured `main` baseline (zero inflation). Every tracked file currently passes at `<=` its ceiling so structural hotspots cannot regress while incremental decomposition PRs land.

---

## 2. Deterministic Metric Definitions

`scripts/verify-tdg-hotspots.ruchy` computes five deterministic per-file metrics using POSIX `awk` under `LC_ALL=C`:

1. **`total_lines`**: Total line count (`NR`, equal to `wc -l` for newline-terminated files).
2. **`code_lines`**: Lines containing executable/declarative Rust tokens or string-literal content (excluding blank lines, `//` line comments, and pure `/* ... */` block-comment lines).
3. **`fn_count`**: Count of non-comment, non-string-literal lines whose trimmed form matches a Rust function declaration header (`[pub[(...)]] [const] [async] [unsafe] [extern ["..."]] fn <ident>[(|<|EOL]`).
4. **`max_fn_lines`**: Maximum inclusive line span (`end_line - start_line + 1`) of any single `fn` block, computed by a stateful brace-balanced heuristic:
   - Each line passes through a stateful sanitizer (`strip_code`) that tracks multi-line double-quoted strings (`"..."` with `\"`/`\\` escapes), multi-line raw strings (`r"..."`, `r#"..."#`, `br#"..."#`, `cr#"..."#`), nested block comments (`/* ... */`), trailing `//` comments, and ASCII/UTF-8/escaped character literals (`'c'`, `'é'`, `'\''`, `'\u{...}'`) while preserving Rust lifetimes (`'a`, `'m`, `'static`).
   - When not inside a string literal or outer `fn` span, matching a `fn <ident>` (including raw identifiers `fn r#...`, optional leading `#[...]` attributes, and declarations following inline `/* ... */` comments) on the sanitized line starts tracking at `fn_start = NR`.
   - Nested `fn` declarations inside an outer `fn` increment `fn_count` without resetting the outer `fn_start` or brace depth.
   - While scanning a `fn` signature before its body `{`, parenthesis `(...)`, bracket `[...]`, angle-bracket `<...>`, and embedded const-expression brace `{...}` nesting depths are tracked so array expressions (`[u8; 1 << N]`), const-generic blocks (`<const N: usize = { ... }>`), and leading `#[...]` attributes do not prematurely open, close, or wedge the `fn`.
   - Bodyless `fn` declarations ending in `;` at signature depth `0` before any `{` close immediately with span `NR - fn_start + 1`.
   - Otherwise, `{` at signature depth `0` opens the body (`depth = 1`); brace depth increments on `{` and decrements on `}`, and returning to `0` closes the block with span `NR - fn_start + 1`.
   - Unclosed blocks or signatures at EOF close at `NR` so spans are never silently dropped. This heuristic assumes standard `rustfmt` layout (at most one top-level `fn` declaration per line).
5. **`branch_points`**: Deterministic proxy count of control-flow branch tokens on sanitized code lines (`strip_code` output):
   - Every occurrence of `&&`, `||`, and `?`.
   - Every standalone Rust control-flow keyword `if`, `match`, `while`, `for`, or `loop` not preceded by `.`, `#`, or an identifier character and not followed by an identifier character. Because `else if` contains `if` once, `else if` contributes exactly `1` branch point.
   - Because this is a lexical proxy rather than a full Rust AST pass, syntactic tokens that share spelling with branch operators (such as `impl Trait for Type`, `&&T`, zero-argument closures `|| expr`, or `?Sized`) are counted deterministically and consistently across runs.

---

## 3. Exact Measured Baseline (`bench/caps/tdg-hotspots.tsv`)

All values below are exact measurements of every `src/*.rs` file with `total_lines >= 400` on `main`, sorted alphabetically by path (`LC_ALL=C`):

| File | `max_total_lines` | `max_code_lines` | `max_fn_count` | `max_fn_lines` | `max_branch_points` |
| --- | ---: | ---: | ---: | ---: | ---: |
| `src/aprender.rs` | 1204 | 1030 | 74 | 137 | 84 |
| `src/bake.rs` | 497 | 456 | 11 | 133 | 118 |
| `src/cli.rs` | 1523 | 1355 | 49 | 107 | 216 |
| `src/code.rs` | 959 | 866 | 26 | 141 | 66 |
| `src/contract.rs` | 431 | 362 | 19 | 79 | 25 |
| `src/effect.rs` | 487 | 382 | 23 | 56 | 42 |
| `src/english.rs` | 783 | 665 | 40 | 37 | 131 |
| `src/fft.rs` | 416 | 354 | 23 | 60 | 29 |
| `src/io.rs` | 508 | 421 | 33 | 34 | 45 |
| `src/json.rs` | 691 | 608 | 36 | 44 | 86 |
| `src/judge.rs` | 487 | 425 | 19 | 68 | 100 |
| `src/lean.rs` | 423 | 359 | 19 | 77 | 48 |
| `src/lean_ir_tests.rs` | 461 | 411 | 14 | 72 | 31 |
| `src/lex.rs` | 568 | 487 | 34 | 34 | 64 |
| `src/lower.rs` | 836 | 710 | 40 | 65 | 62 |
| `src/mcp.rs` | 1305 | 1101 | 55 | 55 | 152 |
| `src/mcp_http.rs` | 538 | 427 | 28 | 41 | 81 |
| `src/parse.rs` | 1709 | 1522 | 97 | 69 | 273 |
| `src/policy.rs` | 1143 | 1070 | 25 | 639 | 185 |
| `src/prelude.rs` | 1092 | 970 | 28 | 115 | 81 |
| `src/proc.rs` | 529 | 482 | 27 | 74 | 69 |
| `src/recipe_tests.rs` | 650 | 595 | 24 | 60 | 27 |
| `src/rewrite.rs` | 943 | 782 | 47 | 45 | 158 |
| `src/search.rs` | 519 | 444 | 14 | 66 | 70 |
| `src/search_tests.rs` | 972 | 916 | 20 | 114 | 23 |
| `src/sparse.rs` | 749 | 642 | 46 | 47 | 28 |
| `src/tensor.rs` | 515 | 431 | 33 | 50 | 26 |
| `src/value.rs` | 430 | 348 | 21 | 38 | 36 |
| `src/vc.rs` | 844 | 647 | 39 | 152 | 102 |
| `src/vc_walk.rs` | 854 | 804 | 17 | 175 | 172 |
| `src/verify.rs` | 819 | 747 | 26 | 332 | 181 |
| `src/vm.rs` | 1339 | 1075 | 60 | 56 | 170 |
| `src/yaml.rs` | 652 | 549 | 29 | 59 | 133 |

---

## 4. Concrete Submodule Extraction Boundaries

Each decomposition follows the existing flat sibling-module convention in `src/` (matching `src/vc_walk.rs`, `src/mcp_http.rs`, `src/mcp_client.rs`, `src/search_tests.rs`) so public crate paths remain unchanged and rustc compilation overhead stays flat.

### 4.1 `src/parse.rs` (1,709 lines -> 5 cohesive units)

| Target Module | Current Lines | Owned Symbols / Responsibilities |
| --- | --- | --- |
| `src/parse.rs` (facade + cursor) | 1–340 | Public entry points (`remote`, `parse`, `parse_tokens`, `parse_expr`, `parse_expr_at`, `parse_contract_at`, `parse_type`, `parse_type_at`), `struct Parser`, nesting/chain guards (`nested`, `chain_start`, `link`, `chain_end`), token lookahead and diagnostics (`peek`, `peek2`, `peek3`, `eat`, `expect`, `expect_tok`, `lower`, `upper`, `expected`). |
| `src/parse_decl.rs` | 341–587 | Top-level declarations and type syntax: `decl`, `type_decl`, `record_type`, `variants`, `fn_decl`, `binder`, `header_block_body`, `ty_inner`, `ty_operand`, `ty_app`, `starts_ty_atom`, `ty_atom`. |
| `src/parse_stmt.rs` | 588–854 | Blocks, statements, control flow, and patterns: `body`, `block_rest`, `block_until_eof`, `stmt_body`, `stmt_inner`, `let_rest`, `expr_inner`, `if_rest`, `fun_rest`, `arms`, `pattern_inner`, `pattern_atom`. |
| `src/parse_expr.rs` | 855–1112 | Precedence-climbing expressions, postfix chains, and atoms: `pipe`, `additive`, `binary`, `unary_inner`, `keyword_name`, `starts_atom`, `app`, `postfix`, `atom`, `record_fields`, `is_place`, `block_of`. |
| `src/parse_tests.rs` | 1113–1709 | Unit test suite (`#[cfg(test)] mod tests`, 597 lines), wired via `#[cfg(test)] #[path = "parse_tests.rs"] mod tests;`. |

### 4.2 `src/vm.rs` (1,339 lines -> 3 cohesive units)

| Target Module | Current Lines | Owned Symbols / Responsibilities |
| --- | --- | --- |
| `src/vm.rs` (facade + core loop) | 1–370, 748–1096, 1313–1339 | Public API (`MAX_CALL_DEPTH`, `MAX_STACK_REGISTERS`, `Fault`, `Engine`, `run`, `run_to`, `run_with`, `run_with_args`, `run_each`, `run_here`, `Ready`), VM state (`Frame`, `Wait`, `Next`, `Go`, `Vm`), call/stack management (`claim`, `enter`, `call`, `callee`, `applied`, `settle`, `map`, `fold`, `machine`, `taken_up`, `ahead`, `returned`, `exec`, `branch`, `running`, `check`), and unit tests. |
| `src/vm_ops.rs` | 371–747 | Pure register-frame operations independent of `&mut Vm`: `canon`, `canon32`, `scalar`, `arith`, `ordered`, `compared`, `bin`, `negated`, `un`, `items`, `position`, `values`, `argument`, `held`, `agg`, `step`, `build`, `access`, `replaced`. |
| `src/vm_prim.rs` | 1097–1312 | Primitive and builtin dispatch: `Vm::prim`, `builtin`, `filled`, `wrapped`, `json_get`, `summed`, `sum_f32`, `converted`. |

### 4.3 `src/mcp.rs` (1,305 lines -> 5 cohesive units)

| Target Module | Current Lines | Owned Symbols / Responsibilities |
| --- | --- | --- |
| `src/mcp.rs` (facade + JSON-RPC) | 1–82, 621–978 | Crate facade, protocol constants, `Refusal`, `reply`, `Session` (`new`, `answer`, `handle`, `initialized`, `arguments`, `call`, `outcome`, `failed`, `stdio`), `items_of`, `Line`, `read_line`, `line_read`, `serve` (re-exporting `pub use mcp_schema::{tool_of, Tool};` and `pub use mcp_remote::peer;`). |
| `src/mcp_schema.rs` | 83–394 | Tool type checking and JSON Schema generation: `Tool`, `opened`, `result_of`, `Served`, `tool_of`, `text`, `object`, `count`, `Schemas`, `pointer`, `Tool::signature`, `Tool::listed`. |
| `src/mcp_codec.rs` | 395–620 | JSON-to-`Value` decoding and `Value`-to-JSON encoding: `Reading` (`err`, `at`, `items`, `vector`, `value`, `record`, `variant`), `room`, `written`. |
| `src/mcp_remote.rs` | 979–1189 | Outbound remote tool invocation and capability token handling: `Remote`, `Refused`, `fit`, `declassified`, `peer`, `call_remote`, `post`, `answered`. |
| `src/mcp_tests.rs` | 1190–1305 | Unit test suite (`#[cfg(test)] mod tests`), wired via `#[cfg(test)] #[path = "mcp_tests.rs"] mod tests;`. |

---

## 5. Zero-Behavior-Change Invariants

Every decomposition PR under `paiml/ruchy#625` MUST preserve:

1. **Public API identity**: All `pub` and `pub(crate)` items exported from `crate::parse`, `crate::vm`, and `crate::mcp` retain identical signatures, types, visibility, and re-export paths.
2. **Interpreter specification parity**: Output, exit status, fault variants, `MAX_CALL_DEPTH`, `MAX_STACK_REGISTERS`, IEEE-754 canonical NaN (`0x7ff8000000000000`), and JSON-RPC error codes remain bit-for-bit identical across interpreter, JIT, WASM, and transpiled Rust.
3. **Zero new dependencies**: `Cargo.toml`, `Cargo.lock`, and `allowlist.txt` remain untouched (`tests/suite/deps.rs` green).
4. **Full gate green**: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, and `ruchy run scripts/verify-tdg-hotspots.ruchy -- --check` all pass before merge.
5. **Monotonic ratchet tightening**: When a hotspot is decomposed, its row in `bench/caps/tdg-hotspots.tsv` MUST be tightened to the new smaller measured values in the same PR (and any new submodule `>= 400` lines added to `bench/caps/tdg-hotspots.tsv`).

---

## 6. `build-ruchy` Cap Preservation Constraints

`bench/caps/limits.tsv` enforces strict instruction-count caps on `build-ruchy` (`x86_64`: `15036227250`, `aarch64`: `14656598766`) and `binary-bytes` (`x86_64`: `5195505`, `aarch64`: `4439775`). To preserve these caps during decomposition:

- Keep extractions as private sibling modules within the existing `ruchy` crate (never introduce new workspace crates or proc-macros).
- Avoid adding new generic parameters, trait objects, or `#[inline(always)]` annotations that increase LLVM monomorphization or IR size.
- Move functions verbatim first (pure mechanical extraction) before any logic refactoring, and verify `scripts/check-caps.sh` on each PR.

---

## 7. Ratchet Enforcement CLI (`scripts/verify-tdg-hotspots.ruchy`)

```sh
# 1. Self-test all schema, anti-vacuity, security, and regression failure modes
ruchy run scripts/verify-tdg-hotspots.ruchy -- --self-test

# 2. Check all tracked hotspots against bench/caps/tdg-hotspots.tsv
ruchy run scripts/verify-tdg-hotspots.ruchy -- --check

# 3. Check a custom table against an explicit repository root
ruchy run scripts/verify-tdg-hotspots.ruchy -- --check path/to/tdg-hotspots.tsv /path/to/repo
```

### Schema and Security Rules

- Line 1 MUST be the exact tab-separated header:
  `file\tmax_total_lines\tmax_code_lines\tmax_fn_count\tmax_fn_lines\tmax_branch_points`
- Every subsequent row MUST have exactly 6 tab-separated columns: a safe relative file path (no leading `/`, no `..` or `.` segments, no `//`, no control characters, no duplicates), a strictly positive integer `max_total_lines`, and non-negative integers for the remaining four ceilings (each `<= 15` digits, no leading zeros).
- Anti-vacuity: missing, 0-byte, or 0-data-row tables fail immediately.
- Symlink components anywhere along the relative target path (both intermediate parent directories and leaf files) and missing/unreadable target files fail immediately.
- Any tracked file exceeding any of its five ceilings fails loudly with the offending file, metric name, measured value, and ceiling.
