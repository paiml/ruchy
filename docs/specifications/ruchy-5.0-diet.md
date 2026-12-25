---
title: Ruchy 5.0 Diet Specification
version: "5.0.0"
status: historical
epic: 432
---

# ruchy 5.0 diet: specification

Status: accepted by the owner on 2026-12-18. Section 6 is a proposal until the Phase 0 freeze.

Terms:
- **pv**: the paiml contract and ontology checker (aprender-contracts).
- **Corpus**: the new test corpus. It is the benchmark set plus every example rewritten in the new grammar, each with a recorded expected output.
- **Obligation**: one fact the compiler must establish, such as "this index is in range".
- **Obligation report**: the list printed by `ruchy prove`. It is new and is not the deleted reporting module.
- **Prelude**: the aprender primitives available in ruchy with no import.
- **Fault**: a defined stop of the running program or request with an error, raised when a fallen-back run-time check fails or a recursion depth limit is reached. A fault carries a fixed code and a source position, never a program value. It is not a Rust panic and not undefined behaviour.

## 1. Summary

ruchy becomes a small, terse scripting language for the sovereign stack, with aprender built in. It has one core language, one typed IR, and four ways to run: a bytecode interpreter, a JIT we write, a WASM emitter, and a transpiler that emits Rust with a pv contract and Lean 4 obligations. Most of today's code is deleted. The build has no third-party crates.

The new language ships as 5.0.0 final. The published 5.0.0 betas use the old grammar and stay on crates.io; nothing is yanked. A requirement of `^5.0.0-beta.3` matches 5.0.0, so the release notes must say prominently that the language changed.

## 2. Where ruchy is today

Measured on main at `9d999b8d` (the 5.0.0-beta.3 tag commit).

- `src`: 644 Rust files, 496,215 lines. `tests`: 166,891 lines.
- 843 packages in `Cargo.lock`. `cargo metadata` lists 73 normal dependencies for the `ruchy` package (optional and target-specific ones included) and 37 feature names (implicit ones for optional dependencies included).
- Largest parts of `src`, in lines: runtime 162,188; backend 81,303; frontend 50,043; bin 33,976.
- JIT today is Cranelift. MCP today is pmcp 2.27. aprender crates are at 0.76.1.
- Clean release build time and peak memory: see section 2.1.

### 2.1 Build baseline

One clean `cargo build --release --locked --bin ruchy` of `9d999b8d` on the build host (8 cores visible, toolchain 1.97.1): 6 min 10 s wall, 605 s user CPU, 1.96 GB peak memory of the largest process, 236 crates compiled, 10.2 MB binary, 896 MB target directory. This is one run on a host that was busy (load about 6.5), so it is an indication and not the baseline. Phase 0 takes the median of 3 on a quiet host. The 10x targets from this single run would be about 37 s and 0.2 GB.

## 3. Decisions

Owner rulings, 2026-12-18.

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
15. **Zero third-party crates in the default build.** ruchy has the algorithms of the dependency-free aprender crates as code of its own, uses the crates only in its tests, and has its own std-only MCP layer. pmcp leaves ruchy. The one exception is an optional `tls` feature, off by default, which may use a third-party TLS crate.
16. **Cached prelude proofs ship with ruchy.** Lean is needed only for new user obligations and for `ruchy prove`.
17. **The benchmark set and reference Rust are reviewed by two reviewers who wrote neither side**, then frozen in the repo. The R4 targets are set once from the Phase 0 spike.
18. **There is no migration tool.**
19. **No async and no actors in the core language.**
20. **Emitted Rust is machine style.** It must be correct and fast, with `// PROOF: <id>` beside every `unsafe`.
21. **Secrets use direct-flow taint with one declassify primitive, and a written soundness argument is required** for the core rules, plus an audit of the emitter templates.
22. **The emitted-Rust benchmark has two tracks**: against plain safe std Rust, and against safe Rust that also calls aprender.
23. **Facts in types (owner ruling, 2026-12-19).** The language gains types that carry a fact a proof can use: an index type `Fin n` (a `Nat` below `n`), facts about the elements of a vector, and loop invariants; where `omega` cannot prove an obligation the user may give a Lean proof. The aim is R4: a check is left out of the Rust only when it is proven, and these are the facts the proofs lack today. Built so far: a proof uses the length a type states, and `Fin n` with the built-ins `fin a i` (checked or proven as an index is) and `nat i`; an index by a `Fin n` read from a vector is proven from its type. Not built yet: facts about elements other than `Fin`, loop invariants, user Lean proofs.
24. **Every engine is fuzzed against the interpreter (owner ruling, 2026-12-19).** Generated programs run on the interpreter, the JIT, the WASM module and the Rust of `transpile`, and any difference fails; the reading of source is compared with an independent reader; an attack audit by reviewers who wrote none of the code is a step of the release. This serves R15 and R10. Built so far: `tests/fuzz.rs` makes a well-typed program from a seed (integers, naturals, floats, truth values, vectors read at a literal, at a `fin` and at an unbounded natural, a record, a variant, `match`, `let`, loops, `if`, calls, `fold`, `sum`) and compares the JIT on every test run, and the Rust of `transpile` (with and without Lean) and the WASM module when asked. Its first run with Lean found a false proof: a theorem that held only number literals, none below zero, was read by Lean as one about natural numbers, where `0 - 4` is 0, so "the result fits" was proven of arithmetic that does not fit and the Rust left the check out. Every literal in a theorem is now written with its type. Not built yet: generated text, function values, `print`, and records or variants as parameters; the fuzz runs as a step of CI; the independent reader; the attack audit.

## 4. Requirements

25. **R4 track 1 target (owner ruling, 2026-12-19).** Asked after the measurements showed a geometric mean of 0.996 on track 1 against a target of 1.05, the owner ruled: "r4 if .996 is fine, new target accepted". The track 1 geometric-mean target is 0.996. The floor of 0.97 on any one program and the track 2 target of 1.02 are not part of the ruling and stand. Why the old target was out of reach: with the proofs done the emitted Rust leaves the checks out, but in these kernels the checks of the safe reference cost almost nothing, since the loops wait on float addition or on memory.

Each requirement except R14 has a measurement that can fail. R3 and R4 are gates. If one fails, the release is blocked unless the owner waives it in writing by name, and a waived release does not make that claim. No target in this section is lowered without an owner ruling.

**R1. No third-party crates.** Every package the build resolves is on an in-repo allowlist of paiml crates. A build of ruchy itself needs none of them: they are for its tests.
Measure: a script reads `cargo metadata --locked` (all targets, dev-dependencies included) and fails on any package of the default build not on the allowlist, and on any allowlist entry whose crates.io owner is not paiml. The script is first shown to fail on a planted third-party crate. `Cargo.lock` alone is not used, because it holds no ownership data.

**R2. aprender is built in.** Every prelude primitive is callable with no import.
Measure: a generated test calls each prelude primitive once; 100% pass. A second check fails if a public primitive of the aprender core is in neither the prelude list nor a written exclusion list. Each prelude entry records its pv contract and its audit record (R10). A third generated test calls each primitive with an input that breaks its precondition and expects the compiler or the run-time check to refuse it.

**R3. Edit-to-result beats Rust.** For each benchmark program, time from a source edit to printed result under `ruchy run` is lower than incremental `cargo build --release` plus run of the reference Rust.
Measure: `ruchy run` uses the JIT. The time includes execution. Inputs are sized so the reference Rust runs in under 100 ms, because the claim is about the edit loop and not about long computations; R4 covers run speed. The edit changes one numeric literal in the main function; cargo has a warm target directory and the reference is a single crate with no dependencies outside the track rules. Median of 10 per program; ruchy wins on every program. `ruchy run` never starts Lean; a test fails if a Lean process is spawned during `run`.
Result (`tests/r3.rs`, 2026-12-24): met on arm64, 1.8 to 30.7 times as fast as cargo (`bench/r5/README.md`), with the code of 2926bc7f0; 5.21.0 itself was not measured again. Not yet measured on a quiet x86-64 host.

**R4. Emitted Rust beats hand-written safe Rust.** Two tracks:
- Track 1: reference is plain safe Rust using only `std`. The ruchy side may use the prelude, so a win on this track includes the gain from aprender kernels and is reported as such.
- Track 2: reference is safe Rust that may call the same aprender primitives.
Measure: `ruchy transpile` output and reference, both built with `rustc -O`, median of 10. On each track ruchy is no slower than 0.97x on any program (measurement noise) and must exceed the geometric-mean target over the whole benchmark set. The geometric-mean targets were set once from the Phase 0 spike, as decision 17 provides and under the owner's ruling of 2026-12-18 that the implementer sets them from its results: 0.996x on track 1 (owner ruling of 2026-12-19; it was 1.05x) and 1.02x on track 2. The spike, its figures and the reasons are in `ruchy-5.0-diet-phase0.md`. Each numeric kernel is measured at two sizes, one that fits in the L2 cache and one that does not, and the reference is the fastest safe version the reviewers can write.

Result (`tests/r4.rs`, 2026-12-24, `bench/r4/results/2026-12-24-arm64.tsv`): track 1 is met on arm64, 1.008 against 0.996, the slowest program at 0.998. Track 2 is not met, 1.008 against 1.02; the owner waived it for 5.21.0 only (#433). Not yet measured on a quiet x86-64 host.

**R5. Fast JIT.** One pass from typed IR to machine code.
Measure, on x86-64 and arm64:
- code generation at least 1,000,000 IR operations per second per core, with parsing and inference timed and reported separately;
- process start to first result under 10 ms for a hello program, with the prelude bound lazily;
- steady-state speed at least 3x the interpreter on the geometric mean of the benchmark set, and no slower than an absolute time per benchmark that Phase 0 freezes from a prototype of three stencils. The interpreter is a register bytecode VM. Neither figure changes after Phase 0. An IR operation is one line of the canonical dump (section 6.2).
Result (`tests/r5.rs`, 2026-12-25): met on arm64, 5.5 million operations a second, 0.59 ms to the first result and 7.33 times the interpreter (`bench/r5/README.md`). Not yet measured on a quiet x86-64 host. The absolute times were not frozen in Phase 0, so this departs from the text above: they are in `bench/r5/absolute.tsv`, taken on a quiet host from the JIT that came with that file, a tenth more than each program took, and are frozen with the set (`bench/r5/FROZEN.sha256`).

**R6. Terse grammar.**
Measure: the core grammar file has at most 60 productions. Corpus programs have at least 30% fewer tokens than the same programs in the old grammar (the grammar at tag `v5.0.0-beta.3`), counting lexical tokens only (no indent, dedent or newline tokens on either side).

**R7. WASM is first class.** Every program that uses no files, network or MCP compiles to WASM with the same output. No WASM runtime crate is in the build.
Measure: every corpus program whose effect is `pure` runs natively and under WASM; outputs match under the R15 rule. Compiling an `io` or `mcp` program to WASM gives a fixed compile-time error; a test checks it. The test job uses one outside WASM runtime binary whose name and version are pinned in the repo in Phase 0.

**R8. MCP is first class.** A function marked `tool` is served over MCP, and ruchy calls MCP tools as ordinary functions. The layer is std-only.
Measure: an end-to-end test starts a ruchy server, lists tools, calls one, and is refused without a token and with a wrong token. Without the `tls` feature the HTTP transport binds to and connects to loopback addresses only; a test checks that any other address is refused. With it, remote peers are allowed over verified TLS. A second test has a ruchy program call that tool as a function. A third sends 32 concurrent requests and checks every reply. Transports are stdio and streamable HTTP. Type mapping (section 6.5) is tested with one tool per ruchy type kind.

**R9. Provable output.** `ruchy transpile` writes the Rust, a pv contract and a Lean 4 file. Every `unsafe` names its obligation.
Measure:
- an obligation is emitted for every site in the R10 list; a separate walk of the IR, written apart from the emitter, counts the sites and fails if they exceed the obligations;
- every obligation not reported as fallen back is checked by Lean with no `sorry`, or is covered by a shipped prelude proof whose cache key matches; CI re-checks every cached proof in Lean at each release;
- no `unsafe` lacks a proven obligation id;
- pv validates every contract; a planted false contract is reported;
- correspondence: for each emitter template that produces `unsafe`, a reviewed table states the exact precondition the Rust needs and the Lean statement that gives it, and a mutation test weakens each Lean statement in turn and expects the build to stop emitting that `unsafe`.

**R10. No panics, termination, contracts hold.**
Obligation sites: indexing, add, subtract, multiply, negate, divide and remainder (zero divisor and `MIN / -1`), shifts, float-to-int conversion, unwrap of an option or result, every `total` function, every stated contract, and every call to a prelude primitive (its pv precondition).
The guarantee is: code with no fallen-back obligation and no recursion outside `total` functions cannot panic and cannot fault. Every recursive function, total or not, carries the depth counter unless its recursion depth is proven bounded; a `total` function whose termination proof fell back is treated as not total and reported. Code with fall-backs cannot panic but can fault. Source types do not change; in emitted Rust a function that can fault returns `Result<T, Box<Fault>>` and callers propagate it, and in the interpreter, JIT and WASM a fault unwinds to the program or request boundary.
Outside the guarantee, stated in the docs: allocation failure aborts the process, with one exception: a prelude call that is asked for a vector of a size it cannot reserve (`zeros n`) faults. Recursion in functions not marked `total` carries a depth counter and faults at the limit; it does not overflow the stack. The limit is the same in every back end, so a program faults at the same call everywhere: 100,000 calls in progress, or 16,777,216 IR registers held by the calls in progress together, whichever comes first.
Only primitives with an audit record are in the prelude. An audit record names the commit audited, the method (proof, or review plus at least 1,000,000 fuzz inputs that satisfy the precondition with no panic), and a reviewer. A check compares the reviewer with the git authors of the primitive and fails on a match. All others are on the exclusion list.
Measure: under `--strict` the benchmark set has 0 fallen back. Planted tests, each of which must be reported and never proven: reachable overflow, out-of-bounds index, `MIN / -1`, oversized shift, a `total` function that loops, deep recursion in a non-total function, a prelude call that breaks its precondition.
Built so far: `diet/tests/suite/planted.rs` plants each of these but the shift and the prelude call, with the faulting value passed in and again written out where it is used, and adds a zero divisor, `MIN % -1`, a negation of `MIN` and a natural below zero. On every test run each program faults in the interpreter, `prove` lists the place and `--strict` refuses the program; with Lean named (by hand, not in CI) the place stays checked at run time. For deep recursion the place listed is a sum of the function that recurs: the count of calls is not an obligation. The prelude call is planted by the list of built-ins, whose own test runs each breaking call; with Lean named, this file reads from `prove` that no such call is said to be proven. Open: the language has no shift and no float-to-int conversion, so those two sites are not planted; the other engines are compared with the interpreter by `tests/fuzz.rs` and `tests/suite/run.rs`, not by this file.

**R11. No data races, no secret leaks.**
- Races: the core language has no shared mutable state, no async and no actors. Server handlers run isolated.
- Secrets: a value of type `secret T` cannot flow to output, logs, error messages or tool arguments. Branching on a secret is rejected. Results computed from a secret are secret. Compiler-inserted checks count as branches: an arithmetic, index or divide obligation on a secret operand must be proven, and if it falls back the program is rejected, so a fault can never depend on a secret. There are two ways out, both built in. `declassify` requires a named sink, and the only sink in 5.0.0 is the `Authorization` header of an MCP HTTP request whose resolved peer address is loopback, or, with the `tls` feature, whose connection is verified TLS; the loopback check is on the connected socket address, not the host name. The stdio transport carries no token. `secret.matches` compares a secret with a public value in constant time and returns a public `Bool`, which the program may branch on; this is a deliberate one-bit release. The server uses it to check an incoming token: the request header arrives as a public `Str`, and the expected token is read as `secret Str` from an environment variable or file by a built-in.
- A prelude primitive accepts a secret only if its entry is marked secret-safe; its result is then secret.
- Built so far: the type `secret T` and its rules in the checker, and (`oblige::secret`) the rejection of a program in which a check that reads a `secret` is not proven. `run`, `check`, `ir`, `test`, `wasm` and `serve` start no Lean, so they reject every such program; `prove` and `transpile` take it when Lean proves the check. Also built: `secret_file path`, which reads a file as a `secret Str`, and `secret.matches secret public`, which compares every byte of the public text whatever the earlier ones gave (nothing measures the time it takes). Built as well: `secret_env name`, which reads a variable of the environment as a `secret Str` (`Err NotFound` when it is not set), and `declassify authorization token`, which takes a `secret Str` and from then on, for the rest of that run, sends it as the `Authorization: Bearer` header of every call of a tool, in place of the token in `RUCHY_MCP_TOKEN`. `authorization` is the only name `declassify` takes; any other is refused when the program is read. It gives `Result () McpError`: `Err Unauthorized` when the text could not be the value of a header (it is empty, or has a space or a byte that is not visible ASCII), which is one more public bit, and the text is then not sent. A program names only numeric loopback addresses, and the client now also asks the connected socket for its peer address and sends nothing unless that is loopback. Both have effects (`io`, `mcp`), so neither is in a pure function or in a WebAssembly module. `transpile` writes `secret_file`, `secret_env` and `secret.matches` as Rust, the last with the same loop over every byte, and refuses `declassify`: the Rust has no MCP client. The negative suite is `diet/tests/suite/secret_flows.rs`: each flow is rejected by `check` and by `run`, and where taking the word `secret` out leaves a program, that program compiles; a refused token is shown to leave the earlier one in use. The suite holds the flows its author thought of, and nothing generates them. The server of `serve --http` reads the token it asks for with the function behind `secret_env` and compares what a request gives with the function behind `secret.matches`; the token is not a value a program of the language holds, since a tool is not given the headers of its request. Not built: `declassify` over verified TLS (there is no `tls` feature yet). The soundness argument is `ruchy-5.0-diet-soundness.md`: an argument on paper by the author of the code, read by the reviewers of the change that added it; no machine checks it, and no test states its three claims.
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
- transpiled Rust follows the other three rules (no fused multiply-add, signed zero as in IEEE 754, no flushed subnormals) and prints what the interpreter prints for code that calls no prelude primitive. It does not replace a NaN result, because nothing in the emitted file can tell two NaNs apart: it has no operation on the bits of a float, a comparison with a NaN and an operation on a NaN give the same whichever NaN it is, and every NaN is printed as `NaN` whatever its sign. A back end that hands floats to another (the JIT, WASM) still replaces them. If the language gains a way to see the bits of a float, the Rust must replace NaNs again at that place. Results of prelude primitives are compared with `|a - b| <= atol + rtol * max(|a|, |b|)`, with `atol` and `rtol` recorded per primitive in the prelude list and capped at `rtol <= 1e-9`, `atol <= 1e-12` for f64; a primitive that needs more is excluded from the comparison by name, and the list of such names is reported.
- Measured so far on arm64 (one Linux host, 2026-12-19, at the commit that added the arm64 JIT): the crate builds and its tests pass (499 passed, 0 failed), among them the tests of the JIT, which are the same tests on both machines; the fuzz test of the JIT against the interpreter passes on 20,000 seeds; the corpus and the run tests agree between the interpreter and the Rust of `transpile` (2 and 41 tests, with the ignored ones). Measured there one commit earlier, before there was a JIT: the fuzz test of the Rust on 150 seeds, and the WASM tests and the WASM fuzz test under the pinned wasmtime, with the runtime module built on x86-64. Not measured there: Lean and the pinned toolchain (the host had rustc 1.100.1). Speed was measured there at the commit that added the helper calls (the JIT bullet of the architecture section has the figures); that host and the x86-64 host were both running other work, so the figures are not an R5 verdict.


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

English-style skin. Rule: `of` takes everything to its right as its last argument, so the line below can only mean `sum (a * b)`. `(sum of a) times b` needs the parentheses.

```
define inner taking a as (Vec of f64 and n) and b as (Vec of f64 and n) giving f64 as
  sum of a times b
```

Rules of the English skin as built (`diet/src/english.rs`, `diet/grammar/english.grammar`):
- A file named `.en` or `.voice` is read as this skin. The grammar file holds every word, the order of the words, and the terse tokens they stand for; the program reads that file and nothing else.
- Each declaration is read every way the grammar allows. Exactly one way: its tokens go to the parser of the terse form. None or more than one: the text is refused. So a second reading is found on every run, not only in a test.
- Line ends, indentation, commas and full stops mean nothing; `(` and `)` are the words `open` and `close`. Blocks are closed by `end`. A number is digits or number words (`twenty seven`, `five million`, `zero point nine nine nine`), the longest run that is one number. So a spoken transcript, with no punctuation and numbers in words, is a text of this skin.
- Status: each of the eight benchmark programs has an English form and a spoken transcript in `diet/corpus/`; tests compare the IR dump of each with the terse form's, byte for byte, and count the readings of every example. Not done: strings, tuples, `|>`, `?`, `->` types, type parameters, `if` without `else`, tool addresses and some patterns have no English form; names are spelled as in the terse form, so a transcript writes `total_of` and `f64` as one word each.

YAML skin. YAML carries structure only (names, arguments, types, contracts, tool metadata). Expression bodies are terse-form strings.

```
def: dot
args: {a: Vec f64 n, b: Vec f64 n}
returns: f64
body: sum (a * b)
```

Rules of the YAML skin as built (`diet/src/yaml.rs`):
- A file named `.yaml` or `.yml` is read as this skin. One declaration per YAML document; documents are separated by `---` lines.
- A function has `def`, `returns` and `body`, and may have `args` (a map from each parameter to its type, in order), `requires` and `ensures` (one contract or a list), and `total` and `tool` (`true` or `false`).
- A type has `type`, may have `params`, and has either `record` (a map from each field to its type) or `variants` (a map from each constructor to the list of the types it holds).
- Types, contracts and bodies are terse-form text, parsed where they sit, so errors carry the line and column of the YAML file.
- Only block maps and lists, one-line `{..}` and `[..]` of plain text, plain text and literal blocks after `|` are read. Text that YAML would read another way is refused with advice to use a block. Quoted text, anchors, tags and folded text are not read.
- Status: each of the eight benchmark programs has a YAML form in `diet/corpus/`, and a test compares its IR dump with the terse form's, byte for byte. A tab anywhere in plain text is refused, also between two words, where YAML 1.2 would read it as part of the text. Not done: no test reads the files with an independent YAML parser.

## 6. Core semantics (proposed; to be frozen in Phase 0)

These are proposals. They are frozen, with any changes, at the end of Phase 0.

### 6.1 Memory
Values are immutable. `let mut` gives a local that can be rebound, never shared. There are no references in the source language.
- Interpreter, JIT and WASM: reference counting, with in-place update when the count is one. Closures capture by value and cannot capture themselves; recursion is only through named functions, which are code and not heap values. Under those two rules cycles cannot form, so no collector is needed. This claim is part of the soundness argument.
- Run-time internals such as lazy prelude binding are write-once, guarded by `std::sync::OnceLock`, and invisible to programs; R11 is about the language.
- Emitted Rust: owned values and borrows chosen by the compiler from last-use analysis; a clone is emitted only where a value is used again after being consumed.

### 6.2 Typed IR
A-normal form over typed registers. Types: fixed-width integers, `Nat` (unsigned 64-bit; overflow is an obligation), `f32`, `f64`, `Bool`, `Str`, `Vec T n`, tuples, sum types, functions, `secret T`. Each function carries its effects (`pure`, `io`, `mcp`) and its obligations. The canonical dump is text, one operation per line, registers renumbered in order of definition, no source positions. The full operation list is a Phase 0 deliverable.

A float literal is an `f64`, or an `f32` where the program asks for one; an integer literal is an `Int` or a `Nat` in the same way. The value of an `f32` literal is the `f64` nearest to the digits written, rounded to the nearest `f32` with ties to even, and a literal that would round to an infinity is a compile error. So is an `f64` literal too large for a finite `f64`, such as `1e400`. Nothing converts between number types silently: `int_to_f64`, `f64_to_f32` (rounds to nearest, ties to even) and `f32_to_f64` (exact) do. In the dump an `f32` constant ends in `f32`.

### 6.3 Errors
No exceptions and no panics. Fallible operations return `Result T E` or `Option T`. `?` propagates. `match` must be exhaustive. A function with effect `io` or `mcp` must return a `Result`.

A `total` function is proven to end by a fixed test, and by nothing else in 5.0.0. It has no `while` loop. Every other declared function it uses is proven, so two functions that call each other are not. When it calls itself, one parameter is smaller at every such call: the argument is a name bound inside a constructor, tuple or `k + 1` pattern that matched that parameter. No parameter has a function in its type, and no function it calls back takes a function. A function outside the test is reported by `ruchy check` and runs as one not marked `total`; `--strict` rejects the program.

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
- Details fixed in the build: a tuple is an array with one item for each part; a record is an object with exactly its fields; a variant is `{"tag": name}`, with `"args"`, an array, when it has fields; a declared type is under `$defs`. A whole number written with a fraction or an exponent is not an `Int` or a `Nat`. A size name (`Vec f64 n`) has one length across the arguments of a call. A function, an open type, and an error type of more than 99 variants are compile errors in a tool, as `secret` is.
- Error codes: -32602 for arguments that are not values of the parameters, -32000 for a fault, -32001 downwards for the variants of `E` in order (-32001 when `E` is no sum type) with the value in `data.error`, -32603 for a result with no JSON form (a float that is not finite, or nesting too deep to read back).
- Built so far: `ruchy serve <file>` on stdio, one message a line, one call at a time; and `ruchy serve --http <address> <file>`, which answers `POST /mcp` on a loopback address, one message a request, from a pool of 8 threads with up to 64 connections waiting. The token is the value of `RUCHY_MCP_TOKEN`, or is made and printed on standard error when that is unset. The server checks the token itself, in constant time; it is not yet a `secret Str` of the language. Not built yet: the `tls` feature, a stream of events on `GET`, and sessions.
- A program calls a tool of another server as a function. The tool is declared with its types and, as its body, its address: `tool def add (a b : Int) : Result Int McpError := tool "http://127.0.0.1:8080/mcp"` (in the YAML skin, the key `at:` in place of `body:`). The address is a loopback address and a port in numbers, checked when the program is compiled; a program that names any other address does not compile. A call is one `POST` of `tools/call` with the token in `RUCHY_MCP_TOKEN`, and gives `Ok` of the result, read by the type declared, or `Err` of `Unreachable`, `Unauthorized`, `ToolFailed code message`, `BadReply why` or `BadArgument why`. A function that calls one has the effect `mcp`. Such a program runs with `ruchy run` only: it is not written as Rust and not packed as WebAssembly. Not built yet: `initialize` and sessions (so the server must answer `tools/call` at once, as `ruchy serve --http` does), a chunked reply and a stream of events. The token a call sends may be given by the program instead, as a `secret Str`, with `declassify authorization` (R11).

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
- First JIT version (x86-64 Linux and arm64 Linux, the same templates written once for each machine; elsewhere `run` is the interpreter alone): the templates are made from the interpreter's bytecode, which is the IR with its control flow turned into jumps, and values stay in the interpreter's frame. Instructions on numbers and `Bool`s and the jumps have templates. Machine code hands any other instruction, a register that does not hold what its type says, and any result that is an overflow, a zero divisor or a NaN back to the interpreter at that instruction, so faults and NaNs are made in one place. A call of a function whose registers all hold numbers and `Bool`s is a machine call, with the callee's frame right after the caller's in the interpreter's stack of registers, and its `ret` returns in machine code; when machine code stops inside such calls, each writes a record on the way out and the interpreter takes the calls up from the records. A read of an element of a vector of numbers or `Bool`s, its length, and a write of an element back to the same variable are machine code too: the read leaves for the interpreter when the index is outside the vector, the write also when anything else refers to the vector or the element written over has a reference count. A read of a part of a record or tuple that is a number or a `Bool` is machine code as well, and leaves for the interpreter when the value has no such part; this was added after the first measurements below. An instruction that makes, reads or changes a vector, tuple, record, variant, text or function value in any other way has no template of its own: machine code calls a helper, which runs the interpreter's code for that one instruction on the same frame, and leaves for the interpreter only when that code reports a fault. Calls of functions whose registers hold such values are machine calls as well, with helpers that clone the arguments into the new frame, drop the frame at the `ret` and move the result. (Since v5.21.0 machine code does this itself and changes the reference counts; the helpers are left for texts, function values and the last reference to a value.) Contracts and calls of built-ins and of function values still leave for the interpreter. Where the counts, the pointer and the length of a vector are is found at start from a vector made for that, and with any other layout than the expected one these templates are not made. Measured for R5 on one x86-64 host, release build, 2026-12-19: bytecode and machine code for 92,007 operations in 27.5 ms, which is 3,350,000 operations a second on one core (lowering to IR, 28 ms more, counted too: 1,650,000); `ruchy run` of a one-line program, process start to exit, median 3.0 ms of 10 runs; and on the eight programs of `diet/corpus/` (best of five runs each) a geometric mean of 3.11 times the interpreter: float 14.4, vector 8.6, calls 7.8, loop 5.9, cholesky 1.4, fold 1.3, list 0.96, record 0.88. `diet/corpus/` is the start of the benchmark set, each program with its recorded result, which a test checks on the interpreter and the JIT; the set is not frozen, and the Rust and WASM back ends and the other two skins are not yet run on it, so R5 is not met. Measured again with the helper calls, 2026-12-19, release builds, best of five runs each, both hosts running other work at the time: on the x86-64 host a geometric mean of 3.50 (vector 12.6, float 11.3, calls 7.7, loop 7.2, fold 1.44, record 1.39, cholesky 1.34, list 1.08), on the arm64 host 3.96 (loop 14.5, vector 13.6, float 10.8, calls 6.3, record 1.70, cholesky 1.52, fold 1.40, list 1.26). These are not a verdict: R5 wants a frozen set and a quiet host. Seven of the eight have a reference in hand-written safe Rust beside them (`corpus/*.rs`; `cholesky` has none yet), and each reference and each transpiled program prints the recorded result. Measured by hand on the same host, medians, not yet by a test: the transpiled Rust, which keeps every run-time check, takes 1.1 (record) to 2.4 (list) times as long as the reference, so R4 is not met; and against `rustc -O` plus the run of the reference, without cargo, `ruchy run` wins on calls (23 ms to 141), vector (19 to 186) and float (92 to 153), ties on fold (186 to 184) and loses on loop (218 to 157), record (319 to 144) and list (628 to 222), so R3 is not met. The crate has `unsafe` in one module only: the one that maps the code and calls it.
- WASM, first version: `ruchy wasm` checks the program, refuses one whose `main` is not `pure`, and writes a module that is the ruchy runtime built for `wasm32-wasip1` with the text of the program, in the form it was written in (terse, YAML or English), in a data segment. The module runs the program on the interpreter, so it prints what `ruchy run` prints. It does not yet emit WASM code from the IR, and it compiles the program again when it starts: those passes are recursive, so the deepest programs the parser takes need more stack than wasmtime gives by default (`diet/wasm/README.md`). The runtime is named to `ruchy wasm` by a variable until the release packs it. The test runtime is pinned in `diet/wasm/runtime.pin`.
- Rust, first version: `ruchy transpile` prints the program as one Rust source file that needs only the standard library, has no `unsafe` unless Lean proved a check away (next bullet), and makes every other check the interpreter makes, so it prints what `ruchy run` prints and ends with the same status. A test builds the file with `rustc`, as edition 2015 or 2021 in turn, for each program of the interpreter's `gives` and `faults` tests and compares; a program the emitter refuses by the rules here, or that ends in the interpreter with the register limit or an internal fault, is not compared. The same test compares the Rust with the interpreter for every arithmetic operation and comparison on the values at the edges of each number type: 2,222 pairs, 83 of them faults. It does not yet call aprender (the pv contract and the Lean file are written by `transpile --out`, next bullet), and it is not yet measured to be faster than hand-written Rust. The built-ins it writes are `sum`, `map`, `fold`, `zeros`, `fill`, `fin`, `nat`, the three number conversions and `print`; a program with another is refused. Two limits differ from the interpreter: the limit on the registers of the calls in progress is not kept, and a function with very many registers can use up the one GiB stack before the depth of calls is reached.
- Lean, first version: `ruchy lean FILE` prints one theorem over Lean's `Int` for each arithmetic result and each index of the program, with the facts that hold on the way to it; `omega` is the only proof tried. `ruchy prove` runs Lean on that file when `RUCHY_LEAN` names the binary of the pinned release (`diet/lean/lean.pin`), within 120 seconds for the file, and marks an obligation proven only when Lean says its proof rests on the axioms of its logic alone. Contracts and the preconditions of built-ins are not stated, and there are no loop invariants. `ruchy transpile` runs Lean the same way when `RUCHY_LEAN` is set and leaves out the check of each arithmetic result and each index whose theorem was proven: proven arithmetic is written as wrapping arithmetic, and a proven index as `get_unchecked` in an `unsafe` block after the name of its theorem; without the variable its Rust has every check and no `unsafe`. The table of what each `unsafe` needs and what its theorem must state is in `diet/THREAT_MODEL.md`; the emitter reads the statement back and uses no other form, and a test that weakens the statement expects no `unsafe`. No other back end drops a check. `ruchy transpile --out DIR FILE` writes three files into `DIR`: the Rust, the Lean file of `ruchy lean`, and a pv contract of kind `schema` that has one entry for each obligation `ruchy prove` lists, with whether it is proven and, where one states it, the name of its theorem, which is the name the Rust gives after `PROOF:`. `pv validate` (0.75.3 and 0.77.0, by hand and in a test that is not a step of CI) reports no error and no warning on such a contract; it checks the shape of the file and nothing about the program, so pv does not yet check a claim: the kind is `schema` because pv asks a `kernel` contract for Kani harnesses, which are not written. `ruchy transpile --check DIR FILE` writes nothing and reports each of the three files in `DIR` that is not, byte for byte, what `transpile --out` writes for the program now, with the first line that differs; tests plant a contract that says `proven` of a checked index, Rust and a Lean file changed by hand, and the files of another program, and expect each to be reported. That is how a false contract is reported: by ruchy writing the contract again, not by pv reading it. It needs the program named as it was and `RUCHY_LEAN` set as it was. The separate walk is `diet/src/sites.rs`: it counts the places that can fault from the text `ruchy ir` prints, line by line, sharing no code with the list of obligations, the theorems or the emitter, and `transpile` stops when a function has more places of a kind (indexes, arithmetic results on whole numbers, contracts, calls of a built-in with a precondition, `total`) than obligations of it. A test takes each obligation of a program away in turn and expects the stop. It is a count and not a pairing, and it reads the same list of built-ins as the obligations do. Not built: a pinned pv. Leaving the proven checks out does not yet make the Rust faster: measured by hand on one loaded x86-64 host on 2026-12-19 (`rustc -O`, median of 7 runs, whole process, in ms; reference, Rust with every check, Rust without the proven ones): loop 13, 26, 23 (4 checks left out); calls 4, 5, 7 (2); list 41, 100, 102 (0); record 1, 3, 2 (0); vector 3, 6, 6 (3, all three `unsafe`); float 15, 31, 31 (1); fold 3, 9, 9 (0). The cause has not been measured. The author's reading, not a finding: in `loop` the two checks left are on the sum kept across the loop, which needs a loop invariant to prove, and elsewhere the time is in how the Rust is written more than in checks. R4 is not met. After the Rust stopped replacing NaN results (see the float rules), `float`, as Rust with the proven checks left out, took 10 ms of user CPU time against 11 for its hand-written reference (least of 15 runs, same host, by hand; before the change 21; user CPU time, so not comparable with the medians above). With the fault of a function result behind a pointer, and the programs made longer by hand (`fib 36`, 200,000,000 turns of `loop`), least user CPU time of 5 runs in ms, reference, before, after: calls 37, 150, 118; loop 236, 336, 293. A first kernel of the kind R4 asks for, a 3-point stencil over 32,768 `f64` run 20,000 times against a safe reference written with `windows(3)`, measured the same way (least of 7): 2,770 ms with every proven check left out, against 249 for the reference; after a loop was made to take each vector it reads or writes elements of as one slice before its first turn, 264 against 269, and 271 with every check kept. One author wrote both sides and the host was loaded, so this is a tie on one program and not an R4 result. R4 is still not met. A first part of its benchmark set is in `diet/bench/r4/`: the dot product with 8 sums and the 3-point stencil, each at 2^15 and 2^20 elements, with safe references (`chunks_exact(8)`, `windows(3)`). One run on a loaded host, median of 10, proven checks left out: reference time over emitted time 0.99, 0.99, 1.00 and 0.99, geometric mean 0.995. That is above the floor of 0.97 and under the target of 1.05. The gather kernel was added with the built-in `fill n v` (a vector of `n` of `v`), and its index into the data was at first checked on both sides. Two runs of the measuring test over all six programs gave geometric means of 1.005 and 0.995, with single programs between 0.93 and 1.15; one program moved by 0.13 between the two runs and three moved by 0.05 or more, so on a loaded host the set does not show more than a tie. With the gather then written over `Vec (Fin n) m`, so that Lean proves the index from the type and the kernel is written with no check, two more runs gave 1.008 and 1.001, and the gather itself 0.97, 0.97 (larger) and 1.01, 1.03 (smaller): leaving the check out was not measurably faster than the checked reference. A figure of 0.73 for the larger gather, timed by hand and written here before, is contradicted by both runs and is withdrawn. The parser, the pipeline and track 2 are not in the set, because the language cannot express them yet, and the references have not had the two reviews R4 asks for. No command but `prove` and `transpile` starts Lean.
- Emitted Rust gets its speed from facts the IR holds and Rust source does not state: lengths and shapes, proven ranges, and aprender kernels.
- Lean runs only under `transpile` and `prove`.

### 7.1 What a claim means

These rules hold for every back end and for the release. Several follow the practice of the Rattle research compiler (github.com/anthropics/rattle).

- The interpreter is the specification. The claim of each back end is one line: it prints what the interpreter gives and ends as it does. Proofs and checks are about the typed IR. The step from source text to IR is trusted, and the release says so.
- No pass is had by weakening a claim: not by a weaker contract, a stronger `requires`, a check left out, or a switch that skips a proof. What cannot be proven is named, with the reason.
- The contract of a prelude primitive is an assumption. `ruchy prove` lists every obligation that fell back to a run-time check, and ends with what its verdict takes as given: the reading of the source into IR, and the contract of each built-in the program uses.
- The release has a threat model (`diet/THREAT_MODEL.md`, kept current with each change to a claim): what a proven program guarantees, what is trusted, the known holes, and how each part was tested, with counts. How a run ends when it is out of stack or memory, time and side channels are outside every claim, but for what the threat model says of a WASM trap.
- A cached result is keyed on the content of all it depends on, or it is not cached.
- Before release each back end is to be fuzzed against the interpreter, and contracts tested with false claims that must be refused as well as true ones that must pass.

## 8. What is deleted, kept and new

Deleted: notebook, widgets, LSP, quality, oracle, hunt mode, reporting, rhl, computebrick, polars and arrow support, Cranelift, wasmtime, pmcp, tokio and the web stack, async and actors, most features, the current grammar.

Kept in reduced form: front end (rewritten), interpreter (rewritten as a bytecode VM), Rust emitter, WASM emitter, a small CLI (`run`, `transpile`, `wasm`, `prove`, `serve`, `test`). `ruchy test FILE` runs each function whose name starts with `test_`, takes no parameters and gives a `Bool` or a `Result Bool e`; each starts from a fresh state, a test passes when it gives `true` or `Ok true`, and the status is not 0 when one does not pass or the file has none.

New: typed IR, inference, template JIT, Lean exporter, pv emitter, YAML and English parsers, taint checker, std-only MCP layer with its own JSON and HTTP/1.1 code.

## 9. Phases

**Phase 0, design freeze. Phase 1 does not start until all of these are committed:**
1. Baseline on `9d999b8d`: clean build wall time and peak memory, median of 3 on a quiet build host. Lines and dependency counts are in section 2.
2. R4 spike: one numeric kernel, one string parser, one aprender pipeline, each with reference Rust on both tracks; R4 targets confirmed or changed. The spike hand-writes the Rust the emitter would produce and uses aprender as published today; it is not subject to R1.
3. Benchmark set (about 12 programs) and corpus frozen with expected outputs.
4. Section 6 frozen as an appendix, with the full IR operation list, the English grammar file, and pinned Lean, pv and WASM-runtime versions.
5. Prelude list and exclusion list committed, with contract, panic-freedom and secret-safe status per entry.
6. R1 audit script and the planted-test harnesses shown to fail on broken input.
7. The soundness argument (R11) committed and reviewed.
8. A three-stencil JIT prototype on x86-64 and on a named arm64 host, used to freeze the R5 figures.
9. The dependency-free aprender crates are identified and the work to remove their remaining dependencies is filed upstream. Phase 5 cannot pass R1 until they are released.

**Phase 1, core.** Grammar, IR, interpreter, prelude; delete the cut list. R2, R6, R14.
**Phase 2, JIT and WASM.** R3, R5, R7, R15.
**Phase 3, provable transpiler.** R4, R9, R10, R11.
**Phase 4, skins and MCP.** R8, R12.
**Phase 5, release.** R1, R13, full gate, 5.0.0.

## 10. Risks

1. **aprender has no dependency-free release yet.** The `aprender-core` crate ruchy uses today pulls about 300 third-party crates. Five leaf crates (tensor, rand, solve, sparse, fft) depend only on `thiserror`; removing it makes them the base of the prelude. Models beyond what those crates hold must be written on top of them. This is work in the aprender repository, on its release schedule.
2. **std has no TLS.** The default build serves and calls plain HTTP on loopback only. Remote use needs the optional `tls` feature or a proxy.
3. **R4 remains the hardest claim.** rustc already removes many bounds checks, and fallen-back obligations give no gain. The spike showed ties on kernels larger than the cache and median gains of 19% or less elsewhere against the best safe reference it had, so the targets are small (section 4).
4. **Inference.** General loop-invariant inference is undecidable. Expect many fall-backs at first; the report shows them.
5. **The trusted base.** A bug in an emitter template or in the Lean model of the IR can produce wrong `unsafe` with every proof green. R9's correspondence table and mutation test reduce this; they do not remove it.
6. **Own JIT on two architectures** is the largest new code and the likeliest source of wrong answers. R15 is the guard.
7. **Version reuse.** A requirement of `^5.0.0-beta.3` matches 5.0.0, so `cargo update` moves a beta user to the new language with no warning. The owner accepted this; the only mitigation is the release notes.
8. **Size.** JIT, transpiler, proof exporter, three parsers, JSON, HTTP and MCP are all code we now own. Under 100,000 lines needs the runtime to shrink from 162,188 to a small fraction.
9. **Secret tracking** stops direct flows and branches. It does not stop timing channels, and it is only as good as the secret-safe marks on prelude entries.

## 11. Not in this spec

Schedule, staffing, tickets, a migration tool, any change to the published betas, and speech-to-text accuracy.

