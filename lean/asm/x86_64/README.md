# Count the bytes of a slice that equal a given byte (x86-64)

`count.s` is the function `extern "C" fn(ptr: *const u8, len: usize, byte: u8)
-> usize` for x86-64, in the System V calling convention. It uses only registers
that the caller saves, no stack and no store. It needs AVX2, BMI2 and POPCNT: the
caller must check for all three at run time and use other code without them.
`count.bytes` holds the 469 bytes of machine code that it assembles to. Lean
proves that these bytes count correctly.

## What is proven

The theorem is `Count.count_correct` in `Count/Correct.lean`. It is about the
bytes of the machine code. A decoder in Lean turns them into instructions, and
the x86-64 model Kraken says what the instructions do. In words:

Let `xs` be any list of bytes, the empty one included, and `c` any byte. Start the
processor at the first of the 469 bytes, with the address of the bytes `xs` in
`rdi`, their number in `rsi`, `c` in the low 8 bits of `rdx`, and a return address
where `rsp` points. Then after some number of steps, whatever values the
processor leaves in flags that its manual calls undefined,

- it is at the return address, and `rsp` is 8 higher, as after every `ret`;
- `rax` is `xs.count c`, the number of elements of `xs` that equal `c`;
- all of memory is unchanged;
- `rbx`, `rbp`, `r12` to `r15` and the direction flag are unchanged, as the calling
  convention asks;
- nothing was read but the slice and the 8 bytes of the return address. The memory
  of the model is partial: a load from an address where it holds nothing leaves
  the machine stuck, and then the theorem would be false. The theorem asks only
  that the memory holds the slice and the return address.

So the function always returns. A second theorem, `hypotheses_can_be_met`, shows
that the first one is not empty: for every list that fits into the memory together
with a return address, and for every byte, there is a state to start from, and its
memory holds the list and the return address and nothing else.

A third theorem, `same_as_ruchy` in `SameAsRuchy.lean`, joins this with the Ruchy
program `../count.ruchy`, the function as a person writes it: for every list of
bytes the machine code and the Ruchy program give the same number.
`../RuchyCount.lean` shows what the program means; what a Ruchy program does is
defined in `lean/Ruchy/Ir.lean`.

The proofs use only the three standard axioms of Lean (`propext`,
`Classical.choice`, `Quot.sound`). They do not use `native_decide` or
`bv_decide`, which would add the Lean compiler to what one has to trust.

## What is trusted

- The kernel of Lean.
- The decoder in `Count/Machine.lean`, which is ours. Kraken gives the meaning of
  instructions but not of bytes. The decoder knows the instruction forms of
  `count.s` and no others; for all other bytes it answers `none`, and the machine
  is stuck.
- The model: that a processor does what Kraken with `kraken.patch` says.
- That the bytes lie in memory as in `count.bytes`, and that neither they nor the
  slice change while the function runs.
- That the caller follows the calling convention, that the slice may be read, and
  that the processor has AVX2, BMI2 and POPCNT.

The decoder and the model are tested, not proven; see below. Nothing is proven
about speed.

## How to check it

    lean/asm/x86_64/check.sh

works on an x86-64 or 64-bit Arm Linux host. It downloads Lean, in the version of
`lean/lean.pin` (or set `RUCHY_LEAN` to a `lean` that you have), and Kraken at the
fixed commit, applies `kraken.patch`, compiles the proof and the part of the model
that it needs, and prints the axioms. It fails if a theorem rests on any other
axiom, if `count.s` does not assemble to `count.bytes`, or if these are not the
bytes of the theorem. `check.sh --help` lists the options.

From nothing, with the download of Lean, it takes 83 seconds on 6 cores of an Arm
server. With `--conformance 1000` it takes 5 minutes on 6 threads of an x86-64 server
with a load of 100 and more. It asks for 5 GB of disk space, most of it for Lean, and
used 3.6 GB. We ran it with Lean 4.37.1 only.

To see that the check can fail, we changed its input in nine ways, one at a time: a
byte of `count.bytes`; an instruction of `count.s`; blocks of 64 turns instead of 63,
where a counter can overflow, once in the code alone and once in the theorem as
well; a `sorry`, a `native_decide` and an axiom of our own in the proof; a model in
which `VPSADBW` leaves out a byte; and a Ruchy program that counts the bytes that
differ. It refused all nine.

## The model and its tests

Kraken (https://github.com/AeneasVerif/kraken) is a model of x86-64 in Lean, under
the MIT license, and so is `kraken.patch`. The patch adds the instructions that
Kraken lacked, in 39 lines: `VPSUBB` and its wider forms, `VPSADBW`,
`VPBROADCASTB` and its wider forms from a register, and `VPMOVMSKB`.

`check.sh --conformance 1000` compares decoder and model with the processor that
it runs on. `Conformance.lean` makes a random state for an instruction and asks
the function `Count.effects`, the one that the theorem is about, for the state
after it. `conformance.c` puts the state into the processor, lets it run that one
instruction from its bytes, and compares the program counter, all 16 general
registers, the flags that the model does not leave open, all bits of the 16 vector
registers, and the memory. The operands are random or chosen: bytes that are often
equal, numbers near powers of two and near the constants of the code. Some of the
loads cross the end of the memory that may be read; there the processor must
fault and the model must be stuck.

On a Xeon W-3245 each of the 96 different instructions of `count.s` passed 1,000
tests, so each instruction form passed 1,000 or more, among them the loads, the
jumps, taken and not taken, and `ret`. 2,241 of the tests were loads that fault.

To see that this test can fail, we changed the model or the decoder in 32 ways, one
at a time, and ran 300 tests for each instruction. The changes were such as a
`VPSADBW` that leaves out a byte, a 32-bit result that keeps the upper half of its
register, a wrong carry flag, a load that reads one byte more, or, in the decoder,
two swapped operands. The test found all 32. Kraken with the patch also builds in
full, with its own tests.

After these tests `conformance.c` calls the whole function on slices that begin right
after or end right before a page that may not be read: 10,984 calls with lengths
from 0 to 73,084, no fault, and all counts right.

## How it works

A comparison gives 255 for each equal byte. From 4 to 64 bytes, two windows of the
same size, one at the start and one at the end, cover the input. Each gives a mask
of one bit for each byte; the second is shifted to its place, and `popcnt` counts
the bits of both together, so a byte in both windows counts once. Below 4 bytes
there is a loop over single bytes. Above 64 bytes, 32 counters of one byte take up
to 4 a turn, for at most 63 turns, so none can pass 255. Then `vpsadbw` adds them up.
What is left at the end is counted with a window of 64 bytes that ends at the last
byte.

## How fast it is

Nanoseconds for one call: the least of 400 samples (100 at 4 MiB) on one thread of a
Xeon W-3245. The versions took turns. The host was very busy, with a load of 100
on 32 threads, so medians say more about the other work: they are up to about twice as
high. Before each sample came 2,000 calls on 64 bytes, because the first AVX2
instructions after a pause are slower for about ten microseconds. The data begins
at a page. The Rust versions are safe Rust, compiled with `-C opt-level=3`.
"N lanes" keeps N counters of 8 bits and adds them up every 255 rounds;
"folded" adds 128 of them up in groups first; "4 a turn" is the shape of `count.s`.

As cargo builds by default, without `target-cpu`:

| version | 64 B | 1 KiB | 32 KiB | 4 MiB |
|---|---|---|---|---|
| iterator `filter().count()` | 44.6 | 681 | 22162 | 2919492 |
| 16 lanes | 10.5 | 671 | 20605 | 2692789 |
| 64 lanes | 17.6 | 41.3 | 1479 | 264867 |
| 128 lanes | 7.10 | 28.6 | 958 | 238473 |
| 128 lanes, folded | 9.08 | 24.1 | 1010 | 236441 |
| 64 lanes, 4 a turn | 6.59 | 35.3 | 963 | 235289 |
| one counter for each 64 B | 5.44 | 33.7 | 1371 | 265656 |
| one counter for each 192 B | 9.03 | 29.1 | 1035 | 226993 |
| **`count.s`** | **2.71** | **12.9** | **312** | **225417** |
| best Rust / `count.s` | 2.0 | 1.9 | 3.1 | 1.0 |
| the same, in an earlier run | 1.8 | 1.9 | 2.3 | 1.1 |

With `-C target-cpu=native`:

| version | 64 B | 1 KiB | 32 KiB | 4 MiB |
|---|---|---|---|---|
| iterator `filter().count()` | 14.2 | 143 | 4578 | 618573 |
| 256 lanes | 9.64 | 25.9 | 380 | 241449 |
| 128 lanes, folded | 9.17 | 18.4 | 423 | 233433 |
| 16 lanes, 4 a turn | 8.79 | 33.1 | 840 | 239774 |
| 32 lanes, 4 a turn | 10.1 | 19.6 | 444 | 229996 |
| **`count.s`** | **5.62** | **17.7** | **386** | **227835** |
| best Rust / `count.s` | 1.6 | 1.0 | 1.0 | 1.0 |

A line has the best figure of its kind for each size, and "best Rust" is the best of
14 versions for each size. No single Rust version is the best at two of them.

So against code as cargo builds it by default, `count.s` is about twice as fast at
64 bytes and at 1 KiB, two to three times at 32 KiB, and equally fast at 4 MiB.
Against Rust compiled for the very processor it is faster only at 64 bytes. From 4
bytes on it is faster than the iterator as cargo builds it (3.3 against 6.1 ns for 4
bytes); for none, 1 or 3 bytes it is slower (3.8 against 2.4 ns for none, 6.4
against 5.0 ns for 3). Data that begins one byte after a page costs `count.s`
half more at 64 bytes and a third more at 1 KiB and 32 KiB; it stays 1.7 times as
fast as the best Rust version, or more, at these three sizes.
