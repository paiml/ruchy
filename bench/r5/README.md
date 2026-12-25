# R3 and R5 benchmark set

Programs for requirements R3 and R5 of
`docs/specifications/ruchy-5.0-diet.md`: how soon `ruchy run` shows the
result of an edit, and how fast its machine code runs.

The set is 12 programs. Eight come from `corpus/`: `calls`, `cholesky`,
`float`, `fold`, `list`, `loop`, `record` and `vector`. Four are here:
`collatz`, `gather`, `matmul` and `sieve`. Each has a reference in safe
Rust that uses only `std` and prints the same value. The one for
`cholesky` is here, the others are next to their programs.

## Frozen

One author wrote both sides, and two reviewers who wrote neither side have
reviewed them. `FROZEN.sha256` has the digest of every file of the set and
of `absolute.tsv`, and `tests/suite/frozen.rs` fails if one of them changes, goes
or is added. A change needs two such reviews again.

## How to measure

On a quiet host, R5 held to one core `N`, and R3 on all cores, because
cargo may use them:

```
taskset -c N cargo test --release --test r5 -- --ignored --nocapture --test-threads=1
taskset -c N cargo test --release --lib the_rate_of_code_generation -- --ignored --nocapture
cargo test --release --test r3 -- --ignored --nocapture
```

The tests `r5` and `r3` print their numbers on any host, but give no
verdict where the 1-minute load at the start is 1.0 or more, or where the
run has other cores than these.

- **R5, machine code**: each engine runs a program 5 times and the median
  counts. The geometric mean over the set must be at least 3 times the
  speed of the interpreter, and no program may take longer than its limit
  in `absolute.tsv`.
- **R5, first result**: from the start of the process to the first byte
  it prints, the median of 50 starts, under 10 ms.
- **R5, code generation**: at least 1,000,000 operations of the
  intermediate representation a second on one core.
- **R3**: a number in `main` is edited 10 times. The time from the edit to
  the result, the median, must be less with `ruchy run` than with
  `cargo build --release` and a run of the reference, with and without
  incremental compilation.

`absolute.tsv` holds the longest a program may take on a kind of machine,
a tenth more than it took there on a quiet host. The limits were taken
from the machine code of v5.21.0, not of an earlier release, so they
guard against getting slower from here and say nothing about the past.
There are none for x86-64 yet: no quiet x86-64 host has been measured,
and the test fails there.

## Results on arm64

Cortex-X925, one core, 2026-12-25, load 0.41 to 0.65 at the start.

R5 is met: the geometric mean is 7.33 times the interpreter, every
program is within its limit, the first result comes after 0.59 ms, and
5,470,384 operations a second become machine code (4,592,279 with the
bytecode they are made from).

The number of times depends on the interpreter's speed as much as on the
machine code's. On 2026-12-22 it was 8.38. The machine code takes the same time
as then, within 4%; the interpreter became faster (#737).

| Program | Interpreter, ms | Machine code, ms | Times |
|---|---|---|---|
| `calls` | 45.08 | 4.88 | 9.24 |
| `cholesky` | 5.06 | 3.38 | 1.50 |
| `collatz` | 194.13 | 13.01 | 14.92 |
| `float` | 305.22 | 22.32 | 13.67 |
| `fold` | 54.31 | 34.47 | 1.58 |
| `gather` | 29.63 | 2.67 | 11.09 |
| `list` | 163.82 | 45.14 | 3.63 |
| `loop` | 334.63 | 24.89 | 13.44 |
| `matmul` | 33.39 | 2.29 | 14.58 |
| `record` | 78.23 | 25.89 | 3.02 |
| `sieve` | 30.67 | 1.92 | 15.96 |
| `vector` | 35.99 | 2.54 | 14.17 |

`cholesky` and `fold` gain least. `cholesky` spends its time in a
built-in that both engines call, and the machine code of `fold` goes
through the interpreter's `fold` for every element.

R3 is met: `ruchy run` is sooner than cargo on every program, by 1.8
times on `fold` at the least. This was measured on 2026-12-24 with the code
of 2926bc7f0, load 0.34 at the start, 20 cores. The interpreter and the JIT
have changed since (#737 and #746 among them), and the code of 5.21.0 was not measured
again. The last column divides the faster of the two cargo builds by
`ruchy run`.

| Program | `ruchy run`, ms | cargo, ms | cargo, incremental, ms | Reference alone, ms | Times |
|---|---|---|---|---|---|
| `calls` | 9.1 | 102.3 | 86.8 | 0.8 | 9.6 |
| `cholesky` | 7.7 | 124.3 | 107.2 | 0.5 | 14.0 |
| `collatz` | 20.1 | 93.9 | 108.8 | 1.7 | 4.7 |
| `float` | 31.9 | 104.9 | 91.7 | 7.0 | 2.9 |
| `fold` | 65.1 | 115.8 | 115.0 | 0.9 | 1.8 |
| `gather` | 6.0 | 127.1 | 116.4 | 1.1 | 19.4 |
| `list` | 51.0 | 126.4 | 126.4 | 12.5 | 2.5 |
| `loop` | 44.8 | 112.8 | 112.6 | 7.9 | 2.5 |
| `matmul` | 4.0 | 123.1 | 123.9 | 0.8 | 30.7 |
| `record` | 43.5 | 92.1 | 104.5 | 0.8 | 2.1 |
| `sieve` | 6.5 | 114.8 | 109.9 | 1.5 | 16.8 |
| `vector` | 6.3 | 104.8 | 103.8 | 0.8 | 16.5 |

The references themselves run faster than `ruchy run` on every program.
R3 is about the time from an edit to its result, which for cargo is
mostly the build.
