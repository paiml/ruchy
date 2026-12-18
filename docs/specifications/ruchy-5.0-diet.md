# ruchy 5.0 diet: specification

Status: accepted by the owner on 2026-12-18. Section 16 holds the final rulings and overrides earlier text where they differ. Section 6 is a proposal until the Phase 0 freeze.

History: draft 1 failed agy and Haiku review. Draft 2 failed the consolidated review ("conditional fail, hold for owner rulings"). Draft 3 folds in that review and the owner's rulings on its Q1 to Q9. A first cut of draft 3 was reviewed again: agy said PASS for entering Phase 0, Haiku said FAIL with 14 findings. This text includes fixes for those findings (section 14) and has not been reviewed since. Section 13 maps the consolidated review to the text. Section 12 lists what is still open.

Terms:
- **pv**: the paiml contract and ontology checker (aprender-contracts).
- **Corpus**: the new test corpus. It is the benchmark set plus every migrated example, each with a recorded expected output.
- **Obligation**: one fact the compiler must establish, such as "this index is in range".
- **Obligation report**: the list printed by `ruchy prove`. It is new and is not the deleted reporting module.
- **Prelude**: the aprender primitives available in ruchy with no import.
- **Fault**: a defined stop of the running program or request with an error, raised when a fallen-back run-time check fails or a recursion depth limit is reached. A fault carries a fixed code and a source position, never a program value. It is not a Rust panic and not undefined behaviour.

## 1. Summary

ruchy becomes a small, terse scripting language for the sovereign stack, with aprender built in. It has one core language, one typed IR, and four ways to run: a bytecode interpreter, a JIT we write, a WASM emitter, and a transpiler that emits Rust with a pv contract and Lean 4 obligations. Most of today's code is deleted. The build has no third-party crates.

The new language ships as 5.0.0 final (owner ruling, kept after the review advised 6.0.0). The published 5.0.0 betas use the old grammar and stay on crates.io.

## 2. Where ruchy is today

Measured on main at `9d999b8d` (the 5.0.0-beta.3 tag commit).

- `src`: 644 Rust files, 496,215 lines. `tests`: 166,891 lines.
- 843 packages in `Cargo.lock`, 73 direct dependencies, 37 Cargo features.
- Largest parts of `src`, in lines: runtime 162,188; backend 81,303; frontend 50,043; bin 33,976.
- JIT today is Cranelift. MCP today is pmcp 2.27. aprender crates are at 0.76.1.
- Clean release build time and peak memory: see section 2.1.

### 2.1 Build baseline

One clean `cargo build --release --locked --bin ruchy` of `9d999b8d` on the build host (8 cores visible, toolchain 1.97.1): 6 min 10 s wall, 605 s user CPU, 1.96 GB peak memory of the largest process, 236 crates compiled, 10.2 MB binary, 896 MB target directory. This is one run on a host that was busy (load about 6.5), so it is an indication and not the baseline. Phase 0 takes the median of 3 on a quiet host. The 10x targets from this single run would be about 37 s and 0.2 GB.

## 3. Decisions

Owner rulings, 2026-12-18. Items 15 to 23 answer the consolidated review.

1. The JIT is our own backend for x86-64 and arm64.
2. The Rust transpiler stays. It emits Rust and a pv contract, and uses aprender primitives where one exists.
3. "Faster than Rust" has two meanings: edit-to-result time beats cargo, and emitted Rust beats hand-written safe Rust. Both are release requirements. If one fails, the release is blocked unless the owner waives it in writing.
4. Emitted Rust may use `unsafe` only where a discharged proof is recorded beside it.
5. "Safer than regular Rust" means: no panics, termination for total functions, contracts hold, no data races, no leaks of secrets.
6. Obligations are exported to Lean 4. Lean is a build-time tool, not linked in.
7. An unproven obligation falls back to a run-time check and is reported. A failed check raises a fault. `--strict` makes any fall-back a compile error.
8. Contracts and invariants are inferred by default.
9. Voice, YAML and English-style input are three skins over one core. In practice that is two extra grammars (YAML and English); voice is the English grammar fed by speech-to-text.
10. All back ends share one typed IR.
11. Cut outright: notebook, widgets, LSP, quality, oracle, hunt mode, reporting, polars and arrow dataframes.
12. "Delete 80%" is tracked, not a gate.
13. The 10x build target is a clean release build on this host.
14. Version is 5.0.0.
15. **Q1: zero third-party crates in the lockfile.** ruchy uses a dependency-free aprender core and its own std-only MCP layer. pmcp leaves ruchy.
16. **Q2: cached prelude proofs ship with ruchy.** Lean is needed only for new user obligations and for `ruchy prove`.
17. **Q3: the benchmark set and reference Rust are signed off by the owner and one reviewer who wrote neither side**, then frozen in the repo.
18. **Q4: `migrate` has a gate** (R16).
19. **Q5: no async and no actors in the core language.**
20. **Q6: emitted Rust is machine style.** It must be correct and fast, with `// PROOF: <id>` beside every `unsafe`.
21. **Q7: secrets use direct-flow taint with one declassify primitive, and a written soundness argument is required** for the core rules, plus an audit of the emitter templates.
22. **Q8: 5.0.0 is kept.**
23. **Q9: the emitted-Rust benchmark has two tracks**: against plain safe std Rust, and against safe Rust that also calls aprender.

## 4. Requirements

Each requirement except R14 has a measurement that can fail. R3 and R4 are gates. If one fails, the release is blocked unless the owner waives it in writing by name, and a waived release does not make that claim.

**R1. No third-party crates.** Every package the build resolves is on an in-repo allowlist of paiml crates.
Measure: a script reads `cargo metadata --locked` (all targets, dev-dependencies included) and fails on any package not on the allowlist, and on any allowlist entry whose crates.io owner is not paiml. The script is first shown to fail on a planted third-party crate. `Cargo.lock` alone is not used, because it holds no ownership data.

**R2. aprender is built in.** Every prelude primitive is callable with no import.
Measure: a generated test calls each prelude primitive once; 100% pass. A second check fails if a public primitive of the aprender core is in neither the prelude list nor a written exclusion list. Each prelude entry records its pv contract and its audit record (R10). A third generated test calls each primitive with an input that breaks its precondition and expects the compiler or the run-time check to refuse it.

**R3. Edit-to-result beats Rust.** For each benchmark program, time from a source edit to printed result under `ruchy run` is lower than incremental `cargo build --release` plus run of the reference Rust.
Measure: `ruchy run` uses the JIT. The time includes execution. Inputs are sized so the reference Rust runs in under 100 ms, because the claim is about the edit loop and not about long computations; R4 covers run speed. The edit changes one numeric literal in the main function; cargo has a warm target directory and the reference is a single crate with no dependencies outside the track rules. Median of 10 per program; ruchy wins on every program. `ruchy run` never starts Lean; a test fails if a Lean process is spawned during `run`.

**R4. Emitted Rust beats hand-written safe Rust.** Two tracks:
- Track 1: reference is plain safe Rust using only `std`. The ruchy side may use the prelude, so a win on this track includes the gain from aprender kernels and is reported as such.
- Track 2: reference is safe Rust that may call the same aprender primitives.
Measure: `ruchy transpile` output and reference, both built with `rustc -O`, median of 10. On each track ruchy is no slower than 0.97x on any program (measurement noise) and must exceed the geometric-mean target over the whole benchmark set. The geometric-mean targets are set by the Phase 0 spike (section 8) and recorded here before Phase 1; the working figures are 1.2x on track 1 and 1.05x on track 2. Both are guesses until the spike.

**R5. Fast JIT.** One pass from typed IR to machine code.
Measure, on x86-64 and arm64:
- code generation at least 1,000,000 IR operations per second per core, with parsing and inference timed and reported separately;
- process start to first result under 10 ms for a hello program, with the prelude bound lazily;
- steady-state speed at least 3x the interpreter on the geometric mean of the benchmark set, and no slower than an absolute time per benchmark that Phase 0 freezes from a prototype of three stencils. The interpreter is a register bytecode VM. Neither figure changes after Phase 0. An IR operation is one line of the canonical dump (section 6.2).

**R6. Terse grammar.**
Measure: the core grammar file has at most 60 productions. Corpus programs have at least 30% fewer tokens than the same programs in the old grammar (the grammar at tag `v5.0.0-beta.3`), counting lexical tokens only (no indent, dedent or newline tokens on either side).

**R7. WASM is first class.** Every program that uses no files, network or MCP compiles to WASM with the same output. No WASM runtime crate is in the build.
Measure: every corpus program whose effect is `pure` runs natively and under WASM; outputs match under the R15 rule. Compiling an `io` or `mcp` program to WASM gives a fixed compile-time error; a test checks it. The test job uses one outside WASM runtime binary whose name and version are pinned in the repo in Phase 0.

**R8. MCP is first class.** A function marked `tool` is served over MCP, and ruchy calls MCP tools as ordinary functions. The layer is std-only.
Measure: an end-to-end test starts a ruchy server, lists tools, calls one, and is refused without a token and with a wrong token. The HTTP transport binds to and connects to loopback addresses only; a test checks that any other address is refused (open question O1). A second test has a ruchy program call that tool as a function. A third sends 32 concurrent requests and checks every reply. Transports are stdio and streamable HTTP. Type mapping (section 6.5) is tested with one tool per ruchy type kind.

**R9. Provable output.** `ruchy transpile` writes the Rust, a pv contract and a Lean 4 file. Every `unsafe` names its obligation.
Measure:
- an obligation is emitted for every site in the R10 list; a separate walk of the IR, written apart from the emitter, counts the sites and fails if they exceed the obligations;
- every obligation not reported as fallen back is checked by Lean with no `sorry`, or is covered by a shipped prelude proof whose cache key matches; CI re-checks every cached proof in Lean at each release;
- no `unsafe` lacks a proven obligation id;
- pv validates every contract; a planted false contract is reported;
- correspondence: for each emitter template that produces `unsafe`, a reviewed table states the exact precondition the Rust needs and the Lean statement that gives it, and a mutation test weakens each Lean statement in turn and expects the build to stop emitting that `unsafe`.

**R10. No panics, termination, contracts hold.**
Obligation sites: indexing, add, subtract, multiply, negate, divide and remainder (zero divisor and `MIN / -1`), shifts, float-to-int conversion, unwrap of an option or result, every `total` function, every stated contract, and every call to a prelude primitive (its pv precondition).
The guarantee is: code with no fallen-back obligation and no recursion outside `total` functions cannot panic and cannot fault. Every recursive function, total or not, carries the depth counter unless its recursion depth is proven bounded; a `total` function whose termination proof fell back is treated as not total and reported. Code with fall-backs cannot panic but can fault. Source types do not change; in emitted Rust a function that can fault returns `Result<T, Fault>` and callers propagate it, and in the interpreter, JIT and WASM a fault unwinds to the program or request boundary.
Outside the guarantee, stated in the docs: allocation failure aborts the process. Recursion in functions not marked `total` carries a depth counter and faults at the limit; it does not overflow the stack.
Only primitives with an audit record are in the prelude. An audit record names the commit audited, the method (proof, or review plus at least 1,000,000 fuzz inputs that satisfy the precondition with no panic), and a reviewer. A check compares the reviewer with the git authors of the primitive and fails on a match. All others are on the exclusion list.
Measure: under `--strict` the benchmark set has 0 fallen back. Planted tests, each of which must be reported and never proven: reachable overflow, out-of-bounds index, `MIN / -1`, oversized shift, a `total` function that loops, deep recursion in a non-total function, a prelude call that breaks its precondition.

**R11. No data races, no secret leaks.**
- Races: the core language has no shared mutable state, no async and no actors. Server handlers run isolated.
- Secrets: a value of type `secret T` cannot flow to output, logs, error messages or tool arguments. Branching on a secret is rejected. Results computed from a secret are secret. Compiler-inserted checks count as branches: an arithmetic, index or divide obligation on a secret operand must be proven, and if it falls back the program is rejected, so a fault can never depend on a secret. There are two ways out, both built in. `declassify` requires a named sink, and the only sink in 5.0.0 is the `Authorization` header of an MCP HTTP request whose resolved peer address is loopback; the check is on the connected socket address, not the host name. The stdio transport carries no token. `secret.matches` compares a secret with a public value in constant time and returns a public `Bool`, which the program may branch on; this is a deliberate one-bit release. The server uses it to check an incoming token: the request header arrives as a public `Str`, and the expected token is read as `secret Str` from an environment variable or file by a built-in.
- A prelude primitive accepts a secret only if its entry is marked secret-safe; its result is then secret.
- Not covered, stated in the docs: timing and memory-use side channels.
Measure: a negative suite of programs that attempt each forbidden flow, including through a branch, an error message, a tool argument and a prelude call, must all be rejected at compile time; the suite includes `declassify` to every other sink and a fall-back check on a secret operand. A written soundness argument for the type, taint and sharing rules of the core calculus is committed and reviewed by a non-author in Phase 0, with section 6, and updated before Phase 3 exits.

**R12. Three skins.** YAML and English-style sources lower to the same IR as the terse form.
Measure: each benchmark program exists in all three forms; the three canonical IR dumps (section 6.2) are byte-identical. The English grammar is a deterministic grammar file; a test parses every example and fails if any has more than one parse. Voice is the English skin fed by speech-to-text: a fixture set of spoken-style transcripts (no punctuation, spoken numbers) for each benchmark program must lower to the same IR. Speech-to-text accuracy is outside this spec.

**R13. Build is 10x cheaper.**
Measure: clean `cargo build --release --locked` on this host takes at most one tenth of the baseline wall time and peak memory. The host is the build host of section 2.1. `/usr/bin/time -v`, median of 3, each run started with 1-minute load under 1.0.

**R14. Size.** `src` lines are reported at every release against 496,215. Target is under 100,000. Not a gate.

**R15. Same answers four ways.** Interpreter, JIT, WASM and transpiled Rust agree, on x86-64 and arm64.
Measure: the whole corpus runs every way at every release. Rule:
- integers, strings and structure are identical;
- floats are bit-identical between interpreter, JIT and WASM. To make that possible no back end fuses multiply-add, NaN results are replaced by one canonical quiet NaN, signed zero follows IEEE 754, and subnormals are never flushed;
- transpiled Rust follows the same four rules, including NaN replacement, and is bit-identical for code that calls no prelude primitive. Results of prelude primitives are compared with `|a - b| <= atol + rtol * max(|a|, |b|)`, with `atol` and `rtol` recorded per primitive in the prelude list and capped at `rtol <= 1e-9`, `atol <= 1e-12` for f64; a primitive that needs more is excluded from the comparison by name, and the list of such names is reported.

**R16. Migration.** `ruchy migrate` converts old-grammar programs.
Measure: every old core-language example selected for the corpus migrates and produces its recorded output. Each removed feature has one fixed diagnostic that names it; a test per feature checks it.

## 5. Language sketch

Lean style: `:=` definitions, types after `:`, no braces or semicolons, indentation for blocks, application by juxtaposition.

```
def dot (a b : Vec f64 n) : f64 :=
  sum (a * b)

total def fact (n : Nat) : Nat :=
  match n
  | 0 => 1
  | k + 1 => (k + 1) * fact k

tool def classify (text : Str) : Result Label Err
  requires text.len > 0 :=
  model "sentiment" |> predict text
```

English-style skin. Rule: `of` takes everything to its right as one argument, so the line below can only mean `sum (a * b)`. `(the sum of a) times b` needs the parentheses.

```
to dot with a and b, vectors of n numbers
  give the sum of a times b
```

YAML skin. YAML carries structure only (names, arguments, types, contracts, tool metadata). Expression bodies are terse-form strings.

```
def: dot
args: {a: Vec f64 n, b: Vec f64 n}
returns: f64
body: sum (a * b)
```

## 6. Core semantics (proposed; to be frozen in Phase 0)

These are this draft's proposals. They have not been reviewed.

### 6.1 Memory
Values are immutable. `let mut` gives a local that can be rebound, never shared. There are no references in the source language.
- Interpreter, JIT and WASM: reference counting, with in-place update when the count is one. Closures capture by value and cannot capture themselves; recursion is only through named functions, which are code and not heap values. Under those two rules cycles cannot form, so no collector is needed. This claim is part of the soundness argument.
- Run-time internals such as lazy prelude binding are write-once, guarded by `std::sync::OnceLock`, and invisible to programs; R11 is about the language.
- Emitted Rust: owned values and borrows chosen by the compiler from last-use analysis; a clone is emitted only where a value is used again after being consumed.

### 6.2 Typed IR
A-normal form over typed registers. Types: fixed-width integers, `Nat` (unsigned 64-bit; overflow is an obligation), `f32`, `f64`, `Bool`, `Str`, `Vec T n`, tuples, sum types, functions, `secret T`. Each function carries its effects (`pure`, `io`, `mcp`) and its obligations. The canonical dump is text, one operation per line, registers renumbered in order of definition, no source positions. The full operation list is a Phase 0 deliverable.

### 6.3 Errors
No exceptions and no panics. Fallible operations return `Result T E` or `Option T`. `?` propagates. `match` must be exhaustive. A function with effect `io` or `mcp` must return a `Result`.

### 6.4 Lengths known only at run time
Input arrives as `Vec f64 ?`, a vector with a hidden length. Two ways to use it:
- `let ⟨n, v⟩ := xs` opens it and brings a fresh `n` into scope;
- `if h : xs.len = m then ... else ...` checks it against a length already in scope; the first branch may use `xs` as `Vec f64 m`.
Neither needs a proof from the user, and both cost one comparison at most.

### 6.5 MCP mapping
- Integers, floats, `Bool`, `Str`: the matching JSON Schema types.
- `Vec T n`: an array, with `minItems` and `maxItems` when `n` is a constant.
- Sum types: `oneOf` with a tag field.
- `Result T E`: `T` is the result; `E` becomes a JSON-RPC error with a fixed code per error variant.
- `secret T`: not allowed in tool arguments or results; a compile error.
- Serving: a bounded pool of std threads; each request runs in its own interpreter state.

### 6.6 Lean and pv
Each obligation becomes one Lean theorem over a small Lean model of the IR types. Prelude theorems are proven once and shipped as a cache keyed by the prelude version. Pinned Lean and pv versions and a per-obligation time budget are Phase 0 deliverables; an obligation that exceeds the budget falls back.

## 7. Architecture

```
terse | YAML | English (voice)  ->  parser  ->  core AST
core AST  ->  type, taint and contract inference  ->  typed IR
typed IR  ->  bytecode interpreter
          ->  template JIT (x86-64, arm64)
          ->  WASM emitter
          ->  Rust emitter + pv contract + Lean obligations
```

- Contracts are inferred and checked once, on the IR.
- The JIT copies and patches a prebuilt machine-code stencil per IR operation. No register allocation across operations in the first version.
- Emitted Rust gets its speed from facts the IR holds and Rust source does not state: lengths and shapes, proven ranges, and aprender kernels.
- Lean runs only under `transpile` and `prove`.

## 8. What is deleted, kept and new

Deleted: notebook, widgets, LSP, quality, oracle, hunt mode, reporting, rhl, computebrick, polars and arrow support, Cranelift, wasmtime, pmcp, tokio and the web stack, async and actors, most features, the current grammar.

Kept in reduced form: front end (rewritten), interpreter (rewritten as a bytecode VM), Rust emitter, WASM emitter, a small CLI (`run`, `transpile`, `wasm`, `prove`, `serve`, `migrate`, `test`).

New: typed IR, inference, template JIT, Lean exporter, pv emitter, YAML and English parsers, taint checker, std-only MCP layer with its own JSON and HTTP/1.1 code.

## 9. Phases

**Phase 0, design freeze. Phase 1 does not start until all of these are committed:**
1. Open questions in section 12 ruled on.
2. Baseline on `9d999b8d`: clean build wall time and peak memory, median of 3 on a quiet build host. Lines and dependency counts are in section 2.
3. R4 spike: one numeric kernel, one string parser, one aprender pipeline, each with reference Rust on both tracks; R4 targets confirmed or changed. The spike hand-writes the Rust the emitter would produce and uses aprender as published today; it is not subject to R1.
4. Benchmark set (about 12 programs) and corpus frozen with expected outputs and Q3 sign-off.
5. Section 6 frozen as an appendix, with the full IR operation list, the English grammar file, and pinned Lean, pv and WASM-runtime versions.
6. Prelude list and exclusion list committed, with contract, panic-freedom and secret-safe status per entry.
7. R1 audit script and the planted-test harnesses shown to fail on broken input.
9. The soundness argument (R11) committed and reviewed.
10. A three-stencil JIT prototype on x86-64 and on a named arm64 host, used to freeze the R5 figures.
8. The dependency-free aprender core crate has a named owner, a date, and a list of the primitives it will hold (O2). Phase 1 can start on that; Phase 5 cannot pass R1 without the crate published.

**Phase 1, core.** Grammar, IR, interpreter, prelude; delete the cut list. R2, R6, R14, R16.
**Phase 2, JIT and WASM.** R3, R5, R7, R15.
**Phase 3, provable transpiler.** R4, R9, R10, R11.
**Phase 4, skins and MCP.** R8, R12.
**Phase 5, release.** R1, R13, full gate, 5.0.0.

## 10. Risks

1. **The dependency-free aprender core does not exist as far as this draft has checked.** ruchy today uses `aprender`, `aprender-compute` and `aprender-core` 0.76.1, whose dependency trees were not measured here. R1, R2 and R13 all depend on that crate. It is work in the aprender repository, on aprender's own release schedule.
2. **std has no TLS.** A std-only MCP layer serves and calls plain HTTP. Sending a bearer token over plain HTTP off the local machine is unsafe. See open question O1.
3. **R4 remains the hardest claim.** rustc already removes many bounds checks, and fallen-back obligations give no gain. Track 2 may show no measurable win. The spike decides.
4. **Inference.** General loop-invariant inference is undecidable. Expect many fall-backs at first; the report shows them.
5. **The trusted base.** A bug in an emitter template or in the Lean model of the IR can produce wrong `unsafe` with every proof green. R9's correspondence table and mutation test reduce this; they do not remove it.
6. **Own JIT on two architectures** is the largest new code and the likeliest source of wrong answers. R15 is the guard.
7. **Version reuse.** A requirement of `^5.0.0-beta.3` matches 5.0.0, so `cargo update` moves a beta user to the new language with no warning. The review advised 6.0.0; the owner kept 5.0.0. The changelog and `migrate` do not prevent the silent move. See O6.
8. **Size.** JIT, transpiler, proof exporter, three parsers, JSON, HTTP and MCP are all code we now own. Under 100,000 lines needs the runtime to shrink from 162,188 to a small fraction.
9. **Secret tracking** stops direct flows and branches. It does not stop timing channels, and it is only as good as the secret-safe marks on prelude entries.

## 11. Not in this spec

Schedule, staffing, tickets, any change to the published betas, and speech-to-text accuracy.

## 12. Still open (owner)

- **O1. TLS.** With no third-party crates there is no TLS. Options: (a) HTTP transport binds to localhost only and remote use goes through a TLS-terminating proxy; (b) stdio only in 5.0.0; (c) a paiml-owned TLS crate, which is a large security-critical project. This draft assumes (a).
- **O2. Who builds the dependency-free aprender core, and by when?** ruchy cannot pass R1 without it.
- **O3. R4 targets** after the spike: confirm 1.2x and 1.05x or set new figures.
- **O4. Section 6 proposals** (memory, IR, errors, lengths, MCP mapping) need review before they are frozen. The memory model in particular decides JIT and emitter design.
- **O5. Which old examples count as "core-language" for R16?** A list is needed; the book chapters on cut features cannot migrate.

- **O6. Beta users.** Because of risk 7, either accept the silent move, or yank the three betas when 5.0.0 ships. Yanking is outside the standing rules and needs an explicit ruling.

## 13. Consolidated review: where each finding is answered

- T-01, P0-1 dependency contradiction and broken lockfile check: decision 15, R1 (uses `cargo metadata` and an allowlist), risk 1, O2.
- T-02, P2-3 WASM runner pin and `io` rejection: R7.
- T-03: Terms.
- T-04, P1-1 panic sources: R10 site list, depth counter, prelude panic status, new planted tests. Allocation failure is declared outside the guarantee.
- T-05, P1-1 correspondence and trusted base: R9 last bullet, risk 5. Reduced, not closed.
- T-06: section 4 first line.
- T-07: R2, Phase 0 item 6.
- T-08, P1-2 floats: R15.
- T-09: R7.
- T-10, P1-3 JIT anchoring, start-up, Lean boundary: R5, R3.
- T-11, P2-1 stale baseline: section 2 now measured on main; section 2.1.
- T-12: R3.
- T-13, P0-2 R4 fairness and evidence: decision 23, R4 tracks, Phase 0 item 3, O3. Open until the spike runs.
- T-14, P2-2 token counting: R6.
- T-15, P1-4 MCP mapping and concurrency: R8, section 6.5.
- T-16, P0-4 secrets: decision 21, R11 (declassify, branches, prelude marks).
- T-17, P2-2 English and YAML: section 5, R12.
- T-18, P0-3 core semantics: section 6, proposed and unreviewed; O4.
- P2-3 migrate gate: R16. Version: decision 22, risk 7.
- Q7 soundness: R11 measure.
- Phase 0 exit checklist: section 9.

## 14. Second-round review of draft 3

agy: PASS for entering Phase 0, with 6 findings. Haiku: FAIL, 14 findings. The review receipts are kept outside the repository. Fixes made after those reviews, not yet re-reviewed:

- Server cannot check a token under the secret rules (Haiku 1): `secret.matches` in R11.
- Bearer token over plain HTTP (Haiku 2, agy 2): loopback-only rule in R8 and in the declassify sink.
- What a failed fall-back check does, and depth limit against plain return types (Haiku 3, agy 1): the fault, defined in Terms and R10.
- Audit labels and circular site count (Haiku 4): audit record in R10, separate IR walk in R9. Planted tests still catch only what is planted.
- NaN in transpiled Rust (Haiku 5): R15.
- R3 and R4 definitions (Haiku 6): R3 input sizing, track 1 note, decision 3 reworded.
- R5 moving target (Haiku 7, agy 6): figures frozen in Phase 0.
- Voice measure (Haiku 8): R12.
- Cycles and lazy binding (Haiku 9, agy 4): section 6.1.
- Semver (Haiku 10): risk 7, O6.
- Stale counts (Haiku 11): section 2.
- Cached proofs in R9 (Haiku 12): R9.
- Phase 0 cannot close (Haiku 13, agy 3): Phase 0 items 3 and 8.
- Smaller gaps (Haiku 14): R2 precondition test, R13 load value, R6 grammar named, `Nat` defined.
- Soundness argument timing (agy 5): moved to Phase 0 in R11.

## 15. Third-round review

agy: PASS for entering Phase 0. Haiku: FAIL, 14 new findings. The review receipts are kept outside the repository. Fixes made after that review, not re-reviewed:

- Secret exits and where tokens come from (1), sink definition and its negative test (2), faults that depend on secrets and fault payload (3): Terms, R11.
- Depth limit and total functions in the R10 guarantee (4): Terms, R10.
- Synchronisation of lazy binding (5): section 6.1.
- Soundness argument and JIT prototype missing from Phase 0 (6, 7): Phase 0 items 9 and 10. The arm64 host is not yet named.
- MCP programs in the WASM measure (8): R7.
- R4 tie and spike scope (9): R4.
- Unbounded float tolerance (10): R15.
- Audit record checks (11): R10.
- R3 reference scope (12): R3.
- Third release state (13): section 4 and decision 3 now say gate with a named owner waiver.
- Two grammars, not three (14): decision 9.

Two rounds have each produced a fresh list from one reviewer. The remaining disagreements are about section 6, which is a proposal to be frozen in Phase 0, so further review is better spent there than on another pass of this document.

## 16. Owner rulings on the open questions (2026-12-18)

These override the text above where they differ.

- **O1 TLS.** A third-party TLS crate is allowed behind an optional `tls` feature, off by default. R1 and R13 are measured on the default build. Without the feature, HTTP MCP is loopback-only; with it, the `Authorization` sink also allows a verified TLS connection.
- **O2 aprender core.** The implementing session builds the dependency-free core crate in the aprender repository through its normal gates. ruchy cannot publish 5.0.0 before that crate is released.
- **O3, O4 design authority.** The implementing session runs the spike, sets the R4 targets from its results, and freezes section 6 after agy and Haiku review. No owner sign-off of the Phase 0 freeze.
- **O5 migrate.** Dropped. R16 is removed and `migrate` leaves the CLI. Risk 7 now has only the changelog as mitigation.
- **O6 betas.** Accepted: the betas stay, nothing is yanked, the 5.0.0 notes say the language changed.
- **O7 landing.** PRs go straight to main in ruchy. After Phase 1 lands, main can no longer produce a beta.4; a fix to the old language would have to branch from tag `v5.0.0-beta.3`.
- **Authority without further asking:** merge PRs in ruchy and aprender after two non-author PASS and green CI; delete the cut code; tag and publish 5.0.0 when the full gate and clean-room are green on the tagged commit.
- **Not granted:** lowering a target. If a spike or measurement shows a number in section 4 cannot be met, work on that requirement stops and the owner is asked. Setting the R4 targets once from the Phase 0 spike is covered by O3; changing any target after that is not.
