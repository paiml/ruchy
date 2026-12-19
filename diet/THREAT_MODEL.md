# Threat model

This page says what ruchy 5 claims about a program, what those claims rest on, and where they are known not to hold. It describes the code in this folder as it is now, before the 5.0.0 release, and it changes with each pull request that changes a claim. The layout follows the threat model of the [Rattle](https://github.com/anthropics/rattle) research compiler.

We do not defend against a hostile program, a hostile dependency or an attacker on the machine that builds or runs ruchy.

## What is claimed

The interpreter is the specification. Every other way of running a program is held to one claim: it prints what the interpreter prints, and it ends with the same status and the same fault. Where that is known not to be met yet, it is listed under Known holes.

For a program that passes `ruchy check`, and with the trusted parts below correct:

- **The interpreter is built not to panic**, as long as the contracts of the prelude keep the aprender crates away from their own known defects. Integer overflow, a zero divisor, an index outside its vector, a contract that does not hold and calls nested too deep each end the run with a named fault and status 3.
- **The JIT** (x86-64 Linux) gives what the interpreter gives.
- **`ruchy wasm`** writes a module that runs the program on the interpreter, built for WASM. It prints what `ruchy run` prints, or it traps when the host gives it too little stack; it does not print a wrong answer.
- **`ruchy transpile`** refuses a program that uses a built-in other than `sum`, `map`, `fold`, `zeros`, the three number conversions and `print`. For any other program it writes Rust with no `unsafe` that makes the checks the interpreter makes, except for the two limits under Known holes.
- **`ruchy serve`** (stdio) gives a tool only arguments that are values of its parameter types, and that give each size name one length; anything else is refused before the tool runs. A `requires` is checked on entry as in any run. Each call starts from a fresh interpreter state. A message is read into at most 4 MiB, nesting in it is at most 64 deep, and what a tool prints in one call is at most 1 MiB; none of the three can be raised by the peer.
- **`ruchy serve --http`** binds only to an address written in numbers that is a loopback address; a name is never looked up. A request is answered only if its `Authorization` header is `Bearer` and the token, compared in constant time; this is checked before the path, the method and the body are looked at. A request whose `Host`, or whose `Origin` if it has one, is not a loopback host is refused, so a page in a browser on the same machine cannot reach the server through a name that it controls. The head of a request is at most 16 KiB and its body at most 4 MiB. There are 8 threads and room for 64 connections to wait; one more is told 503 at once. A request that takes more than 10 seconds to arrive, counted from when a thread takes the connection to the last byte of the body, is given up, however its bytes are spread over that time. The same limit is set on the answer being taken; no test checks that one. Each request is one connection and starts from a fresh interpreter state. A token given in `RUCHY_MCP_TOKEN` is refused if it is shorter than 16 bytes; a made one is 32 bytes from `/dev/urandom`.
- **`ruchy prove`** lists each obligation of the program, says whether it is proven or checked at run time, and names what the verdict takes as given.

## What is not claimed

- **Speed.** No check is removed yet, so emitted Rust is not faster than hand-written Rust.
- **Proof.** The only thing proven today is that some `total` functions end. Every other obligation is checked when the program runs. No Lean file and no pv contract is written yet.
- **Resources.** A program can run out of stack or memory in any engine, and how a run then ends is not claimed, with one exception: a WASM module that runs out of host stack traps, because that is what WASM does. Time and side channels are outside every claim.
- **Secrets.** A `secret` value prints as `<secret>`. There is no written argument yet that a secret cannot reach an output another way.
- **Files, network and MCP.** What `read_file`, `write_file` and `print` report is what the system reports to them.
- **Who calls a tool.** The stdio transport has no token: whoever holds the two streams can call every tool. Over HTTP, whoever has the token can call every tool: there is one token, no users and no scopes. Every user of the machine can connect to a loopback port, so the token is the only thing between them and the tools. A made token is printed on standard error, and a given one is in the environment of the process; whoever can read either has it. A tool marked `io` reads and writes the files its author wrote it to, with the rights of the process.
- **HTTP beyond loopback.** There is no TLS, so what is sent, the token included, is plain on the loopback interface. The `tls` feature of the specification is not built, and this build cannot serve another address.
- **A tool that does not end.** A call has no deadline. A tool that loops holds its thread until the process is stopped, and as many such calls as there are threads stop the server answering. The limit on waiting is on the request arriving, not on the tool.
- **A thread that is lost.** A thread that panics is not replaced. No way to make one panic is known, and a fault in a tool is an answer and not a panic. A thread that cannot be started for want of memory is done without, and the server refuses to start only when none could be.
- **A refusal may not arrive.** When a request is refused before its body is read, the connection is closed with the body unread, and the peer may see the connection reset in place of the reason.
- **How long a call takes.** A tool that is not `total` can run without end, and a `total` one for a very long time. There is no deadline, and the server answers nothing else meanwhile.
- **MCP beyond tools.** `initialize`, `ping`, `tools/list` and `tools/call` are answered. `initialize` is not required first, batches are refused, and there are no resources, prompts, progress or cancellation. Over HTTP there are no sessions, no stream of events (`GET` is answered 405), and the `MCP-Protocol-Version` header is not looked at. No other MCP implementation has been run against it.
- **arm64.** The JIT has no arm64 back end yet, and nothing here has been run on arm64.

## What is trusted

- **The front end.** The lexer, parser, type checker and the lowering to IR. Every check and every comparison is about the IR, so a fault here means the engines agree on the wrong program.
- **The interpreter**, as the meaning of the IR, and the module verifier that refuses IR the engines cannot run.
- **The step from IR to bytecode** (`src/code.rs`). The interpreter and the JIT both run that bytecode, so a fault in it is one they share and no comparison of the two shows it. Emitted Rust is written from the IR and not from the bytecode.
- **The rules for `total`** in `src/total.rs`. They are tested and not proven.
- **The contracts of the built-ins.** A built-in is taken to do what its contract says. `ruchy prove` names each one a program uses.
- **The aprender crates** the prelude calls, and their own `unsafe`.
- **The JIT's machine-code templates**, with their guards and their exits to the interpreter, and for a call in machine code the records the interpreter takes the calls in progress up from. They are written by hand and tested against the interpreter; no person has reviewed them.
- **The JIT's `unsafe`**, in `src/jit/exe.rs`: mapping memory, copying machine code into it and calling it. That file lists the rules machine code is trusted to keep, among them that it stays inside the registers it is given and makes no more calls than it is given. The rest of the crate denies `unsafe`, apart from one exported static in `src/main.rs` that holds the program in a WASM module.
- **The tools**: `rustc`, `cargo`, the system linker, the operating system, and the WASM runtime the module is run in.

## Known holes

- **Emitted Rust, register limit.** The interpreter stops a program whose calls in progress hold more than its limit of registers. Emitted Rust does not, and runs on.
- **Emitted Rust, stack.** The depth of calls is counted on a thread with a stack of one GiB. A function with very many registers can use that up first, and the system then stops the program without the fault text.
- **WASM, host stack.** The module runs the interpreter, whose passes over the program are recursive. A nested program can use up the host's stack, and the module then traps: no fault text, and not status 3. It does not take much: a sum of 999 terms inside 60 `if`s needs between 512 KiB and 2 MiB, and wasmtime gives 512 KiB unless told otherwise (`wasm/README.md`).
- **JIT coverage.** Only instructions on numbers and `Bool`s, the jumps, calls and returns of functions whose registers all hold numbers and `Bool`s, the read, the write in place and the length of a vector of numbers or `Bool`s, and the read of a part of a record or tuple that is a number or a `Bool` are machine code. Making a vector, a tuple or a record, variants and `match` on them, contracts, built-ins, function values and calls of any other function are handed back to the interpreter, so such programs gain little speed: of the eight programs in `corpus/`, the four on built-ins, variants and records ran 0.88 to 1.37 times as fast as on the interpreter (best of five runs each, one host). On the two below 1 the JIT is slower than the interpreter: it enters machine code for single instructions between ones it has to hand back.
- **The layout of a vector is found, not promised.** The standard library does not say where an `Rc` keeps its counts or a `Vec` its pointer and length. At start the JIT looks at one vector it makes, and if it does not find the two counts, the pointer and the length where it expects them, no vector template is made. A layout that passes this look and still differs is not guarded against.
- **Known defects in aprender**, such as primitives that panic on some shapes. The prelude's contracts must keep programs away from them, and each prelude entry carries a program that breaks its precondition, which a test runs to see it stopped by the compiler or by the run-time check. The defects are not yet filed upstream.
- **Hand-made IR.** The interpreter runs some modules with a wrongly typed register that the Rust back end refuses. Only IR from the front end is covered by the claims.

## How it has been tested

Where a count is given, it is of the tests in this folder at the commit that last changed this page. Parts without a count have none recorded yet.

- **Interpreter and JIT.** Each program of `tests/run.rs` runs on both, and the test fails unless they agree.
- **Number edges.** Every arithmetic operation and comparison on the values at the edges of `Int`, `Nat`, `f64` and `f32`: 2,222 pairs, 83 of them faults, on the interpreter, the JIT and emitted Rust.
- **Generated programs.** `tests/run.rs` writes programs from a seed: numbers of the four types, `Bool`s, a vector, `if`, loops and calls of a helper function. Each runs on the interpreter and the JIT. Those that give a value are also built as Rust, 25 to a build, and the first 30 that fault are built alone. An ordinary test run does 300 programs, 122 of them faults. Runs by hand: 20,000 programs over five seeds before calls ran in machine code and 6,000 over two seeds since, with no difference found. WASM is not compared.
- **Emitted Rust.** Each program of the `gives` and `faults` tests is built with `rustc`, as edition 2015 or 2021 in turn, and compared on output, error text and status. A program the emitter refuses, or that ends in the interpreter with the register limit or an internal fault, is not compared. No test program uses up the stack of the emitted Rust, so that hole is not exercised.
- **WASM.** The claim for `ruchy wasm` has no evidence from an ordinary test run: `tests/wasm.rs` runs modules on x86-64 with one pinned runtime. Those tests need the runtime on the machine and are ignored unless asked for, so an ordinary `cargo test` does not run them.
- **The YAML skin.** It reads a small part of YAML with its own reader. The claim is that a file it accepts lowers to the module its terse form lowers to, tested on the benchmark programs. Not claimed: that another YAML reader gives the same text for every file it accepts; no test compares the two.
- **MCP.** `tests/mcp.rs` drives `ruchy serve` through the command line: one tool for each kind of type in and out, 36 sets of arguments that must be refused, faults, `Err` values, the schemas as text, and messages that are not requests. The JSON reader has its own tests of what it refuses. Neither is fuzzed. `tests/mcp_http.rs` runs the HTTP server in the test process and as the binary: list and call with the token, eleven forms of a missing or wrong token, addresses that are not loopback, 32 requests at once with every reply checked, each refusal of a request that is not a `POST` of JSON to `/mcp`, hosts and origins, a full queue, and a request that does not come. No browser and no other HTTP client has been run against it.
- **Not done yet.** No fuzzing of the front end, and none of the JIT, the WASM module or emitted Rust against the interpreter beyond the tests named here. No independent second implementation of the front end. No test gives a prover a false contract to refuse, since nothing but `total` is proven; the prelude test named under Known holes is of run-time checks. The programs left out of the Rust comparison are not counted. No review by a person of the JIT's machine-code templates.
