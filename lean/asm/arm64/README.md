# Count the bytes of a slice that equal a given byte (arm64)

`count.s` is the function `extern "C" fn(ptr: *const u8, len: usize, byte: u8)
-> usize` for 64-bit Arm. It uses only registers that the caller saves, no stack
and no store, and only base NEON instructions. `count.words` holds the 134
instruction words that it assembles to. Lean proves that these words count
correctly.

## What is proven

The theorem is `Count.count_correct` in `Count/Correct.lean`. It is about the
instruction words, as the Arm model LNSym decodes and runs them. In words:

Let `xs` be any list of bytes, the empty one included, and `c` any byte. Start the
processor at the first of the 134 words, with the address of the bytes `xs` in
`x0`, their number in `x1`, and `c` in the low 8 bits of `x2`. Then after some
number of steps

- it is at the return address, the one that `x30` held, and there was no error;
- `x0` is `xs.count c`, the number of elements of `xs` that equal `c`;
- all of memory is unchanged;
- `x18` to `x30`, the stack pointer and the low 64 bits of `v8` to `v15` are
  unchanged, as the calling convention asks;
- nothing outside the slice was read: whatever the rest of memory holds, all
  registers are the same after every step. (Each load writes all the bytes that it
  reads to registers, so a load from elsewhere would show.)

So the function always returns. A second theorem, `hypotheses_can_be_met`, shows
that the first one is not empty: for every list shorter than 2^64 bytes and every
byte there is a state to start from.

A third theorem, `same_as_ruchy` in `SameAsRuchy.lean`, joins this with the Ruchy
program `../count.ruchy`, the function as a person writes it: for every list of
bytes the machine code and the Ruchy program give the same number.
`../RuchyCount.lean` shows what the program means; what a Ruchy program does is
defined in `lean/Ruchy/Ir.lean`, and tests compare that with the interpreter.

The proofs use only the three standard axioms of Lean (`propext`,
`Classical.choice`, `Quot.sound`). They do not use `native_decide` or
`bv_decide`, which would add the Lean compiler to what one has to trust.

## What is trusted

- The kernel of Lean.
- The model: that a processor does what LNSym with `lnsym.patch` says. This is
  tested, not proven; see below.
- That the words lie in memory as in `count.words`, and that neither they nor the
  slice change while the function runs.
- That the caller follows the calling convention, and that the slice may be read.

As a test of all this together, `count.s` ran on the processor with pages that may
not be read right before and right after the slice: 11,342 calls with lengths from
0 to 70,000, no fault, and all counts right.

## How to check it

    lean/asm/arm64/check.sh

works on a 64-bit Arm or x86-64 Linux host. It downloads Lean, in the version of
`lean/lean.pin` (or set `RUCHY_LEAN` to a `lean` that you have), and LNSym at the
fixed commit, applies `lnsym.patch`, compiles the proof and the part of the model
that it needs, and prints the axioms. It fails if the theorem rests on any other
axiom, if `count.s` does not assemble to `count.words`, or if these are not the
words of the theorem. `check.sh --help` lists the options.

It takes 90 seconds on 6 cores of an Arm server that has other work to do, and
the download of Lean half a minute more. It needs 5 GB of disk space, most of it
for Lean. The proof alone compiles in half a minute, no file of it in more than 5
seconds. It passes with Lean 4.37.1 and 4.35.0. We ran it on Arm only. Two other
checkers for proofs of Lean, nanoda and con-leche, accept the theorem as well.

## The model and its tests

LNSym (https://github.com/leanprover/LNSym) is a model of 64-bit Arm in Lean, under
the Apache 2.0 license, and so is `lnsym.patch`. The patch adds the instructions
that LNSym lacked, written from the pseudocode in the Arm manual: `CMEQ` and
`CMTST` on vector registers, `UADDLV`, `SADDLV` and `CSINC`.

LNSym comes with a conformance test. It runs one instruction with random
registers on the real processor and in the model, and compares. It did not cover
loads, stores and branches. With the patch it does, and it compares memory and the
next program counter, too. `check.sh --conformance 1000` runs it for the words of
`count.words`.

On a Cortex-X925 each of the 108 different words of `count.words` passed 1,000
tests, so each of the 26 instruction forms passed 1,000 or more. (In the branch
instructions the distance is replaced, so that the test can catch them.) The 58
instruction classes of the test, with random registers and element sizes, passed
1,000 tests each. To see that the test can fail, we changed the model in 20 ways,
one at a time, such as a swapped pair of registers or a sum that is one element
short. The test found all 20.

## How fast it is

Nanoseconds for one call, medians of 201 samples on one Cortex-X925 core at
3.9 GHz, the versions taken in turns. Other work ran on the same machine. The
two figures are two runs. The Rust versions are safe Rust, compiled by rustc
1.100.1 with `-C opt-level=3 -C target-cpu=native`; "N lanes" keeps N counters
of 8 bits and adds them up every 255 rounds.

| version | 64 B | 1 KiB | 32 KiB | 4 MiB |
|---|---|---|---|---|
| iterator `filter().count()` | 8.71 / 8.77 | 110 / 110 | 3444 / 3480 | 445010 / 449330 |
| 16 lanes | 2.17 / 2.18 | 18.7 / 18.7 | 814 / 816 | 104752 / 105504 |
| 32 lanes | 2.98 / 3.00 | 13.6 / 13.6 | 508 / 509 | 65600 / 66273 |
| 64 lanes | 4.29 / 4.31 | 12.5 / 12.5 | 287 / 287 | 45024 / 44753 |
| 128 lanes | 2.17 / 2.18 | 9.24 / 9.19 | 208 / 211 | 43953 / 43585 |
| 256 lanes | 2.44 / 2.46 | 9.78 / 9.75 | 199 / 201 | 44144 / 43744 |
| one counter for each 64 B | 1.57 / 1.58 | 18.5 / 18.5 | 573 / 579 | 77825 / 78720 |
| **`count.s`** | **1.28 / 1.29** | **9.26 / 9.18** | **203 / 206** | **44208 / 43760** |

Against the best Rust version of each size, `count.s` is 1.22 times as fast at
64 bytes and equally fast (0.98 to 1.00) at the other three. No version of ours
was 1.1 times as fast at two of these sizes: with 128 or more lanes the compiler
already reaches what the core can do. What `count.s` has over the Rust versions
is that one version is good at all four sizes. On slices of 7 bytes it is slower
than the iterator (3.3 against 2.1 ns). Data that is not aligned to 16 bytes
costs up to 14% at 32 KiB, for the Rust versions too.

`ruchy replace --asm` times `count.s` against five safe versions that the
compiler may put into the caller, in a build without `target-cpu`, for 31, 64,
127, 256, 1000 and 16384 bytes. One of them counts what is left over after blocks
of 128 bytes in steps of 16. In place of a plain counting loop it was not
written: for no length was `count.s` 1.15 times as fast as all of them. In place
of a loop that the compiler could not turn into vector code it was written from
1000 bytes on, 1.19 times as fast there. So on arm64 it is at the limit.
