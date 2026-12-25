# Attack audit of `THREAT_MODEL.md`, 2026-12-24

Two reviewers who did not write the code tried to show that claims of `THREAT_MODEL.md` are false: `gemini-4-hydrogen-low` and `claude-sonnet-5-6`. Each read all four areas of [the prompt](attack-audit-prompt.md), one area at a time, at commit 6197831d4. The author, `claude-opus-5-6`, then ran each finding on that commit before changing anything.

All of these are fixed. Each has a test, but for the one that says it has none. The list has the findings by kind; `CHANGELOG.md` and the pull requests have the details.

## The worst

**`ruchy prove` said `proven` of reads outside a vector (#734).** A register of type `Fin n` was taken as proof that `n` is not 0, also where the value was never made: after a loop that may have no turns, before it, or in an `ensures`. The Rust of `ruchy transpile`, and of `ruchy build --prove`, with `RUCHY_LEAN` left out the check and read there. The interpreter and the JIT fault as they should. This is in every release from 5.0.0 to 5.20.0: 5.0.0, 5.2.0, 5.6.0 and 5.12.0 were tried and call a read at 999 of an empty vector proven. After the fix the same 1,812 places of our own programs are proven as before. In a random search the old prover was wrong in 3 of 120 programs and the new one in none of 2,520. Added on 2026-12-25: 5.20.0 also calls a write at 999, a sum that does not fit and a division by zero proven in the same way, and the fix covers all three (#740).

**A contract in a module of `ruchy wasm --direct` could change the program's data (#736).** A `requires` or `ensures` that writes to its own copy of a vector or a record wrote into the caller's. A program gave 9999 for 707, and a false `requires` could pass.

## A. Running programs (#735)

- The emitted Rust printed control characters as they are, where the interpreter prints `\u{1}`.
- `s[0] := 65` on a `Str` passed the checker and ended in an internal fault.
- `fin` given to a function as a value had no obligation, so `ruchy prove --strict` accepted a program that could fault there.
- `ruchy bake --html`, `ruchy replace` and `ruchy run --policy` did not ask whether a check tells of a `secret`.
- `ruchy bake` compared the JIT with itself instead of with the interpreter. This has no test: it takes a program on which the two differ, and none is known.
- A program that calls a tool read without a limit what frames a chunked reply, and took a result without an `id`.
- The server passed over a `RUCHY_MCP_TOKEN` that is no text.
- `ruchy test --format json` wrote what the tests print in front of the document.

## B. Proofs and emitted Rust (#734)

- The wrong proof above.
- `map` over `map` as one loop told of another fault, or printed in another order.
- `ruchy prove --only` proved a `requires` without its callers.
- Two tests that were called tests of soundness never touched the prover. Both now ask Lean where CI has it, one of them about programs that read out of range behind conditions.

## C. JIT and direct WebAssembly (#736, #737)

- The contracts above.
- The module did not count `MAX_STACK_REGISTERS`, and gave a value where the interpreter faults.
- A NaN could have other bits than the interpreter's. The first fix covered some of the built-ins only, which a reviewer of the pull request found. A test now compares the bits of every built-in from floats to a float.
- `==` on records with a variant inside could read past the end of memory.
- `--export memory` gave a module that no host takes.
- The JIT lost a reference to a vector when its sum was put over it. Only IR made by hand has such a sum.
- The arm64 JIT wrote wrong jumps for a call with about 10,000 arguments. None was ever run.

## D. Writing into other people's Rust (#733)

- `ruchy replace --check` accepted a body whose guard was moved behind a `//`, and a mark whose `use=` holds code.
- An index that wraps without overflow checks gave another result in a release build where the interpreter faults.
- Lengths that only the source file tells of were never tried.
- A definition for vectors of one length replaced a function on slices of any length.
- A function under a `cfg` that does not hold here was replaced without being compiled.
- `ruchy judge --no-timing` gave a verdict on a program with an unproven check that reads a `secret`.
- `target_feature` inside `cfg_attr`, quotes in comments and a parameter called `lanes1` were misread.

## Said instead of fixed

`THREAT_MODEL.md` now says these:

- A host that does not read `__ruchy_fault` takes the 0 of a function that faulted for its answer.
- `ruchy replace --check` takes the mark in the file as given. A change of a mark, also of the path in it, is for a reviewer to read.
- The new body of `ruchy replace` panics where the old one wraps without overflow checks. The command and its page say so when an input showed it, but not for which.

- Who can write into the folder of the proof cache, or runs a false `lean` that answers for the right version, is believed. `ruchy build --prove` and `ruchy bake` do not use the cache.

## Not reproduced

- `ruchy transpile` writes Rust that `rustc` refuses for a solver's `Result` that is read in a loop. The program of the report compiles and gives 8, as the interpreter does.

## Held

Neither reviewer could break the machine code of `ruchy replace --asm`, the arithmetic of `--ptx`, or the proof that two versions of a program give the same. The JIT gave no wrong result.

## Not covered

The parts on models and learning (`ruchy lm`, `ruchy policy`, self-play). They were left out on purpose, since others look after them.
