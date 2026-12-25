---
title: Ruchy 5.0 Diet Soundness Specification
version: "5.0.0"
status: historical
epic: 432
---

# Ruchy 5.0: soundness argument for types, secrets and sharing

Status: an argument on paper, written by the author of the code it describes. It is not a machine-checked proof, and no test turns it into one. It covers the rules as built in `diet/` at the time of writing; section 6 lists what it leaves out. Requirement R11 of `ruchy-5.0-diet.md` asks for it and for a review by someone who did not write it.

Each rule names the code that enforces it and a test that fails if the code stops doing so. "The suite" is `diet/tests/suite/secret_flows.rs`.

## 1. What is claimed

Three claims, each about a program the compiler accepts and `ruchy run` executes.

- **S1, no cycles.** No value on the heap reaches itself. Reference counting therefore frees every value, with no collector.
- **S2, sharing is not seen.** A program cannot tell whether two values share storage. Updating a vector in place is never visible through another name.
- **S3, secrets do not flow.** Take two runs of one program that differ only in the contents of `secret` values, and in which every `secret.matches` gives the same `Bool` and every `declassify authorization` gives the same `Ok` or `Err`. The two runs do the same things in the same order, as far as section 2 can see.

S3 is noninterference up to the two releases the language builds in. It says nothing of how long a run takes or how much memory it uses.

## 2. What an observer sees

- What the program writes: standard output, the files it writes and their paths, the paths it reads.
- Each call of a tool: the address, the tool, the arguments.
- Whether the run ends, with what status, and the text of a fault.
- What `main` gives, as `run` prints it. A part whose type is `secret T` is printed as `<secret>` (`value.rs`, `show`; test `a_secret_that_a_program_ends_with_is_not_printed`).
- The public `Result` around a secret that a built-in read. Whether a file or a variable exists is public; what it holds is not.

Not seen, by this argument: time, memory, the process from outside (its memory, `/proc`), and the bytes on the loopback connection that carries a declassified token, which is the release itself.

## 3. The rules

### 3.1 Types

`secret T` is a type constructor. `secret (secret T)` is `secret T` (`Ty::secret`).

- **T1, one direction.** A value of type `T` may stand where `secret T` is expected. Nothing else relates the two: unification makes `secret A` equal only to `secret B`, with `A` equal to `B` (`check/mod.rs`, `coerce`; `check/store.rs`, `unify`). So a value of a `secret` type never has a type that is not `secret`.
- **T2, operators.** An arithmetic or comparison operator with a `secret` operand has a `secret` result. `!` and unary `-` keep the type of their operand. `&&` and `||` take two public `Bool`s, since the second operand is evaluated or not by the first (`check/expr.rs`, `bin`, `un`).
- **T3, no elimination.** Each form that looks inside a value asks for a type that is not `secret`: the condition of `if` and `while`, the bounds of `for`, the value a `match` or a `let` pattern takes apart, a field read, an index and the vector indexed, the vector opened by `let ⟨n, v⟩`, a function applied, and `?`. With T1 a `secret` value fits none of them.
- **T4, containers.** A tuple, record, variant or vector that holds a `secret` part does not itself become `secret`: its shape is public, the part keeps its type. Reading the part gives a `secret` value. A function that returns a `secret` has a `secret` result type, so a closure that captures one can give it back only as `secret`.
- **T5, contracts.** `requires` and `ensures` take a public `Bool`.

### 3.2 Built-ins

- **B1.** A built-in can be given a `secret` only if its type has a type variable or the word `secret`. Those are marked secret-safe in `prelude::PRIMS` (all but `tool`, see B2), and a unit test holds that no other entry could take one (`only_a_secret_safe_builtin_can_be_given_a_secret`). Every built-in with an effect that writes and can be named in a program (`print`, `write_file`, the path of `read_file`) has public parameter types. The arguments of a tool call are of a variable type and are kept public by B4.
- **B2.** When a built-in is given a type that holds a `secret`, its result type must hold one too (`check/finish.rs`, `prim_use`). Five built-ins have type variables: `map`, `fold`, `fill`, `fin` and `tool`. `tool` is not marked secret-safe and cannot be written in a program: the reader makes it from a function marked `tool`, and the parameters and result of such a function hold no `secret` (B4), so its variables are never fixed to one. Of the other four, the first three never look at a value of a variable type; they move it or pass it to the function given, whose own type is bound by 3.1. `fin` reads the length of its vector and a public number, and is exempt from B2 for that reason.
- **B3, the releases.** `secret.matches` gives a public `Bool`. `declassify authorization` gives a public `Result () McpError` and keeps the token for the `Authorization` header of later tool calls, sent only when the connected peer address is loopback. These two are named in `prelude::RELEASES` and are the only exemptions from B2 besides `fin`.
- **B4, tools.** A function marked `tool` has no `secret` anywhere in its parameter or result types, looking through declared types (`check/mod.rs`, `holds_secret`).

### 3.3 Faults

A check the compiler inserts (overflow, division, index, `fin`) can stop the run, and where a run stops is seen. Arithmetic on a vector of whole numbers is done to each element and carries the same check as arithmetic on one number. The first draft of this text was reviewed against code in which it carried none, so `xs / ys` on `secret` vectors was accepted and could fault on a zero; the review found it, and `oblige::whole` now counts vectors (`arithmetic_on_vectors_of_whole_numbers_is_a_site`, and three flows in the negative suite).

- **F1.** If such a check reads a register whose type is `secret` and is not proven, the program is rejected (`oblige::secret`). `run`, `check`, `test`, `serve` and `wasm` start no prover, so for them every such check is unproven and every such program is rejected. `prove` and `transpile` accept it only when Lean proves the check cannot fail.
- **F2.** Float arithmetic has no check and cannot fault.
- **F3.** The depth limit on calls is a fault. Depth is decided by control flow, which T3 keeps public.

### 3.4 Memory

- **M1.** A value is built from values that already exist, and is not changed afterwards, with one exception in M2. There is no reference type and no cell in the language or in `value.rs`.
- **M2.** `xs[i] := v` writes in place when the vector has one owner, and copies first otherwise (`Rc::make_mut` in `vm.rs`; `Rc::get_mut` in `value.rs`, which gives nothing when there is a second owner).
- **M3.** A closure copies the values it captures when it is made. It cannot name itself: the name bound by `let g := fun ...` is not in scope in the function. Recursion is through declared functions, which are code.

## 4. The argument

### S1 and S2

By M1 a new value points only at older values, so the points-to order follows creation time and has no cycle. The exception is M2: a write into a vector with one owner. The value written was computed before the write. If it reached the vector, it would hold a reference to it, and the vector would have two owners, so the write would have copied. Hence a write in place stores only values that do not reach the vector, and no cycle forms. A closure is a value like any other by M3. That gives S1.

For S2, a write in place happens only when no other name, value or closure holds the vector, so no one else can see the change. Every other operation builds a new value. Equality is by contents. So no program can tell shared storage from a copy.

### S3

Call two stores *alike* when they agree on every value whose type holds no `secret`, and on the shape and public parts of every value that does. Take two runs from alike stores. The claim is that each step keeps the stores alike and does the same visible thing.

- *A step that computes.* By T1 and T2, a result that depends on a `secret` operand has a `secret` type, so the stores may differ there and stay alike. A result of public type was computed from public operands, which agree.
- *A step that chooses.* By T3 and T5, what is tested, matched, indexed, opened or called has a public type, so both runs choose the same way. By induction the two runs execute the same sequence of operations. This is why S3 needs no rule about assignments under a branch: there is no branch on a `secret` for an assignment to sit under.
- *A step that may fault.* By F1 a check that could fail reads only public values, which agree, so both runs fault or neither does, with the same text. By F2 and F3 nothing else stops a run differently.
- *A step that writes.* By B1 and B4 everything written or sent has a public type and so agrees.
- *A step that writes into a vector.* The place is public (T3) and its check reads public values (F1), so both runs write at the same place or fault alike. The value written has the element type; where the runs differ in it, that type holds a `secret`, and the stores stay alike.
- *A step that reads from outside.* `read_file`, `secret_file`, `secret_env` and a tool call take public arguments (B1), so both runs ask for the same thing. What comes back is part of the store the runs start alike on: the public results agree, and the two `secret` readers give a `secret`.
- *A built-in given a secret.* By B1 and B2 it is one of `map`, `fold`, `fill`, `fin` or a release. By B2 the first three give a result that holds a `secret`, and they act the same on alike arguments since they read no value of variable type. `fin` reads public values. A release gives the same public result in both runs by the assumption of S3.
- *The end.* What `main` gives is printed with each `secret` part as `<secret>`, so alike results print the same.

So the runs are the same to the observer of section 2.

## 5. Where tests stand behind the rules

- T1 to T5, B1, B2, B4, F1: one or more rejected programs for each in the suite, by kind: output, branch, error message, tool argument, prelude call, declassify, fall-back check, public place. Where it leaves a program, the same text without `secret` compiles.
- B3: `declassify` to fourteen other names is rejected (the suite); the token goes to the `Authorization` header only, an unfit token is refused, and nothing is sent to a peer that is not loopback (`diet/tests/suite/mcp_client.rs`).
- M2, M3: `diet/tests/suite/sharing.rs`.
- Nothing tests S1, S2 or S3 as stated. A test of S3 would run pairs of programs that differ in a secret and compare what is seen; none exists.

## 6. What this does not cover

- **Time.** `==` on two `Str` stops at the first difference; on a `secret Str` its result is `secret`, and its time is not. `secret.matches` reads every byte of the public text, and its loop also depends on the length of the secret. Nothing measures either.
- **Memory.** The size of a `secret Str` decides how much is allocated. A token kept by `declassify` is not wiped.
- **The other engines.** The argument is about the checker and the interpreter. The JIT, WebAssembly and emitted Rust are held to the interpreter's answers by R15 and by fuzzing, not by this text. A program with an effect does not go to WebAssembly, and one that sends a secret with `declassify` is not written as Rust. The Rust reads a secret and asks whether it matches with its own copy of the interpreter's code, and prints a `secret` as `<secret>`; `tests/suite/run.rs` runs the same programs both ways. A WebAssembly export hands a `secret` result to its host as plain bytes; the host is outside the language.
- **The prover.** Under `prove` and `transpile`, F1 rests on Lean and on the correspondence between each theorem and the check it stands for (R9).
- **The server's own token.** `ruchy serve --http` checks its token outside the language, in constant time; it is not a `secret Str`.
- **`declassify` over TLS.** Not built.
- **The interpreter itself.** The argument assumes the VM does what the typed program says. A bug there is found by the tests of the VM, not here.
- **Over-rejection.** The rules refuse some harmless programs, such as `if b then 0 else k` with no stated type. That is a cost, not an unsoundness.

## 7. For the reviewer

The places most worth attacking:

1. T3: a form that looks inside a value and is missing from the list.
2. B2: a built-in added later with a type variable that inspects its argument (a sort, a search, a filter). The mark in `PRIMS` and `prim_use` would let it take secrets as long as its result held one, while its result's shape (a length, an order) could depend on them. None exists today; adding one needs a rule this text does not have.
3. T1 under inference: a type variable that is fixed to `secret T` late, after a use that should have been refused.
4. M2: a path that writes in place without asking for the only owner.
