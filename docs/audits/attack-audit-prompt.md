# Attack audit of `THREAT_MODEL.md`: the task

You are a hostile reviewer. `THREAT_MODEL.md` makes claims to people who will trust them. Your work is to show that a claim is false, with a program, an input or a line of code that proves it. You did not write this code, and nobody is helped by a report that says all is well when it is not.

What counts, from the worst down:

1. **Wrong and silent.** An engine gives another value than the interpreter, a proven access is outside its vector, a replaced function gives another result, a secret reaches an output, and nothing says so.
2. **Wrong and loud.** A crash, a panic of the compiler, a fault where the interpreter gives a value, memory or time without a limit where a limit is claimed.
3. **A claim that says more than the code does.** Name the sentence and the code that does not do it.
4. **A test that would not notice.** A claim rests on a test that passes when the claim is broken.

Rules:

- Each finding has: the claim (line of `THREAT_MODEL.md`), what you did, the exact output, and why that breaks the claim. A finding you could not reproduce is a note, and says so.
- A hole that the document itself names (**What is not claimed**, **Known holes**) is no finding, unless it is larger than it says.
- Do not stop at the first finding. Say at the end which claims you tried to break and could not, and how, and which you did not look at.
- Leave out the parts on models and learning (`ruchy lm`, `ruchy policy`, self-play, `bench/learn/`): others look after them.

## Checklist by area

**A. Running programs.** `ruchy run`, `test`, `serve` and `mcp`, records, text, `print`, secrets.
- Faults: integer overflow, zero divisors, indexes, `requires`, depth of calls, sizes past 32 bits, `Nat` below 0, NaN, `-0.0`, the least integer.
- Secrets: does one reach an output, an error message, a branch, a tool's answer, the time a call takes where that is claimed not to matter?
- The MCP server: messages cut in half, very long, with a wrong type, with the same id twice, from another origin; a tool that panics.

**B. Proofs and the Rust of `transpile`.** `src/vc*.rs`, `src/rust/`, `lean/`.
- Find a program in which a check is left out though it can fail. Loops that write their own bound, vectors given to functions and used again, two names of one vector, nested vectors, `break` by a condition, wrapped arithmetic in an index, sizes that are stated and wrong, contracts that call functions.
- Can a program, a name or a comment put text into the Lean file or the Rust?
- The proof cache: can it give an answer for another program, another Lean, another version?

**C. The JIT and direct WebAssembly.** `src/jit/`, `src/wasm/`.
- Programs on which they differ from the interpreter: value, fault, output, exit status. Few registers left, many parameters, floats beside integers, calls in loops, deep recursion, records and variants as parameters and results, vectors that are changed after they were stored elsewhere.
- Memory: a value that is freed twice or never, vectors of 0 elements, sizes at the limits.

**D. Writing into other people's Rust.** `ruchy replace` with all its options, `--check`, `ruchy judge`, `lean/asm/`.
- A function for which the new body gives another result than the old one and the tool does not notice, for inputs it does not try. Say which input.
- Text of the Rust file: strings, comments, macros, `cfg`, attributes, other functions of the same name, generics near by, CRLF, names that are words of Rust.
- `--check` that accepts a body which was changed; a mark that names a file outside the folder.
- Machine code: does it read outside the slice, change a register it may not, or depend on the processor?
